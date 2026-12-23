// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What heights a column reaches, and where the metal of two columns
//! overlaps in height: within one frame by the places of its lines, and
//! across frames by what the authored vertical relations prove
//! ([`VerticalOrder`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::variant::*;

use super::index::Index;
use super::vertical_order::{VNode, VerticalOrder};

impl<'v> Index<'v> {
    /// Lazily builds and returns the cross-frame [`VerticalOrder`].
    fn vertical_order(&self) -> &VerticalOrder {
        self.vertical.get_or_init(|| VerticalOrder::build(self))
    }

    #[cfg(test)]
    pub(crate) fn vertical_built(&self) -> bool {
        self.vertical.get().is_some()
    }

    #[cfg(test)]
    pub(crate) fn vertical_edge_count(&self) -> usize {
        self.vertical.get().map_or(0, VerticalOrder::edge_count)
    }

    #[cfg(test)]
    pub(crate) fn vertical_cached_anchors(&self) -> usize {
        self.vertical.get().map_or(0, VerticalOrder::cached_anchors)
    }

    /// Whether `column` has at least one landing in a frame other than its
    /// declaring frame (either foreign-only or mixed own-and-foreign).
    pub(crate) fn has_foreign_landing(&self, column: Id) -> bool {
        !self.has_foreign.is_empty() && self.has_foreign.contains(&column)
    }

    /// Where `column` has no landings in its own frame and at least one
    /// landing in another frame: `Some(Some(lf))` if all of its landings lie
    /// in the single foreign frame `lf`, or `Some(None)` if they span two or
    /// more foreign frames; `None` when it has an own-frame landing or no
    /// landings at all.
    pub(crate) fn foreign_only_frame(&self, column: Id) -> Option<Option<usize>> {
        if self.foreign_only.is_empty() {
            return None;
        }
        self.foreign_only.get(&column).copied()
    }

    /// `column`'s vertical span in `frame`'s lines, from its landings in
    /// `frame` and its `to` edges; `None` when it has neither.
    pub(crate) fn span_in_frame(&self, column: Id, frame: usize) -> Option<(isize, isize)> {
        let c = self.variant.column(column);
        let mut top: Option<isize> = None;
        let mut bottom: Option<isize> = None;
        for (line, ..) in self.landings.get(&column).into_iter().flatten() {
            if let Some(&(lf, at)) = self.line.get(line)
                && lf == frame
            {
                let at = at as isize;
                top = Some(top.map_or(at, |t| t.min(at)));
                bottom = Some(bottom.map_or(at, |b| b.max(at)));
            }
        }
        if c.to.contains(&Edge::Top) {
            top = Some(-1);
            bottom = bottom.or(Some(-1));
        }
        if c.to.contains(&Edge::Bottom) {
            bottom = Some(self.lines[frame].len() as isize);
            top = top.or(bottom);
        }
        top.zip(bottom)
    }

    /// The metal of `column` in `frame`'s lines, by layer and height: its
    /// own layer along its span in `frame`, and at each landing in `frame`,
    /// every layer from what it lands on to its own.
    fn metal_in_frame(&self, column: Id, frame: usize) -> Vec<(String, isize, isize)> {
        let c = self.variant.column(column);
        let mut metal = Vec::new();
        if let Some((top, bottom)) = self.span_in_frame(column, frame) {
            metal.push((c.layer.clone(), top, bottom));
        }
        for (line, _, from) in self.landings.get(&column).into_iter().flatten() {
            if let Some(&(lf, at)) = self.line.get(line)
                && lf == frame
            {
                for layer in self.between(from, &c.layer) {
                    metal.push((layer, at as isize, at as isize));
                }
            }
        }
        metal
    }

    /// All vertical station nodes of `column` across all frames (every landing
    /// via plus `Top` / `Bottom` for its `to` edges).
    fn column_vnodes(&self, column: Id) -> Vec<VNode> {
        let c = self.variant.column(column);
        let mut nodes = Vec::new();
        if c.to.contains(&Edge::Top) {
            nodes.push(VNode::Top);
        }
        for (_, via, _) in self.landings.get(&column).into_iter().flatten() {
            nodes.push(VNode::Via(*via));
        }
        if c.to.contains(&Edge::Bottom) {
            nodes.push(VNode::Bottom);
        }
        nodes
    }

    /// Effective vertical span of `column` in its declaring frame `f`'s line
    /// indices, mirroring expansion's per-end run bounds (`orders.rs`,
    /// `column_metal_in`):
    /// - For columns with no foreign landings, `self.span[column]`.
    /// - For foreign-only columns, full-frame `(-1, lines[f].len())`.
    /// - For mixed own-and-foreign columns, each end stays anchored at its
    ///   extreme own-frame landing (`own_top` / `own_bot`) when `VerticalOrder`
    ///   proves every foreign landing strictly on the interior side of that end
    ///   (and the column has no `to` edge on that side), and otherwise falls
    ///   back to `-1` / `lines[f].len()`.
    pub(crate) fn effective_span(&self, column: Id) -> Option<(isize, isize)> {
        if !self.has_foreign_landing(column) || self.foreign_only_frame(column).is_some() {
            return self.span.get(&column).copied();
        }
        let &(f, _) = self.column.get(&column)?;
        let c = self.variant.column(column);
        let own_aligned_groups: BTreeSet<usize> = self
            .landings
            .get(&column)
            .into_iter()
            .flatten()
            .filter_map(|&(line, ..)| {
                let &(lf, _) = self.line.get(&line)?;
                (lf == f).then(|| self.aligned_rail_group(line)).flatten()
            })
            .collect();
        let mut own_top: Option<usize> = None;
        let mut own_bot: Option<usize> = None;
        let mut own_top_vias: Vec<Id> = Vec::new();
        let mut own_bot_vias: Vec<Id> = Vec::new();
        let mut foreign_vias: Vec<Id> = Vec::new();
        for &(line, via, _) in self.landings.get(&column).into_iter().flatten() {
            let Some(&(lf, at)) = self.line.get(&line) else {
                continue;
            };
            if lf == f {
                match own_top {
                    None => {
                        own_top = Some(at);
                        own_top_vias.push(via);
                    }
                    Some(t) if at < t => {
                        own_top = Some(at);
                        own_top_vias.clear();
                        own_top_vias.push(via);
                    }
                    Some(t) if at == t => own_top_vias.push(via),
                    _ => {}
                }
                match own_bot {
                    None => {
                        own_bot = Some(at);
                        own_bot_vias.push(via);
                    }
                    Some(b) if at > b => {
                        own_bot = Some(at);
                        own_bot_vias.clear();
                        own_bot_vias.push(via);
                    }
                    Some(b) if at == b => own_bot_vias.push(via),
                    _ => {}
                }
            } else if !self
                .aligned_rail_group(line)
                .is_some_and(|g| own_aligned_groups.contains(&g))
            {
                foreign_vias.push(via);
            }
        }
        let full_top = -1isize;
        let full_bot = self.lines[f].len() as isize;
        let vertical = self.vertical_order();
        let top = if c.to.contains(&Edge::Top) {
            full_top
        } else if let Some(t) = own_top
            && foreign_vias.iter().all(|&vf| {
                own_top_vias.iter().any(|&vt| {
                    vertical.strictly_above_anchored(VNode::Via(vt), VNode::Via(vf), true)
                })
            })
        {
            t as isize
        } else {
            full_top
        };
        let bottom = if c.to.contains(&Edge::Bottom) {
            full_bot
        } else if let Some(b) = own_bot
            && foreign_vias.iter().all(|&vf| {
                own_bot_vias.iter().any(|&vb| {
                    vertical.strictly_above_anchored(VNode::Via(vf), VNode::Via(vb), false)
                })
            })
        {
            b as isize
        } else {
            full_bot
        };
        Some((top, bottom))
    }

    /// Metal extents of `column` for cross-frame overlap comparison: its own
    /// layer with both its effective line-index span in its declaring frame
    /// (`effective_span`, matching expansion's per-end run bounds) and all of
    /// its stations (`column_vnodes`), plus its own-frame landing via pads
    /// (including every metal layer merged into an aligned-rail station at a
    /// local landing, while keeping unmerged foreign landing via pads
    /// unprojected, as in [`Index::metal_of`]).
    fn foreign_metal_extents(&self, column: Id) -> Vec<(String, isize, isize, Vec<VNode>)> {
        let c = self.variant.column(column);
        let mut extents = Vec::new();
        if let Some((top, bottom)) = self.effective_span(column) {
            let stations = self.column_vnodes(column);
            if !stations.is_empty() {
                extents.push((c.layer.clone(), top, bottom, stations));
            }
        }
        let Some(&(f, _)) = self.column.get(&column) else {
            return extents;
        };
        let landings = self.landings.get(&column).map(Vec::as_slice).unwrap_or(&[]);
        let mut group_layers: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
        for (line, _, from) in landings {
            if let Some(gi) = self.aligned_rail_group(*line) {
                group_layers.entry(gi).or_default().push(from.as_str());
            }
        }
        let mut seen: BTreeSet<(String, isize)> = BTreeSet::new();
        for (line, via, from) in landings {
            if let Some(&(lf, at)) = self.line.get(line)
                && lf == f
            {
                let at = at as isize;
                let sources: Vec<&str> = match self.aligned_rail_group(*line) {
                    Some(gi) => group_layers
                        .get(&gi)
                        .cloned()
                        .unwrap_or_else(|| vec![from.as_str()]),
                    None => vec![from.as_str()],
                };
                for src in sources {
                    for layer in self.between(src, &c.layer) {
                        if seen.insert((layer.clone(), at)) {
                            extents.push((layer, at, at, vec![VNode::Via(*via)]));
                        }
                    }
                }
            }
        }
        extents
    }

    /// Overlap of columns `a` and `b` when at least one has a foreign-frame
    /// landing (foreign-only or mixed) and they do not share a single foreign
    /// frame: requires both line-index overlap under `effective_span` (matching
    /// expansion's per-end run bounds, including `Def::Cells` `above`/`below`
    /// tracks) and non-disjointness in [`VerticalOrder`].
    fn foreign_columns_overlap(&self, a: Id, b: Id, layers: Option<&[String]>) -> Vec<String> {
        let ea = self.foreign_metal_extents(a);
        let eb = self.foreign_metal_extents(b);
        let vertical = self.vertical_order();
        // Prefer anchoring reachability on the column with foreign landings
        // (usually fewer stations) so comparing one cross-frame column against
        // many local columns caches and reuses its reachability once.
        let anchor_a = match (self.has_foreign_landing(a), self.has_foreign_landing(b)) {
            (true, false) => true,
            (false, true) => false,
            _ => ea.len() <= eb.len(),
        };
        let mut found: Vec<String> = Vec::new();
        for (layer, ta, ba, sa) in &ea {
            let named = layers.is_none_or(|l| l.contains(layer));
            if named
                && !found.contains(layer)
                && eb.iter().any(|(lb, tb, bb, sb)| {
                    lb == layer && *ta <= *bb && *tb <= *ba && !vertical.disjoint(sa, sb, anchor_a)
                })
            {
                found.push(layer.clone());
            }
        }
        found
    }

    /// The layers on which columns `a` and `b` of one frame overlap in
    /// height, of `layers` where it names them: compared in their shared
    /// foreign frame when both land only in that one other frame, in their own
    /// frame when neither has a foreign landing, and via [`VerticalOrder`]
    /// (with conservative fallback for unresolved heights) otherwise.
    pub(crate) fn columns_overlap(&self, a: Id, b: Id, layers: Option<&[String]>) -> Vec<String> {
        if self.has_foreign.is_empty() {
            return self.overlap(&self.metal_of(a), &self.metal_of(b), layers);
        }
        if let (Some(Some(fa)), Some(Some(fb))) =
            (self.foreign_only_frame(a), self.foreign_only_frame(b))
            && fa == fb
        {
            return self.overlap(
                &self.metal_in_frame(a, fa),
                &self.metal_in_frame(b, fb),
                layers,
            );
        }
        if !self.has_foreign_landing(a) && !self.has_foreign_landing(b) {
            return self.overlap(&self.metal_of(a), &self.metal_of(b), layers);
        }
        self.foreign_columns_overlap(a, b, layers)
    }

    /// The metal of `column` in its frame, by layer and height (top and
    /// bottom in the frame's lines): its own layer along its height, and at
    /// each landing, every layer from what it lands on to its own.
    pub(crate) fn metal_of(&self, column: Id) -> Vec<(String, isize, isize)> {
        let c = self.variant.column(column);
        let mut metal = Vec::new();
        if let Some(&(top, bottom)) = self.span.get(&column) {
            metal.push((c.layer.clone(), top, bottom));
        }
        let Some(&(f, _)) = self.column.get(&column) else {
            return metal;
        };
        for (line, _, from) in self.landings.get(&column).into_iter().flatten() {
            if let Some(&(lf, at)) = self.line.get(line)
                && lf == f
            {
                for layer in self.between(from, &c.layer) {
                    metal.push((layer, at as isize, at as isize));
                }
            }
        }
        metal
    }

    /// Whether column `id`'s height reaches the place `at` of its frame's
    /// lines.
    pub(crate) fn reaches(&self, id: Id, at: isize) -> bool {
        self.span
            .get(&id)
            .is_some_and(|&(top, bottom)| top <= at && at <= bottom)
    }

    /// Whether column `id`'s height reaches `line` of its declaring frame: uses
    /// `self.span` for columns with no foreign-frame landings, and for columns
    /// with any foreign-frame landing (foreign-only or mixed) rules out heights
    /// that [`VerticalOrder`] proves strictly above or strictly below `line`
    /// while keeping the conservative fallback for unresolved heights.
    pub(crate) fn reaches_line(&self, id: Id, line: Id) -> bool {
        let Some(&(f, _)) = self.column.get(&id) else {
            return false;
        };
        let Some(&(lf, at)) = self.line.get(&line) else {
            return false;
        };
        if lf != f {
            return false;
        }
        if !self.has_foreign_landing(id) {
            return self.reaches(id, at as isize);
        }
        let Some((top, bottom)) = self.effective_span(id) else {
            return false;
        };
        if (at as isize) < top || (at as isize) > bottom {
            return false;
        }
        let stations = self.column_vnodes(id);
        !self
            .vertical_order()
            .disjoint_from_line(self.variant, &stations, line)
    }

    /// Whether column `id` may reach the continuous vertical interval spanned
    /// by `lines` (a non-empty slice of lines in `id`'s declaring frame): for
    /// own-frame columns, checks whether `self.span` overlaps any line in
    /// `lines`; for columns with any foreign-frame landing (foreign-only or
    /// mixed), requires `effective_span(id)` to overlap `lines`'s index range
    /// and returns `false` when [`VerticalOrder`] proves every station of `id`
    /// strictly above every line of `lines`, or strictly below every line of
    /// `lines` — never skipping metal that sits between two lines inside the
    /// interval.
    pub(crate) fn reaches_interval(&self, id: Id, lines: &[Id]) -> bool {
        if lines.is_empty() {
            return false;
        }
        if !self.has_foreign_landing(id) {
            return lines.iter().any(|&line| self.reaches_line(id, line));
        }
        let Some(&(f, _)) = self.column.get(&id) else {
            return false;
        };
        let mut min_at = usize::MAX;
        let mut max_at = 0usize;
        for line in lines {
            let Some(&(lf, at)) = self.line.get(line) else {
                return false;
            };
            if lf != f {
                return false;
            }
            min_at = min_at.min(at);
            max_at = max_at.max(at);
        }
        let Some((top, bottom)) = self.effective_span(id) else {
            return false;
        };
        if bottom < min_at as isize || top > max_at as isize {
            return false;
        }
        let stations = self.column_vnodes(id);
        !self
            .vertical_order()
            .disjoint_from_interval(self.variant, &stations, lines)
    }

    /// Whether `column` may reach height `h` (`self.lines[eval_f][h]`) of
    /// `eval_f`: exact `span_in_frame` when every landing of `column` lies in
    /// `eval_f` (or it has none), and `effective_span` (when `eval_f` is
    /// `column`'s declaring frame) plus `!VerticalOrder::disjoint_from_line`
    /// otherwise so cross-frame aggressors whose height cannot be ruled out
    /// stay caught.
    pub(crate) fn column_may_reach_line_in_frame(
        &self,
        column: Id,
        eval_f: usize,
        h: usize,
    ) -> bool {
        let all_in_eval_f = self
            .landings
            .get(&column)
            .into_iter()
            .flatten()
            .all(|(line, ..)| self.line.get(line).is_some_and(|&(lf, _)| lf == eval_f));
        if all_in_eval_f {
            return self
                .span_in_frame(column, eval_f)
                .is_some_and(|(t, b)| t <= h as isize && h as isize <= b);
        }
        if self.column.get(&column).is_some_and(|&(f, _)| f == eval_f)
            && !self
                .effective_span(column)
                .is_some_and(|(t, b)| t <= h as isize && h as isize <= b)
        {
            return false;
        }
        let line = self.lines[eval_f][h];
        let stations = self.column_vnodes(column);
        !self
            .vertical_order()
            .disjoint_from_line(self.variant, &stations, line)
    }

    /// Whether landing `via` is proven vertically disjoint from `line` by
    /// authored vertical relations.
    pub(crate) fn via_disjoint_from_line(&self, via: Id, line: Id) -> bool {
        self.vertical_order()
            .disjoint_from_line(self.variant, &[VNode::Via(via)], line)
    }

    /// Whether landing `via` is proven vertically disjoint from `column` by
    /// authored vertical relations when either column crosses frames (excluding
    /// pairs landing solely in one shared foreign frame, matching
    /// [`Index::columns_overlap`]).
    pub(crate) fn via_disjoint_from_column(&self, via: Id, column: Id) -> bool {
        let via_col = self.variant.via(via).column;
        if let (Some(Some(fa)), Some(Some(fb))) = (
            self.foreign_only_frame(via_col),
            self.foreign_only_frame(column),
        ) && fa == fb
        {
            return false;
        }
        if !self.has_foreign_landing(column) && !self.has_foreign_landing(via_col) {
            return false;
        }
        let stations = self.column_vnodes(column);
        self.vertical_order()
            .disjoint(&[VNode::Via(via)], &stations, true)
    }

    /// Whether `column` has enough stations outside line index `at` of its
    /// declaring frame `frame` (other own-frame landings, foreign-frame
    /// landings, or `to` edges) to potentially span strictly both above and
    /// below `at`.
    fn can_span_both_sides_of(&self, frame: usize, column: Id, at: isize) -> bool {
        let c = self.variant.column(column);
        let mut outside = c.to.len();
        for &(line, ..) in self.landings.get(&column).into_iter().flatten() {
            match self.line.get(&line) {
                Some(&(lf, idx)) if lf == frame && idx as isize == at => {}
                Some(_) => outside += 1,
                None => {}
            }
        }
        outside >= 2
    }

    /// Whether `column` has an `among`'s landing on a cell's pin at `line` (a
    /// `Def::Cells` band).
    fn has_cells_pin_landing(&self, column: Id, line: Id) -> bool {
        self.landings
            .get(&column)
            .into_iter()
            .flatten()
            .any(|(at, via, _)| *at == line && self.cells_pin_vias.contains(via))
    }

    /// Whether every height overlap between `metal_a` (of `col_a`) and
    /// `metal_b` (of `col_b`) in `frame`'s lines meets only at a `Def::Cells`
    /// row where neither interval passes strictly through that row and both
    /// columns land on pins of that row. The front end knows no pin heights, so
    /// whether those two face each other is left to expansion (`orders.rs`,
    /// `facing_on`).
    fn overlap_only_at_cells_pins(
        &self,
        frame: usize,
        col_a: Id,
        metal_a: &[(String, isize, isize)],
        col_b: Id,
        metal_b: &[(String, isize, isize)],
    ) -> bool {
        let mut any = false;
        for (l1, t1, b1) in metal_a {
            for (l2, t2, b2) in metal_b {
                if l1 != l2 || t1 > b2 || t2 > b1 {
                    continue;
                }
                any = true;
                let top = (*t1).max(*t2);
                let bottom = (*b1).min(*b2);
                if top != bottom {
                    return false;
                }
                let Ok(index) = usize::try_from(top) else {
                    return false;
                };
                let Some(&line) = self.lines[frame].get(index) else {
                    return false;
                };
                if !matches!(self.variant.thing(line).def, Def::Cells(_)) {
                    return false;
                }
                if (*t1 < top && top < *b1) || (*t2 < top && top < *b2) {
                    return false;
                }
                if !self.has_cells_pin_landing(col_a, line)
                    || !self.has_cells_pin_landing(col_b, line)
                {
                    return false;
                }
            }
        }
        any
    }

    /// Whether two columns `l` and `r` whose metal overlaps by line index
    /// (in their declaring frame, or in their shared foreign frame when both
    /// land only in that one other frame) meet only at a `Def::Cells` row where
    /// both land on pins of that row, leaving whether their placed y-ranges
    /// overlap to expansion.
    pub(super) fn cells_pin_only_overlap(&self, l: Id, r: Id) -> bool {
        let (Some(&(fl, _)), Some(&(fr, _))) = (self.column.get(&l), self.column.get(&r)) else {
            return false;
        };
        if fl != fr {
            return false;
        }
        if let (Some(Some(fa)), Some(Some(fb))) =
            (self.foreign_only_frame(l), self.foreign_only_frame(r))
            && fa == fb
        {
            return self.overlap_only_at_cells_pins(
                fa,
                l,
                &self.metal_in_frame(l, fa),
                r,
                &self.metal_in_frame(r, fb),
            );
        }
        if !self.has_foreign_landing(l) && !self.has_foreign_landing(r) {
            return self.overlap_only_at_cells_pins(fl, l, &self.metal_of(l), r, &self.metal_of(r));
        }
        // Mixed/cross-frame case: inspect every non-disjoint overlapping layer
        // extent from `foreign_metal_extents` (matching `foreign_columns_overlap`)
        // and defer to expansion whenever every such overlap meets only at a
        // `Def::Cells` row where neither extent can pass strictly through that
        // row and both columns land on pins of that row. This handles both
        // opposite-direction same-layer runs and different-layer pairs whose
        // only shared metal is one column's cell-pin via against the other's
        // run.
        let el = self.foreign_metal_extents(l);
        let er = self.foreign_metal_extents(r);
        let vertical = self.vertical_order();
        let anchor_l = match (self.has_foreign_landing(l), self.has_foreign_landing(r)) {
            (true, false) => true,
            (false, true) => false,
            _ => el.len() <= er.len(),
        };
        let mut any = false;
        for (l1, t1, b1, s1) in &el {
            for (l2, t2, b2, s2) in &er {
                if l1 != l2 || t1 > b2 || t2 > b1 || vertical.disjoint(s1, s2, anchor_l) {
                    continue;
                }
                any = true;
                let top = (*t1).max(*t2);
                let bottom = (*b1).min(*b2);
                if top != bottom {
                    return false;
                }
                let Ok(index) = usize::try_from(top) else {
                    return false;
                };
                let Some(&line) = self.lines[fl].get(index) else {
                    return false;
                };
                if !matches!(self.variant.thing(line).def, Def::Cells(_)) {
                    return false;
                }
                let l_through = *t1 < top && top < *b1 && self.can_span_both_sides_of(fl, l, top);
                let r_through = *t2 < top && top < *b2 && self.can_span_both_sides_of(fl, r, top);
                if l_through || r_through {
                    return false;
                }
                if !self.has_cells_pin_landing(l, line) || !self.has_cells_pin_landing(r, line) {
                    return false;
                }
            }
        }
        any
    }

    /// The aligned rail group index of `line`, if `line` is a rail held at one
    /// height with rails of other frames by `align_axes` or inter-frame straps.
    pub(crate) fn aligned_rail_group(&self, line: Id) -> Option<usize> {
        self.aligned_rails.get(&line).copied()
    }

    /// Whether lines `a` and `b` stand at one vertical station height for a
    /// column: identical line, or rails in the same aligned rail group.
    pub(crate) fn same_station_height(&self, a: Id, b: Id) -> bool {
        a == b
            || self
                .aligned_rail_group(a)
                .is_some_and(|g| self.aligned_rail_group(b) == Some(g))
    }

    /// Whether `column`'s physical station at `line` (including every aligned
    /// rail join merged into that station) spans `layer` between its landing
    /// layer(s) and `column`'s own layer.
    pub(crate) fn station_spans_layer(&self, column: Id, line: Id, layer: &str) -> bool {
        let c = self.variant.column(column);
        let at_metal = |l: &str| self.metals.iter().position(|m| m == l);
        let target = at_metal(layer);
        let col_level = at_metal(&c.layer);
        self.landings
            .get(&column)
            .into_iter()
            .flatten()
            .any(|(at, _, from)| {
                if !self.same_station_height(line, *at) {
                    return false;
                }
                match (at_metal(from), col_level, target) {
                    (Some(a), Some(b), Some(l)) => a.min(b) <= l && l <= a.max(b),
                    _ => from == layer || c.layer == layer,
                }
            })
    }

    /// The layers on which metal `a` and metal `b`, each by layer and
    /// height in one frame's lines ([`Index::metal_of`]), overlap in
    /// height, of `layers` where it names them, in the order in which `a`
    /// meets them: where the written order binds two columns left to right
    /// (stick_format.md, "What the order binds").
    pub(crate) fn overlap(
        &self,
        a: &[(String, isize, isize)],
        b: &[(String, isize, isize)],
        layers: Option<&[String]>,
    ) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for (layer, t1, b1) in a {
            let named = layers.is_none_or(|l| l.contains(layer));
            if named
                && !found.contains(layer)
                && b.iter()
                    .any(|(l, t2, b2)| l == layer && t1 <= b2 && t2 <= b1)
            {
                found.push(layer.clone());
            }
        }
        found
    }
}
