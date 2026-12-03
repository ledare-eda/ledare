// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Finalizing candidate diagonal cross-sections against merged electrical
//! nodes: post-cut KCL pruning, `O(Δi + Δj)` 1D staircase cut construction,
//! exact coboundary flips around shorted `SpecialNode`s, face-cut validation,
//! and length-weighted linear interpolation of exterior box-boundary potentials
//! for poly voltage-drop checks.

use std::ops::Range;

use super::pruning::{DiagGeom, DiagonalCut};
use super::trees::{LazyRectTree, SpecialTree};
use super::{
    BuiltDiagonal, DiagonalBudget, LayerSections, MOST_DIAGONAL_FACES, Mesh, RawMesh, Run, Span,
    SpecialNode, max, min,
};
use crate::Raised;
use crate::exact::{sign_side_doubled, sort_budgeted_by};

/// Builds the `O(Δi + Δj)` 1D strip of blocks in `B` that straddle or touch
/// the diagonal line `eval_point == 0`, exploiting IEEE-754 monotonicity.
fn build_diagonal_strip(
    mesh: &Mesh,
    geom: &DiagGeom,
    budget: &mut DiagonalBudget,
) -> Result<Vec<Range<usize>>, Raised> {
    let cols = geom.iq - geom.ip;
    budget.take_steps(cols.saturating_add(2 * (geom.j_hi - geom.j_lo)))?;
    let mut strip_j: Vec<Range<usize>> = Vec::with_capacity(cols);
    if geom.rising {
        let (mut j_bot, mut j_top) = (geom.j_lo, geom.j_lo);
        for i in geom.ip..geom.iq {
            while j_bot < geom.j_hi && geom.eval_point(mesh.xs[i], mesh.ys[j_bot + 1]) > 0.0 {
                j_bot += 1;
            }
            j_top = j_top.max(j_bot);
            while j_top < geom.j_hi && geom.eval_point(mesh.xs[i + 1], mesh.ys[j_top]) >= 0.0 {
                j_top += 1;
            }
            strip_j.push(j_bot..j_top);
        }
    } else {
        let (mut j_top, mut j_bot) = (geom.j_hi, geom.j_hi);
        for i in geom.ip..geom.iq {
            while j_top > geom.j_lo && geom.eval_point(mesh.xs[i], mesh.ys[j_top - 1]) > 0.0 {
                j_top -= 1;
            }
            j_bot = j_bot.min(j_top);
            while j_bot > geom.j_lo && geom.eval_point(mesh.xs[i + 1], mesh.ys[j_bot]) >= 0.0 {
                j_bot -= 1;
            }
            strip_j.push(j_bot..j_top);
        }
    }
    Ok(strip_j)
}

/// Determines any touching `SpecialNode` cells whose sides must be flipped via
/// exact coboundary so every shorted electrical node sits wholly on one side.
#[allow(clippy::too_many_arguments)]
fn collect_special_flips(
    layer: &str,
    net: &str,
    mesh: &Mesh,
    diag: &DiagonalCut,
    geom: &DiagGeom,
    specials: &[SpecialNode],
    touching: &[usize],
    budget: &mut DiagonalBudget,
) -> Result<Vec<(usize, usize, usize, i8)>, Raised> {
    let mut flips: Vec<(usize, usize, usize, i8)> = Vec::new();
    for &idx in touching {
        budget.take_step()?;
        let special = &specials[idx];
        budget.take_steps(special.cells.len())?;
        let mut in_box = false;
        let mut ambiguous = false;
        let mut has_low_ext = false;
        let mut has_high_ext = false;
        for &(k, bi, bj) in &special.cells {
            if geom.ip <= bi && bi < geom.iq && geom.j_lo <= bj && bj < geom.j_hi {
                in_box = true;
            } else if geom.in_ambiguous(bi, bj) {
                ambiguous = true;
            } else if geom.geom_high(mesh, k, bi, bj) {
                has_high_ext = true;
            } else {
                has_low_ext = true;
            }
        }
        if !in_box {
            continue;
        }
        if ambiguous {
            return Err(Raised::Electromigration(format!(
                "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm is bridged \
                 around its concave corner by a shorted node",
                net, layer, diag.x0, diag.y0, diag.x1, diag.y1
            )));
        }
        budget.take_steps(special.pin_points.len())?;
        let mut has_low_pin = false;
        let mut has_high_pin = false;
        for &(px2, py2) in &special.pin_points {
            let s = sign_side_doubled(px2, py2, diag.x0, diag.y0, diag.x1, diag.y1);
            if s < 0 {
                has_low_pin = true;
            } else if s > 0 {
                has_high_pin = true;
            }
        }
        if has_low_pin && has_high_pin {
            return Err(Raised::Electromigration(format!(
                "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm has pin \
                 exits on opposite sides merged into one electrical node",
                net, layer, diag.x0, diag.y0, diag.x1, diag.y1
            )));
        }
        let target_high = if has_low_pin {
            false
        } else if has_high_pin {
            true
        } else if has_low_ext && !has_high_ext {
            false
        } else if has_high_ext && !has_low_ext {
            true
        } else {
            geom.rect_high(special.bbox)
        };
        budget.take_steps(special.cells.len())?;
        for &(k, bi, bj) in &special.cells {
            let init_high = geom.geom_high(mesh, k, bi, bj);
            let delta = (target_high as i8) - (init_high as i8);
            if delta != 0 {
                flips.push((k, bi, bj, delta));
            }
        }
    }
    Ok(flips)
}

fn compact_cut_entries(
    entries: &mut Vec<(usize, i8)>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    if entries.is_empty() {
        return Ok(());
    }
    sort_budgeted_by(entries, |a, b| a.0.cmp(&b.0), || budget.take_step())?;
    budget.take_steps(entries.len())?;
    let mut write = 0usize;
    let mut i = 0usize;
    while i < entries.len() {
        let face = entries[i].0;
        let mut sum = 0i32;
        while i < entries.len() && entries[i].0 == face {
            sum += i32::from(entries[i].1);
            i += 1;
        }
        if sum != 0 {
            entries[write] = (face, sum.clamp(-128, 127) as i8);
            write += 1;
        }
    }
    entries.truncate(write);
    Ok(())
}

struct CutAccumulator {
    entries: Vec<(usize, i8)>,
    compact_limit: usize,
}

impl CutAccumulator {
    fn new(budget: &DiagonalBudget) -> Self {
        Self {
            entries: Vec::new(),
            compact_limit: budget.faces_left.saturating_mul(4),
        }
    }

    fn add(&mut self, face: usize, change: i8, budget: &mut DiagonalBudget) -> Result<(), Raised> {
        if change == 0 {
            return Ok(());
        }
        if budget.faces_left == 0 {
            return Err(Raised::Memory(format!(
                "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
            )));
        }
        self.entries.push((face, change));
        if self.entries.len() > self.compact_limit {
            compact_cut_entries(&mut self.entries, budget)?;
            if self.entries.len() > budget.faces_left {
                return Err(Raised::Memory(format!(
                    "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
                )));
            }
        }
        Ok(())
    }
}

fn validate_diagonal_faces(
    layer: &str,
    net: &str,
    first: usize,
    mesh: &Mesh,
    diag: &DiagonalCut,
    faces: &[(usize, i8)],
    root_of: &mut impl FnMut(usize) -> usize,
) -> Result<(), Raised> {
    if faces.is_empty() {
        return Err(Raised::Electromigration(format!(
            "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm has no \
             unshorted faces separating its sides",
            net, layer, diag.x0, diag.y0, diag.x1, diag.y1
        )));
    }
    for &(face, sign) in faces {
        if (sign != 1 && sign != -1)
            || root_of(first + mesh.a[face]) == root_of(first + mesh.b[face])
        {
            return Err(Raised::Electromigration(format!(
                "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm is bridged \
                 by a shorted cut, via array, or pin node across both sides",
                net, layer, diag.x0, diag.y0, diag.x1, diag.y1
            )));
        }
    }
    Ok(())
}

fn compact_poly_weights(
    entries: &mut Vec<(usize, f64)>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    if entries.is_empty() {
        return Ok(());
    }
    sort_budgeted_by(entries, |a, b| a.0.cmp(&b.0), || budget.take_step())?;
    budget.take_steps(entries.len())?;
    let mut write = 0usize;
    let mut i = 0usize;
    while i < entries.len() {
        let root = entries[i].0;
        let mut sum = 0.0;
        while i < entries.len() && entries[i].0 == root {
            sum += entries[i].1;
            i += 1;
        }
        entries[write] = (root, sum);
        write += 1;
    }
    entries.truncate(write);
    Ok(())
}

struct PolyWeightEnd {
    entries: Vec<(usize, f64)>,
    total: f64,
}

impl PolyWeightEnd {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            total: 0.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_edge(
        &mut self,
        mesh: &Mesh,
        first: usize,
        fs: &[usize],
        vertical: bool,
        compact_limit: usize,
        root_of: &mut impl FnMut(usize) -> usize,
        budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        budget.take_steps(fs.len())?;
        for &face in fs {
            let ca = mesh.cells[mesh.a[face]];
            let cb = mesh.cells[mesh.b[face]];
            let (len, da, db) = if vertical {
                let lo = max(ca[1], cb[1]);
                let hi = min(ca[3], cb[3]);
                (hi - lo, (ca[2] - ca[0]) * 0.5, (cb[2] - cb[0]) * 0.5)
            } else {
                let lo = max(ca[0], cb[0]);
                let hi = min(ca[2], cb[2]);
                (hi - lo, (ca[3] - ca[1]) * 0.5, (cb[3] - cb[1]) * 0.5)
            };
            if len <= 0.0 {
                continue;
            }
            if budget.faces_left == 0 {
                return Err(Raised::Memory(format!(
                    "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
                )));
            }
            let span = da + db;
            let (wa, wb) = if span > 0.0 {
                (db / span, da / span)
            } else {
                (0.5, 0.5)
            };
            self.entries.push((root_of(first + mesh.a[face]), len * wa));
            self.entries.push((root_of(first + mesh.b[face]), len * wb));
            if self.entries.len() > compact_limit {
                compact_poly_weights(&mut self.entries, budget)?;
                if self.entries.len() > budget.faces_left {
                    return Err(Raised::Memory(format!(
                        "more than {MOST_DIAGONAL_FACES} diagonal cross-section face entries"
                    )));
                }
            }
            self.total += len;
        }
        Ok(())
    }

    fn finalize(mut self, budget: &mut DiagonalBudget) -> Result<Vec<(usize, f64)>, Raised> {
        compact_poly_weights(&mut self.entries, budget)?;
        budget.take_faces(self.entries.len())?;
        if self.total > 0.0 {
            for (_, w) in &mut self.entries {
                *w /= self.total;
            }
            Ok(self.entries)
        } else {
            Ok(Vec::new())
        }
    }
}

type WeightedRoots = Vec<(usize, f64)>;

impl RawMesh {
    /// Visits every face touching a block in the 1D diagonal strip `strip_j`
    /// once, passing `(face, a_high, b_high)` in deterministic traversal order.
    fn for_each_strip_face(
        &self,
        geom: &DiagGeom,
        strip_j: &[Range<usize>],
        budget: &mut DiagonalBudget,
        mut visit: impl FnMut(usize, bool, bool, &mut DiagonalBudget) -> Result<(), Raised>,
    ) -> Result<(), Raised> {
        let mesh = &self.mesh;
        let in_strip = |bi: usize, bj: usize| -> bool {
            geom.ip <= bi && bi < geom.iq && strip_j[bi - geom.ip].contains(&bj)
        };
        for (offset, range) in strip_j.iter().enumerate() {
            let i = geom.ip + offset;
            for j in range.clone() {
                budget.take_step()?;
                if let Some(internal) = self.block_internal.get(&(i, j)) {
                    budget.take_steps(internal.len())?;
                    for face in internal.clone() {
                        visit(
                            face,
                            geom.geom_high(mesh, mesh.a[face], i, j),
                            geom.geom_high(mesh, mesh.b[face], i, j),
                            budget,
                        )?;
                    }
                }
                if i > 0
                    && let Some(fs) = self.right_faces.get(&(i - 1, j))
                {
                    budget.take_steps(fs.len())?;
                    for &face in fs {
                        visit(
                            face,
                            geom.geom_high(mesh, mesh.a[face], i - 1, j),
                            geom.geom_high(mesh, mesh.b[face], i, j),
                            budget,
                        )?;
                    }
                }
                if j > 0
                    && let Some(fs) = self.above_faces.get(&(i, j - 1))
                {
                    budget.take_steps(fs.len())?;
                    for &face in fs {
                        visit(
                            face,
                            geom.geom_high(mesh, mesh.a[face], i, j - 1),
                            geom.geom_high(mesh, mesh.b[face], i, j),
                            budget,
                        )?;
                    }
                }
                if !in_strip(i + 1, j)
                    && let Some(fs) = self.right_faces.get(&(i, j))
                {
                    budget.take_steps(fs.len())?;
                    for &face in fs {
                        visit(
                            face,
                            geom.geom_high(mesh, mesh.a[face], i, j),
                            geom.geom_high(mesh, mesh.b[face], i + 1, j),
                            budget,
                        )?;
                    }
                }
                if !in_strip(i, j + 1)
                    && let Some(fs) = self.above_faces.get(&(i, j))
                {
                    budget.take_steps(fs.len())?;
                    for &face in fs {
                        visit(
                            face,
                            geom.geom_high(mesh, mesh.a[face], i, j),
                            geom.geom_high(mesh, mesh.b[face], i, j + 1),
                            budget,
                        )?;
                    }
                }
            }
        }
        Ok(())
    }

    fn build_unflipped_cut(
        &self,
        geom: &DiagGeom,
        strip_j: &[Range<usize>],
        budget: &mut DiagonalBudget,
    ) -> Result<Vec<(usize, i8)>, Raised> {
        let mut faces = Vec::new();
        self.for_each_strip_face(geom, strip_j, budget, |face, a_high, b_high, budget| {
            if !a_high && b_high {
                budget.take_faces(1)?;
                faces.push((face, 1));
            } else if a_high && !b_high {
                budget.take_faces(1)?;
                faces.push((face, -1));
            }
            Ok(())
        })?;
        sort_budgeted_by(&mut faces, |a, b| a.0.cmp(&b.0), || budget.take_step())?;
        Ok(faces)
    }

    fn apply_coboundary_flips(
        &self,
        flips: &[(usize, usize, usize, i8)],
        acc: &mut CutAccumulator,
        budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        let mesh = &self.mesh;
        for &(k, bi, bj, delta) in flips {
            budget.take_step()?;
            let block = mesh.blocks[&(bi, bj)];
            let local = k - block.first;
            let (s, t) = (local / block.q, local % block.q);
            if let Some(internal) = self.block_internal.get(&(bi, bj)) {
                let base = internal.start;
                let (p, q) = (block.p, block.q);
                let pos = |cs: usize, ct: usize| -> usize {
                    if cs + 1 < p {
                        base + cs * (2 * q - 1) + 2 * ct
                    } else {
                        base + (p - 1) * (2 * q - 1) + ct
                    }
                };
                if s + 1 < p {
                    let f = pos(s, t);
                    debug_assert_eq!(mesh.a[f], k);
                    acc.add(f, -delta, budget)?;
                }
                if t + 1 < q {
                    let f = pos(s, t) + usize::from(s + 1 < p);
                    debug_assert_eq!(mesh.a[f], k);
                    acc.add(f, -delta, budget)?;
                }
                if s > 0 {
                    let f = pos(s - 1, t);
                    debug_assert_eq!(mesh.b[f], k);
                    acc.add(f, delta, budget)?;
                }
                if t > 0 {
                    let f = pos(s, t - 1) + usize::from(s + 1 < p);
                    debug_assert_eq!(mesh.b[f], k);
                    acc.add(f, delta, budget)?;
                }
            }
            if s == 0
                && bi > 0
                && let Some(fs) = self.right_faces.get(&(bi - 1, bj))
            {
                budget.take_steps(fs.len())?;
                for &f in fs {
                    if mesh.b[f] == k {
                        acc.add(f, delta, budget)?;
                    }
                }
            }
            if s + 1 == block.p
                && let Some(fs) = self.right_faces.get(&(bi, bj))
            {
                budget.take_steps(fs.len())?;
                for &f in fs {
                    if mesh.a[f] == k {
                        acc.add(f, -delta, budget)?;
                    }
                }
            }
            if t == 0
                && bj > 0
                && let Some(fs) = self.above_faces.get(&(bi, bj - 1))
            {
                budget.take_steps(fs.len())?;
                for &f in fs {
                    if mesh.b[f] == k {
                        acc.add(f, delta, budget)?;
                    }
                }
            }
            if t + 1 == block.q
                && let Some(fs) = self.above_faces.get(&(bi, bj))
            {
                budget.take_steps(fs.len())?;
                for &f in fs {
                    if mesh.a[f] == k {
                        acc.add(f, -delta, budget)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn build_flipped_cut(
        &self,
        geom: &DiagGeom,
        strip_j: &[Range<usize>],
        flips: &[(usize, usize, usize, i8)],
        budget: &mut DiagonalBudget,
    ) -> Result<Vec<(usize, i8)>, Raised> {
        // Start from the initial 1D geometric cut C_0, then apply exact
        // coboundary flips `c[f] += delta(b) - delta(a)` for every flipped cell
        // of every touching special node. Accumulate in deterministic traversal
        // order and fold with `sort_budgeted_by` so step counts never depend on
        // HashMap seeds and stay O(1) per face touch.
        let mut acc = CutAccumulator::new(budget);
        self.for_each_strip_face(geom, strip_j, budget, |face, a_high, b_high, budget| {
            acc.add(face, (b_high as i8) - (a_high as i8), budget)
        })?;
        self.apply_coboundary_flips(flips, &mut acc, budget)?;
        compact_cut_entries(&mut acc.entries, budget)?;
        budget.take_faces(acc.entries.len())?;
        Ok(acc.entries)
    }

    /// Fixed physical boundary averages on `∂B_low` and `∂B_high` for poly
    /// layers (used by the poly DC voltage-drop check), using length-weighted
    /// linear interpolation onto the box's exterior lines.
    fn compute_poly_boundary_ends(
        &self,
        first: usize,
        geom: &DiagGeom,
        root_of: &mut impl FnMut(usize) -> usize,
        budget: &mut DiagonalBudget,
    ) -> Result<(WeightedRoots, WeightedRoots), Raised> {
        let mut low = PolyWeightEnd::new();
        let mut high = PolyWeightEnd::new();
        let compact_limit = budget.faces_left.saturating_mul(4);
        budget.take_steps((geom.j_hi - geom.j_lo).saturating_add(geom.iq - geom.ip))?;
        for j in geom.j_lo..geom.j_hi {
            if let Some(prev_i) = geom.ip.checked_sub(1)
                && let Some(fs) = self.right_faces.get(&(prev_i, j))
            {
                low.add_edge(&self.mesh, first, fs, true, compact_limit, root_of, budget)?;
            }
            if let Some(last_i) = geom.iq.checked_sub(1)
                && let Some(fs) = self.right_faces.get(&(last_i, j))
            {
                high.add_edge(&self.mesh, first, fs, true, compact_limit, root_of, budget)?;
            }
        }
        for i in geom.ip..geom.iq {
            if let Some(prev_j) = geom.j_lo.checked_sub(1)
                && let Some(fs) = self.above_faces.get(&(i, prev_j))
            {
                let target = if geom.rising { &mut high } else { &mut low };
                target.add_edge(&self.mesh, first, fs, false, compact_limit, root_of, budget)?;
            }
            if let Some(last_j) = geom.j_hi.checked_sub(1)
                && let Some(fs) = self.above_faces.get(&(i, last_j))
            {
                let target = if geom.rising { &mut low } else { &mut high };
                target.add_edge(&self.mesh, first, fs, false, compact_limit, root_of, budget)?;
            }
        }
        let low_end = low.finalize(budget)?;
        let high_end = high.finalize(budget)?;
        Ok((low_end, high_end))
    }

    /// Builds finalized diagonal cross-sections against the network's final
    /// electrical nodes: applies post-cut sound KCL bounds (single-node inlet
    /// and stacked-cut wire-pad bounds), deforms each surviving cut around any
    /// shorted electrical node via exact coboundary so no shorted node is ever
    /// split, validates the cut, and records each diagonal's physical
    /// box-boundary ends.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finalize_diagonals(
        &self,
        layer: &str,
        net: &str,
        first: usize,
        root_of: &mut impl FnMut(usize) -> usize,
        specials: &[SpecialNode],
        face_tree: &mut LazyRectTree<'_>,
        sections: LayerSections,
        budget: &mut DiagonalBudget,
    ) -> Result<Vec<BuiltDiagonal>, Raised> {
        if self.diagonals.is_empty() || !sections.has_sections() {
            return Ok(Vec::new());
        }
        budget.take_steps(specials.len())?;
        let special_tree = SpecialTree::build(specials, budget)?;
        let mut built = Vec::new();
        let mut touching = Vec::new();
        for diag in &self.diagonals {
            budget.take_step()?;
            if let LayerSections::CurrentDensity(multi_factor) = sections
                && self.pruned_with_final_nodes(
                    diag,
                    specials,
                    &special_tree,
                    face_tree,
                    multi_factor,
                    budget,
                )?
            {
                continue;
            }
            budget.take_diagonal()?;
            touching.clear();
            let geom = DiagGeom::new(&self.mesh, diag);
            special_tree.collect_straddling(
                &geom.box_query(),
                diag.rising,
                &|x, y| geom.eval_point(x, y),
                &mut touching,
                budget,
            )?;
            built.push(self.diagonal_run(
                layer, net, first, diag, &geom, root_of, specials, &touching, budget,
            )?);
        }
        Ok(built)
    }

    #[allow(clippy::too_many_arguments)]
    fn diagonal_run(
        &self,
        layer: &str,
        net: &str,
        first: usize,
        diag: &DiagonalCut,
        geom: &DiagGeom,
        root_of: &mut impl FnMut(usize) -> usize,
        specials: &[SpecialNode],
        touching: &[usize],
        budget: &mut DiagonalBudget,
    ) -> Result<BuiltDiagonal, Raised> {
        let strip_j = build_diagonal_strip(&self.mesh, geom, budget)?;
        let flips = collect_special_flips(
            layer, net, &self.mesh, diag, geom, specials, touching, budget,
        )?;
        let faces = if flips.is_empty() {
            self.build_unflipped_cut(geom, &strip_j, budget)?
        } else {
            self.build_flipped_cut(geom, &strip_j, &flips, budget)?
        };
        validate_diagonal_faces(layer, net, first, &self.mesh, diag, &faces, root_of)?;
        let (low_end, high_end) = if layer == "poly" {
            self.compute_poly_boundary_ends(first, geom, root_of, budget)?
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(BuiltDiagonal {
            run: Run {
                span: Span::Diagonal {
                    x0: diag.x0,
                    y0: diag.y0,
                    x1: diag.x1,
                    y1: diag.y1,
                },
                faces,
            },
            low_end,
            high_end,
        })
    }
}

#[cfg(test)]
#[path = "finalize_tests.rs"]
mod tests;
