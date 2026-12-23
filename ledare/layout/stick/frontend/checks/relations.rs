// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of the statements that relate two things: `meet`, `line_up`,
//! `least_gap`, `exact_gap`, `max_centre_distance`, `left_to_right` and
//! `top_to_bottom`.

use crate::document::Span;
use crate::lists::empty_step;
use crate::variant::*;

use super::{Checker, column_width};

#[cfg(test)]
#[path = "relations_tests.rs"]
mod tests;

impl<'a> Checker<'a> {
    /// Checks a `meet(a, b)` (stick_format.md, "Rows of cells"): two sets
    /// of rows of cells, each of which exists, of one net, `b` no whole row
    /// with an axis, in a layout of one frame, the rows neighbours in its `rows` with nothing
    /// between, `a`'s above `b`'s, and their gap pinned at 0 by an
    /// `exact_gap(a_row, b_row, 0)`. Whether the two sets' pins can stand at one place across and
    /// touch is the rows' placement's, which knows the cells. Whether it
    /// passes, so that its sets count as met.
    pub(super) fn meet(&mut self, a: &ContactSet, b: &ContactSet, range: Span) -> bool {
        let mut cells = true;
        for set in [a, b] {
            let def = &self.v.thing(set.of.band).def;
            if !matches!(def, Def::Cells(_)) {
                self.fail(
                    set.range,
                    format!(
                        "{} is a {} and no row of cells: `meet` joins the pins of rows of cells \
                         by touching",
                        self.name(set.of.band),
                        def.word()
                    ),
                );
                cells = false;
            }
        }
        if !cells {
            return false;
        }
        let before = self.diagnostics.len();
        self.contact_set(a);
        self.contact_set(b);
        // The rows' placement moves a mirrored row's half with its image,
        // so a whole row with an axis can't be moved under `a`'s pins.
        if let Def::Cells(cells) = &self.v.thing(b.of.band).def
            && b.of.half.is_none()
            && cells.pattern.right.is_some()
        {
            let label = self.label(b.of.band);
            self.fail(
                b.range,
                format!(
                    "`meet`'s `b` is a whole row with an axis, {}: the rows' placement moves a \
                     half of a mirrored row with its image, so name a half, `left({label})` or \
                     `right({label})`",
                    self.name(b.of.band)
                ),
            );
        }
        if a.net != b.net {
            self.fail(
                range,
                format!(
                    "this `meet` joins pins of {:?} to pins of {:?}: two sets that touch are of \
                     one net",
                    a.net, b.net
                ),
            );
        }
        let place = |band: Id| {
            self.v.frames.iter().enumerate().find_map(|(f, &frame)| {
                let rows = &self.v.frame(frame).rows;
                rows.iter().position(|&r| r == band).map(|k| (f, k))
            })
        };
        let (upper, lower) = (a.of.band, b.of.band);
        match (place(upper), place(lower)) {
            (Some((f, x)), Some((g, y))) if f == g && x + 1 == y => {
                let pinned = self.v.statements.iter().any(|s| {
                    matches!(s.kind, StatementKind::ExactGap { a: x, b: y, length: 0 }
                        if (x, y) == (upper, lower) || (y, x) == (upper, lower))
                });
                if !pinned {
                    let (u, l) = (self.label(upper), self.label(lower));
                    self.fail(
                        range,
                        format!(
                            "this `meet`'s rows, {} and {}, abut, which a diagram writes out: \
                             write `exact_gap({u}, {l}, 0)`, as the rows' placement places a meet \
                             only where that gap is pinned at 0; or, where the pins aren't to \
                             touch, write `line_up`, which asks no gap",
                            self.name(upper),
                            self.name(lower)
                        ),
                    );
                }
            }
            (Some((f, x)), Some((g, y))) if f == g && y + 1 == x => self.fail(
                range,
                format!(
                    "{} stands below {}: `meet`'s `a` is the row above, so write {}'s set first",
                    self.name(upper),
                    self.name(lower),
                    self.name(lower)
                ),
            ),
            // Frames side by side stand as far apart as the rules between
            // their shapes ask, so that no two rows of two frames meet.
            (Some((f, _)), Some((g, _))) if f != g => self.fail(
                range,
                format!(
                    "{} and {} stand in two frames, and a `meet` joins two rows of one frame: \
                     frames side by side stand as far apart as the rules between their shapes \
                     ask, their cells' among them, so join the two by the routing, or draw \
                     both rows in one frame",
                    self.name(upper),
                    self.name(lower)
                ),
            ),
            _ => self.fail(
                range,
                format!(
                    "{} and {} don't abut: `meet`'s rows are next to each other in one frame's \
                     `rows`, with no track or band between, their own tracks aside; to stand \
                     pins that don't touch one under the other, write `line_up`, which takes \
                     any two rows of a frame",
                    self.name(upper),
                    self.name(lower)
                ),
            ),
        }
        self.diagnostics.len() == before
    }

    /// Checks a `line_up(a, b)` (stick_format.md, "Rows of cells"): two
    /// sets of rows of cells, each of which exists, of one net, `b` no
    /// whole row with an axis, of two rows of one frame. Unlike a meet's,
    /// its rows may stand in either order, with rows between, their gap
    /// unpinned, and a set may stand in several statements. Where the
    /// sets' middles stand, and whether the moves of the statements that
    /// move one row agree, is the rows' placement's, which knows the cells.
    pub(super) fn line_up(&mut self, a: &ContactSet, b: &ContactSet, range: Span) {
        let mut cells = true;
        for set in [a, b] {
            let def = &self.v.thing(set.of.band).def;
            if !matches!(def, Def::Cells(_)) {
                self.fail(
                    set.range,
                    format!(
                        "{} is a {} and no row of cells: `line_up` places a row of cells across \
                         by its cells' pins, so name rows of cells",
                        self.name(set.of.band),
                        def.word()
                    ),
                );
                cells = false;
            }
        }
        if !cells {
            return;
        }
        self.contact_set(a);
        self.contact_set(b);
        // The rows' placement moves a mirrored row's half with its image,
        // so a whole row with an axis can't move off the axis.
        if let Def::Cells(cells) = &self.v.thing(b.of.band).def
            && b.of.half.is_none()
            && cells.pattern.right.is_some()
        {
            let label = self.label(b.of.band);
            self.fail(
                b.range,
                format!(
                    "`line_up`'s `b` is a whole row with an axis, {}: the rows' placement moves a \
                     half of a mirrored row with its image, so name a half, `left({label})` or \
                     `right({label})`",
                    self.name(b.of.band)
                ),
            );
        }
        if a.net != b.net {
            self.fail(
                range,
                format!(
                    "this `line_up` lines up pins of {:?} with pins of {:?}: a line-up lines up \
                     the pins of one net, which a wire of the net joins, so name one net in both \
                     sets",
                    a.net, b.net
                ),
            );
        }
        let (stands, moves) = (a.of.band, b.of.band);
        if stands == moves {
            self.fail(
                range,
                format!(
                    "this `line_up` lines up {} with itself: a line-up moves its `b`'s row to its \
                     `a`'s, so name two rows",
                    self.name(stands)
                ),
            );
            return;
        }
        let frame = |band: Id| {
            self.v
                .frames
                .iter()
                .position(|&frame| self.v.frame(frame).rows.contains(&band))
        };
        // Frames side by side stand at their gaps and alignment, so no
        // statement of rows places one frame's row by another's.
        if let (Some(f), Some(g)) = (frame(stands), frame(moves))
            && f != g
        {
            self.fail(
                range,
                format!(
                    "{} and {} stand in two frames, and a `line_up` places a row by another row \
                     of its frame: frames side by side stand at their gaps and alignment, so \
                     draw both rows in one frame",
                    self.name(stands),
                    self.name(moves)
                ),
            );
        }
    }

    pub(super) fn gap(&mut self, a: Id, b: Id, range: Span) {
        let frames = &self.v.frames;
        let fa = frames.iter().position(|&f| f == a);
        let fb = frames.iter().position(|&f| f == b);
        let neighbours = match (fa, fb) {
            (Some(x), Some(y)) => x.abs_diff(y) == 1,
            (None, None) => self.ix.bands.iter().any(|bands| {
                let x = bands.iter().position(|&id| id == a);
                let y = bands.iter().position(|&id| id == b);
                matches!((x, y), (Some(x), Some(y)) if x.abs_diff(y) == 1)
            }),
            _ => false,
        };
        if !neighbours {
            self.fail(
                range,
                format!(
                    "{} and {} aren't neighbours: a gap is between two bands next to each other in \
                     `rows`, tracks aside, or two frames next to each other",
                    self.name(a),
                    self.name(b)
                ),
            );
        }
    }

    /// `max_centre_distance(a, b, length)` (stick_format.md, "Stating a choice"): two
    /// columns, across x, or two joins, labelled vias, up and down, never a
    /// column and a join, nor one thing twice, at least 0 nm apart, and two
    /// joins never of one column on one line, which stand at one point. Two
    /// joins may be of two frames, as a `top_to_bottom` orders them, whose heights
    /// the lowering's one solve relates; their pads are the lowering's, so a
    /// bound that shapes contest is its to judge. Two columns are of one
    /// frame, and no nearer than two columns can stand where it is plain
    /// that they can't:
    /// of two nets, on one layer, each drawing a vertical run there, as a
    /// column whose height spans two lines or an edge does, and the two runs
    /// overlapping in height, they stand at least the layer's least space
    /// and half of each one's width apart, which the lowering would find no
    /// order to keep, so it would read the bound as unproven. A column that
    /// only lands at one line draws no run, only its via's pads, whose
    /// figures are the lowering's, so the check leaves it to the lowering.
    pub(super) fn max_centre_distance(&mut self, a: Id, b: Id, length: i64, range: Span) {
        let column = |id: Id| matches!(self.v.thing(id).def, Def::Column(_));
        if a == b {
            let things = if column(a) { "columns" } else { "joins" };
            self.fail(
                range,
                format!(
                    "this `max_centre_distance` names {} twice, where it bounds the distance between two \
                     {things}",
                    self.name(a)
                ),
            );
            return;
        }
        match (column(a), column(b)) {
            (true, true) => {}
            (false, false) => {
                // Two joins of one column on one line, a wire's track, a rail
                // or the line that a strap stands on, are one join there,
                // one point: the expansion's station is the column and the
                // line, as the index lands each via (`Index::landings`).
                let line = |id: Id| {
                    let column = self.v.via(id).column;
                    self.ix
                        .landings
                        .get(&column)
                        .into_iter()
                        .flatten()
                        .find(|(_, landed, _)| *landed == id)
                        .map(|(line, ..)| (column, *line))
                };
                if let (Some((ca, la)), Some((cb, lb))) = (line(a), line(b))
                    && ca == cb
                {
                    if la == lb {
                        self.fail(
                            range,
                            format!(
                                "this `max_centre_distance` names {} and {}, two joins of {} on {}, which \
                                 stand at one point, where the column meets the line: it bounds \
                                 two points, so it names joins on two lines",
                                self.name(a),
                                self.name(b),
                                self.name(ca),
                                self.name(la)
                            ),
                        );
                        return;
                    }
                    if let Some(g) = self.ix.aligned_rail_group(la)
                        && self.ix.aligned_rail_group(lb) == Some(g)
                    {
                        self.fail(
                            range,
                            format!(
                                "this `max_centre_distance` names {} and {}, two joins of {} on {} and {}, \
                                 which {} at one height, so they stand at one point: it bounds \
                                 two points",
                                self.name(a),
                                self.name(b),
                                self.name(ca),
                                self.name(la),
                                self.name(lb),
                                self.ix.aligned_groups[g].by.holds_phrase(),
                            ),
                        );
                        return;
                    }
                }
                if length < 0 {
                    self.fail(
                        range,
                        format!(
                            "this `max_centre_distance` is {length} nm: a distance is at least 0 nm"
                        ),
                    );
                }
                return;
            }
            (first, _) => {
                let (c, j) = if first { (a, b) } else { (b, a) };
                self.fail(
                    range,
                    format!(
                        "this `max_centre_distance` names a column, {}, and a join, {}: it holds two \
                         columns' centre lines near each other across x, or two joins' points up \
                         and down, so it names two columns or two labelled joins",
                        self.name(c),
                        self.name(j)
                    ),
                );
                return;
            }
        }
        let (Some(&(fa, _)), Some(&(fb, _))) = (self.ix.column.get(&a), self.ix.column.get(&b))
        else {
            return;
        };
        if fa != fb {
            self.fail(
                range,
                format!(
                    "{} and {} are columns of two frames, which a `max_centre_distance` doesn't bound: it \
                     holds two columns of one frame near each other",
                    self.name(a),
                    self.name(b)
                ),
            );
            return;
        }
        if length < 0 {
            self.fail(
                range,
                format!("this `max_centre_distance` is {length} nm: a distance is at least 0 nm"),
            );
            return;
        }
        let (x, y) = (self.v.column(a), self.v.column(b));
        if x.net == y.net || x.layer != y.layer {
            return;
        }
        let layer = x.layer.clone();
        // Each one's proven vertical run, top and bottom in its frame's lines
        // (or their shared foreign frame when both land only there): a height
        // that spans more than one line. Uses `span_in_frame` rather than the
        // synthetic full-frame span so a foreign-only column whose run in
        // another frame may not overlap `b`'s height in `f` is left to the
        // lowering rather than falsely refused.
        let (f, _) = self.ix.column[&a];
        let shared_foreign = match (self.ix.foreign_only_frame(a), self.ix.foreign_only_frame(b)) {
            (Some(Some(fa)), Some(Some(fb))) if fa == fb => Some(fa),
            _ => None,
        };
        let target_frame = shared_foreign.unwrap_or(f);
        let run = |id: Id| {
            self.ix
                .span_in_frame(id, target_frame)
                .filter(|&(t, b)| t < b)
        };
        let (Some((t1, b1)), Some((t2, b2))) = (run(a), run(b)) else {
            return;
        };
        if t1.max(t2) >= b1.min(b2) {
            return;
        }
        let (Some(space), Some(wa), Some(wb)) = (
            self.facts.pdk.min_spaces.get(&layer).copied(),
            column_width(self.v, self.facts, a),
            column_width(self.v, self.facts, b),
        ) else {
            return;
        };
        // Half of each width, the two halves together rounded up, in i128,
        // as a width or a space may pass half of 64 bits.
        let least = i128::from(space) + (i128::from(wa) + i128::from(wb) + 1) / 2;
        if i128::from(length) < least {
            self.fail(
                range,
                format!(
                    "this `max_centre_distance` holds {} and {} at most {length} nm apart, which can't \
                     hold: on {layer}, where both run at one height, columns of {:?} and {:?} \
                     stand at least the layer's least space, {space} nm, and half of each one's \
                     width, {wa} and {wb} nm, apart, {least} nm",
                    self.name(a),
                    self.name(b),
                    x.net,
                    y.net
                ),
            );
        }
    }

    /// A `left_to_right` (`across`) or a `top_to_bottom` of `items`, two
    /// things or more on `layers` where it names them: each step, two
    /// neighbours, orders something, and no two of them stand against what
    /// the written order binds ([`Index::overlap`], [`Index::sharing`]),
    /// each before every later one. The steps are judged first, as two
    /// things further apart that stand the other way repeat what a step
    /// between them says.
    pub(super) fn ordered(
        &mut self,
        across: bool,
        items: &[Id],
        layers: Option<&[String]>,
        range: Span,
    ) {
        let before = self.diagnostics.len();
        for step in items.windows(2) {
            let (a, b) = (step[0], step[1]);
            if let Some((la, lb)) = self.ix.empty_step(across, a, b, layers) {
                let word = if across {
                    "left_to_right"
                } else {
                    "top_to_bottom"
                };
                let message = empty_step(word, (&self.name(a), &la), (&self.name(b), &lb), layers);
                self.fail(range, message);
                continue;
            }
            self.ordered_pair((across, true), a, b, layers, range);
        }
        if self.diagnostics.len() > before {
            return;
        }
        for (i, &a) in items.iter().enumerate() {
            for &b in items.iter().skip(i + 2) {
                self.ordered_pair((across, false), a, b, layers, range);
            }
        }
    }

    /// Two things that a list orders, `a` before `b`, `across` or up and
    /// down, `neighbours` in it or not, not against what the written order
    /// binds.
    fn ordered_pair(
        &mut self,
        (across, neighbours): (bool, bool),
        a: Id,
        b: Id,
        layers: Option<&[String]>,
        range: Span,
    ) {
        match across {
            true => {
                let column = |id: Id| match &self.v.thing(id).def {
                    Def::Column(_) => Some(id),
                    Def::Via(via) => Some(via.column),
                    _ => None,
                };
                let (Some(x), Some(y)) = (column(a), column(b)) else {
                    return;
                };
                let (Some(&px), Some(&py)) = (self.ix.column.get(&x), self.ix.column.get(&y))
                else {
                    return;
                };
                if px.0 != py.0 || px < py {
                    return;
                }
                // Check against the same bound relation and run membership
                // that expansion uses, including foreign via endpoints.
                let la = self.ix.orderable_layers_of(a);
                let lb = self.ix.orderable_layers_of(b);
                let stmt_layers: Vec<String> = la
                    .intersection(&lb)
                    .filter(|l| layers.is_none_or(|named| named.contains(*l)))
                    .cloned()
                    .collect();
                if stmt_layers.is_empty() {
                    return;
                }
                if x == y {
                    if !self.ix.column_may_split_into_runs(x) {
                        self.fail(
                            range,
                            format!(
                                "{} and {} are joins of the same column {}, which stands at one \
                                 x: this statement contradicts its vertical run",
                                self.name(a),
                                self.name(b),
                                self.name(x)
                            ),
                        );
                    }
                    return;
                }
                // `y` is written before `x` in `columns` (`py < px`). A via on
                // a column that can split across upright cell rail pins may
                // belong to a different run than the bound order; expansion's
                // run check judges those.
                let via_on_split = |id: Id, col: Id| {
                    matches!(self.v.thing(id).def, Def::Via(_))
                        && self.ix.column_may_split_into_runs(col)
                };
                if via_on_split(a, x) || via_on_split(b, y) {
                    return;
                }
                if let Some((_, _, bound_layers)) = self
                    .ix
                    .column_pairs
                    .iter()
                    .find(|(l, r, _)| *l == y && *r == x)
                    && !self.ix.cells_pin_only_overlap(y, x)
                {
                    let layer = bound_layers
                        .iter()
                        .find(|l| stmt_layers.contains(*l))
                        .or_else(|| bound_layers.first())
                        .expect("bound column pair has at least one layer");
                    self.fail(
                        range,
                        format!(
                            "{} stands right of {} by the order of `columns`, as their metal on {} \
                             overlaps in height: this statement is against the written order",
                            self.name(x),
                            self.name(y),
                            layer
                        ),
                    );
                    return;
                }
                if !self.ix.column_may_split_into_runs(x)
                    && !self.ix.column_may_split_into_runs(y)
                    && self.ix.bound_columns_forced(y, x)
                {
                    self.fail(
                        range,
                        format!(
                            "{} stands right of {} by the bound order of `columns`: this statement \
                             is against the written order",
                            self.name(x),
                            self.name(y)
                        ),
                    );
                }
            }
            false => {
                if let (Def::Via(va), Def::Via(vb)) = (&self.v.thing(a).def, &self.v.thing(b).def)
                    && va.column == vb.column
                {
                    let via_line = |via: Id| {
                        self.ix
                            .landings
                            .get(&va.column)?
                            .iter()
                            .find_map(|&(line, landed, _)| (landed == via).then_some(line))
                    };
                    if let (Some(la), Some(lb)) = (via_line(a), via_line(b))
                        && la != lb
                        && let Some(g) = self.ix.aligned_rail_group(la)
                        && self.ix.aligned_rail_group(lb) == Some(g)
                    {
                        self.fail(
                            range,
                            format!(
                                "{} and {} stand at one height, as {} and {} are held level by \
                                 {}: neither can stand above the other, so an order names one of the \
                                 two at most",
                                self.name(a),
                                self.name(b),
                                self.name(la),
                                self.name(lb),
                                self.ix.aligned_groups[g].by.by_phrase(),
                            ),
                        );
                        return;
                    }
                }
                let track = |id: Id| match &self.v.thing(id).def {
                    Def::Track(_) => Some(id),
                    Def::Wire(wire) => Some(wire.track),
                    Def::Via(via) => via.of.and_then(|w| match &self.v.thing(w).def {
                        Def::Wire(wire) => Some(wire.track),
                        _ => None,
                    }),
                    _ => None,
                };
                let (Some(x), Some(y)) = (track(a), track(b)) else {
                    return;
                };
                let (Some((fx, hx)), Some((fy, hy))) = (self.ix.height(x), self.ix.height(y))
                else {
                    return;
                };
                if fx != fy || hx < hy {
                    return;
                }
                // Two neighbours are judged by their tracks. Two further
                // apart, which a list orders where they share a layer
                // alone, only by the wires that they are or stand on.
                let own = |id: Id, wire: Id| match &self.v.thing(id).def {
                    Def::Wire(_) => id == wire,
                    Def::Via(via) => via.of == Some(wire),
                    _ => true,
                };
                let shared = self.ix.sharing(x, y, layers);
                let against = shared
                    .iter()
                    .find(|(u, v, _)| neighbours || (own(a, *u) && own(b, *v)));
                if let Some((.., layer)) = against {
                    self.fail(
                        range,
                        format!(
                            "{} stands below {} by the order of `rows`, as both have wires on \
                             {layer}: this statement is against the written order",
                            self.name(x),
                            self.name(y)
                        ),
                    );
                }
            }
        }
    }
}
