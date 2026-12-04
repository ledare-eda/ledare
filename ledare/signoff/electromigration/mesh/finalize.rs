// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Post-cut diagonal cross-section finalization on quadtree meshes:
//! reflection-equivariant whole-section `{D_L, D_H}` tie handling, exact
//! coboundary deformation around merged `SpecialNode`s, conservative
//! final-electrical-graph `±∂_G(R)` pruning evaluated over full collapsible
//! pairs before discarding representatives, unshorted-face validation, and
//! fixed open-port `SectionEnds` sampling for `poly` voltage-drop checks.

use std::collections::{BTreeMap, HashMap, HashSet};

use geometry::Rect;

use super::clip::FaceGeom;
use super::coords::{ExactCoord, LineKey, LocalDiagLine, exact_midpoint_side_of_diagonal};
use super::discovery::DiagonalCut;
use super::ortho::{
    AxisWitnessFamily, CleanChordMeta, PolyEnds, RootGraph, normalize_weight_map,
    sample_line_weights,
};
use super::ortho_split::OrthoSplitPruner;
use super::pruning::WitnessIndex;
use super::quadtree::PieceFeatures;
use super::trees::SpecialTree;
use super::{
    Axis, BuiltDiagonal, DiagonalBudget, LayerSections, Mesh, RawMesh, Run, Span, SpecialNode,
};
use crate::Raised;
use crate::exact::{sign_side_doubled, sort_budgeted_by};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OutsideSide {
    Low,
    High,
    Ambiguous,
}

pub(super) fn cell_outside_box_side(mesh: &Mesh, cell: usize, diag: &DiagonalCut) -> OutsideSide {
    let y_lo = diag.y0.min(diag.y1);
    let y_hi = diag.y0.max(diag.y1);
    let (is_left, is_right, is_below, is_above) =
        if let Some([ex0, ey0, ex1, ey1]) = mesh.local_cells[cell].exact_bounds(&mesh.space) {
            let bx0 = ExactCoord::from_int(i128::from(diag.x0) - i128::from(mesh.space.origin.0));
            let bx1 = ExactCoord::from_int(i128::from(diag.x1) - i128::from(mesh.space.origin.0));
            let by0 = ExactCoord::from_int(i128::from(y_lo) - i128::from(mesh.space.origin.1));
            let by1 = ExactCoord::from_int(i128::from(y_hi) - i128::from(mesh.space.origin.1));
            (ex1 <= bx0, ex0 >= bx1, ey1 <= by0, ey0 >= by1)
        } else {
            let b = mesh.local_cells[cell].local_f64_box(&mesh.space);
            let bx0 = mesh.space.world_int_to_centered_f64(diag.x0, true);
            let bx1 = mesh.space.world_int_to_centered_f64(diag.x1, true);
            let by0 = mesh.space.world_int_to_centered_f64(y_lo, false);
            let by1 = mesh.space.world_int_to_centered_f64(y_hi, false);
            (b[2] <= bx0, b[0] >= bx1, b[3] <= by0, b[1] >= by1)
        };
    if diag.rising {
        if (is_left && is_below) || (is_right && is_above) {
            OutsideSide::Ambiguous
        } else if is_left || is_above {
            OutsideSide::Low
        } else {
            OutsideSide::High
        }
    } else if (is_left && is_above) || (is_right && is_below) {
        OutsideSide::Ambiguous
    } else if is_left || is_below {
        OutsideSide::Low
    } else {
        OutsideSide::High
    }
}

fn cell_init_side(
    mesh: &Mesh,
    cell: usize,
    diag: &DiagonalCut,
    b_rect: &Rect,
    tie_side: i8,
) -> Option<(i8, bool)> {
    if mesh.local_cells[cell].overlaps_world_rect(b_rect, &mesh.space) {
        let s = mesh.local_cells[cell].side_of_diagonal(
            diag.x0,
            diag.y0,
            diag.x1,
            diag.y1,
            diag.rising,
            &mesh.space,
        );
        Some(if s == 0 { (tie_side, true) } else { (s, false) })
    } else {
        match cell_outside_box_side(mesh, cell, diag) {
            OutsideSide::Low => Some((-1, false)),
            OutsideSide::High => Some((1, false)),
            OutsideSide::Ambiguous => None,
        }
    }
}

pub(super) fn spec_side_of_diagonal(spec: &SpecialNode, diag: &DiagonalCut, mesh: &Mesh) -> i8 {
    if let Some(ex) = spec.exact_box {
        exact_midpoint_side_of_diagonal(
            ex,
            diag.x0,
            diag.y0,
            diag.x1,
            diag.y1,
            diag.rising,
            mesh.space.origin,
        )
    } else {
        let y_lo = diag.y0.min(diag.y1);
        let y_hi = diag.y0.max(diag.y1);
        let xp = mesh.space.world_int_to_centered_f64(diag.x0, true);
        let xq = mesh.space.world_int_to_centered_f64(diag.x1, true);
        let yl = mesh.space.world_int_to_centered_f64(y_lo, false);
        let yh = mesh.space.world_int_to_centered_f64(y_hi, false);
        let dx = (i128::from(diag.x1) - i128::from(diag.x0)) as f64;
        let h = (i128::from(y_hi) - i128::from(y_lo)) as f64;
        let [cx0, cy0, cx1, cy1] = spec.local_box;
        let ox = (cx0 - xp) + (cx1 - xq);
        let oy = (cy0 - yl) + (cy1 - yh);
        let val = if diag.rising {
            ox * h - oy * dx
        } else {
            ox * h + oy * dx
        };
        if val < 0.0 {
            -1
        } else if val > 0.0 {
            1
        } else {
            0
        }
    }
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
            compact_limit: budget.faces_left.saturating_mul(4).max(64),
        }
    }

    fn add(&mut self, face: usize, change: i8, budget: &mut DiagonalBudget) -> Result<(), Raised> {
        if change == 0 {
            return Ok(());
        }
        if budget.faces_left == 0 {
            return Err(budget.refuse_faces(1));
        }
        self.entries.push((face, change));
        if self.entries.len() > self.compact_limit {
            compact_cut_entries(&mut self.entries, budget)?;
            if self.entries.len() > budget.faces_left {
                return Err(budget.refuse_faces(self.entries.len()));
            }
        }
        Ok(())
    }
}

struct DiagVariant {
    faces: Vec<(usize, i8)>,
    /// Final assigned side (`-1` or `+1`) for every local root in `B_cells` or
    /// any touching `SpecialNode`.
    root_side: HashMap<usize, i8>,
    /// True when at least one cell or touching `SpecialNode` had its midpoint
    /// lie exactly on the diagonal line (`s == 0`), so `tie_side` may change
    /// the variant.
    had_tie: bool,
}

#[allow(clippy::too_many_arguments)]
fn collect_special_flips(
    layer: &str,
    net: &str,
    mesh: &Mesh,
    graph: &RootGraph,
    diag: &DiagonalCut,
    b_rect: &Rect,
    specials: &[SpecialNode],
    touching: &[usize],
    tie_side: i8,
    root_side: &mut HashMap<usize, i8>,
    had_tie: &mut bool,
    budget: &mut DiagonalBudget,
) -> Result<Vec<(usize, i8)>, Raised> {
    let mut flips: Vec<(usize, i8)> = Vec::new();
    for &idx in touching {
        budget.take_step()?;
        let spec = &specials[idx];
        budget.take_steps(spec.cells.len())?;
        let mut in_box = false;
        let mut ambiguous = false;
        let mut has_low_ext = false;
        let mut has_high_ext = false;
        for &c in &spec.cells {
            if mesh.local_cells[c].overlaps_world_rect(b_rect, &mesh.space) {
                in_box = true;
            } else {
                match cell_outside_box_side(mesh, c, diag) {
                    OutsideSide::Ambiguous => ambiguous = true,
                    OutsideSide::Low => has_low_ext = true,
                    OutsideSide::High => has_high_ext = true,
                }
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
        budget.take_steps(spec.pins.len())?;
        let mut has_low_pin = false;
        let mut has_high_pin = false;
        for &(px2, py2) in &spec.pins {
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
        let target_side = if has_low_pin {
            -1
        } else if has_high_pin {
            1
        } else if has_low_ext && !has_high_ext {
            -1
        } else if has_high_ext && !has_low_ext {
            1
        } else {
            let s = spec_side_of_diagonal(spec, diag, mesh);
            if s == 0 {
                *had_tie = true;
                tie_side
            } else {
                s
            }
        };
        if let Some(&local_r) = graph.global_to_local.get(&spec.root) {
            root_side.insert(local_r, target_side);
        }
        budget.take_steps(spec.cells.len())?;
        for &c in &spec.cells {
            let (init_side, tied) =
                cell_init_side(mesh, c, diag, b_rect, tie_side).expect("non-ambiguous");
            *had_tie |= tied;
            if init_side != target_side {
                let delta = (target_side - init_side) / 2;
                flips.push((c, delta));
            }
        }
    }
    Ok(flips)
}

#[allow(clippy::too_many_arguments)]
fn build_diagonal_variant(
    layer: &str,
    net: &str,
    mesh: &Mesh,
    graph: &RootGraph,
    diag: &DiagonalCut,
    b_rect: &Rect,
    b_cells: &[usize],
    specials: &[SpecialNode],
    touching: &[usize],
    tie_side: i8,
    budget: &mut DiagonalBudget,
) -> Result<DiagVariant, Raised> {
    let mut root_side: HashMap<usize, i8> = HashMap::with_capacity(b_cells.len());
    let mut seen_faces: HashSet<usize> = HashSet::new();
    let mut acc = CutAccumulator::new(budget);
    let mut had_tie = false;

    for &c in b_cells {
        let (sc, tc) = cell_init_side(mesh, c, diag, b_rect, tie_side).expect("in box");
        had_tie |= tc;
        root_side.entry(graph.cell_root[c]).or_insert(sc);
        let incident = graph.cell_faces(c);
        budget.take_steps(incident.len().max(1))?;
        for &f in incident {
            if !seen_faces.insert(f) {
                continue;
            }
            let a = mesh.a[f];
            let b = mesh.b[f];
            let Some((sa, ta)) = cell_init_side(mesh, a, diag, b_rect, tie_side) else {
                continue;
            };
            let Some((sb, tb)) = cell_init_side(mesh, b, diag, b_rect, tie_side) else {
                continue;
            };
            had_tie |= ta | tb;
            if sa != sb {
                acc.add(f, (sb - sa) / 2, budget)?;
            }
        }
    }

    let flips = collect_special_flips(
        layer,
        net,
        mesh,
        graph,
        diag,
        b_rect,
        specials,
        touching,
        tie_side,
        &mut root_side,
        &mut had_tie,
        budget,
    )?;
    for &(c, delta) in &flips {
        let incident = graph.cell_faces(c);
        budget.take_steps(incident.len().max(1))?;
        for &f in incident {
            if mesh.a[f] == c {
                acc.add(f, -delta, budget)?;
            } else {
                acc.add(f, delta, budget)?;
            }
        }
    }
    compact_cut_entries(&mut acc.entries, budget)?;
    Ok(DiagVariant {
        faces: acc.entries,
        root_side,
        had_tie,
    })
}

fn validate_diagonal_faces(
    layer: &str,
    net: &str,
    mesh: &Mesh,
    graph: &RootGraph,
    diag: &DiagonalCut,
    faces: &[(usize, i8)],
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
            || graph.cell_root[mesh.a[face]] == graph.cell_root[mesh.b[face]]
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

#[allow(clippy::too_many_arguments)]
fn sample_open_port(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    features: &PieceFeatures,
    axis: Axis,
    world_at: i64,
    world_lo: i64,
    world_hi: i64,
    acc: &mut BTreeMap<i64, f64>,
    budget: &mut DiagonalBudget,
) -> Result<f64, Raised> {
    let along_x = axis == Axis::X;
    let (orig_at, orig_tr) = if along_x {
        (mesh.space.origin.0, mesh.space.origin.1)
    } else {
        (mesh.space.origin.1, mesh.space.origin.0)
    };
    let at_int = i128::from(world_at) - i128::from(orig_at);
    let lo_int = i128::from(world_lo) - i128::from(orig_tr);
    let hi_int = i128::from(world_hi) - i128::from(orig_tr);
    let chords = if along_x {
        features.h_bvh.interior_chords_in_range_x_exact_budgeted(
            ExactCoord::from_int(at_int),
            lo_int,
            hi_int,
            &mut |n| budget.take_steps(n),
        )?
    } else {
        features.v_bvh.interior_chords_in_range_y_exact_budgeted(
            ExactCoord::from_int(at_int),
            lo_int,
            hi_int,
            &mut |n| budget.take_steps(n),
        )?
    };
    let centered = mesh.space.scale_shift.is_none();
    let at_local = if centered {
        mesh.space.local_int_to_centered_f64(at_int, along_x)
    } else {
        at_int as f64
    };
    let mut total = 0.0;
    for (c0, c1) in chords {
        let s0 = c0.max(lo_int);
        let s1 = c1.min(hi_int);
        if s1 <= s0 {
            continue;
        }
        let (lo_local, hi_local) = if centered {
            (
                mesh.space.local_int_to_centered_f64(s0, !along_x),
                mesh.space.local_int_to_centered_f64(s1, !along_x),
            )
        } else {
            (s0 as f64, s1 as f64)
        };
        total += sample_line_weights(
            mesh,
            face_geom,
            graph,
            axis,
            at_local,
            lo_local,
            hi_local,
            acc,
            &mut |n| budget.take_steps(n),
        )?;
    }
    Ok(total)
}

fn compute_poly_diagonal_ends(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    features: &PieceFeatures,
    diag: &DiagonalCut,
    copies: usize,
    budget: &mut DiagonalBudget,
) -> Result<PolyEnds, Raised> {
    if budget.faces_left == 0 {
        return Err(budget.refuse_faces(1));
    }
    let y_lo = diag.y0.min(diag.y1);
    let y_hi = diag.y0.max(diag.y1);
    let mut low_acc = BTreeMap::new();
    let mut high_acc = BTreeMap::new();

    let mut low_len = sample_open_port(
        mesh,
        face_geom,
        graph,
        features,
        Axis::X,
        diag.x0,
        y_lo,
        y_hi,
        &mut low_acc,
        budget,
    )?;
    let low_cost = low_acc.len().saturating_mul(copies);
    if low_cost > budget.faces_left {
        return Err(budget.refuse_faces(low_cost));
    }
    let mut high_len = sample_open_port(
        mesh,
        face_geom,
        graph,
        features,
        Axis::X,
        diag.x1,
        y_lo,
        y_hi,
        &mut high_acc,
        budget,
    )?;
    let both_cost = low_acc
        .len()
        .saturating_add(high_acc.len())
        .saturating_mul(copies);
    if both_cost > budget.faces_left {
        return Err(budget.refuse_faces(both_cost));
    }
    if diag.rising {
        low_len += sample_open_port(
            mesh,
            face_geom,
            graph,
            features,
            Axis::Y,
            y_hi,
            diag.x0,
            diag.x1,
            &mut low_acc,
            budget,
        )?;
        let cost = low_acc
            .len()
            .saturating_add(high_acc.len())
            .saturating_mul(copies);
        if cost > budget.faces_left {
            return Err(budget.refuse_faces(cost));
        }
        high_len += sample_open_port(
            mesh,
            face_geom,
            graph,
            features,
            Axis::Y,
            y_lo,
            diag.x0,
            diag.x1,
            &mut high_acc,
            budget,
        )?;
    } else {
        low_len += sample_open_port(
            mesh,
            face_geom,
            graph,
            features,
            Axis::Y,
            y_lo,
            diag.x0,
            diag.x1,
            &mut low_acc,
            budget,
        )?;
        let cost = low_acc
            .len()
            .saturating_add(high_acc.len())
            .saturating_mul(copies);
        if cost > budget.faces_left {
            return Err(budget.refuse_faces(cost));
        }
        high_len += sample_open_port(
            mesh,
            face_geom,
            graph,
            features,
            Axis::Y,
            y_hi,
            diag.x0,
            diag.x1,
            &mut high_acc,
            budget,
        )?;
    }
    let total_cost = low_acc
        .len()
        .saturating_add(high_acc.len())
        .saturating_mul(copies);
    budget.take_faces(total_cost)?;
    let low = normalize_weight_map(low_acc, low_len);
    let high = normalize_weight_map(high_acc, high_len);
    Ok((low, high))
}

type SelectedDiagonal = (Vec<(usize, i8)>, usize);

#[allow(clippy::too_many_arguments)]
fn select_diagonal_variants(
    layer: &str,
    net: &str,
    mesh: &Mesh,
    graph: &RootGraph,
    diag: &DiagonalCut,
    b_rect: &Rect,
    b_cells: &[usize],
    specials: &[SpecialNode],
    touching: &[usize],
    pruner: Option<&WitnessIndex<'_>>,
    multi_factor: Option<f64>,
    diag_len: f64,
    budget: &mut DiagonalBudget,
) -> Result<Vec<SelectedDiagonal>, Raised> {
    let var_l = build_diagonal_variant(
        layer, net, mesh, graph, diag, b_rect, b_cells, specials, touching, -1, budget,
    )?;
    let is_pruned = |faces: &[(usize, i8)]| -> bool {
        match (pruner, multi_factor) {
            (Some(idx), Some(mf)) => idx.certifies_diagonal(faces, diag_len, mf, graph, mesh),
            _ => false,
        }
    };
    let mut emit_variants: Vec<SelectedDiagonal> = Vec::with_capacity(2);
    if !var_l.had_tie {
        if !is_pruned(&var_l.faces) {
            let charge = var_l.faces.len();
            emit_variants.push((var_l.faces, charge));
        }
        return Ok(emit_variants);
    }
    let var_h = build_diagonal_variant(
        layer, net, mesh, graph, diag, b_rect, b_cells, specials, touching, 1, budget,
    )?;
    let reassigned: Vec<usize> = var_l
        .root_side
        .iter()
        .filter_map(|(&u, &sl)| {
            (sl == -1 && var_h.root_side.get(&u).copied() == Some(1)).then_some(u)
        })
        .collect();
    if reassigned.is_empty() && var_l.faces == var_h.faces {
        if !is_pruned(&var_l.faces) {
            let charge = var_l.faces.len();
            emit_variants.push((var_l.faces, charge));
        }
    } else if layer != "poly" && graph.equals_pm_coboundary(&reassigned, &var_h.faces, &var_l.faces)
    {
        if !is_pruned(&var_l.faces) && !is_pruned(&var_h.faces) {
            // Charge the orientation-invariant maximum variant face count so
            // collapsing `{D_L, D_H}` accepts/refuses identically under reflection.
            let charge = var_l.faces.len().max(var_h.faces.len());
            emit_variants.push((var_l.faces, charge));
        }
    } else {
        if !is_pruned(&var_l.faces) {
            let charge = var_l.faces.len();
            emit_variants.push((var_l.faces, charge));
        }
        if !is_pruned(&var_h.faces) {
            let charge = var_h.faces.len();
            emit_variants.push((var_h.faces, charge));
        }
    }
    Ok(emit_variants)
}

impl RawMesh {
    #[allow(clippy::too_many_arguments)]
    fn finalize_one_diagonal(
        &self,
        layer: &str,
        net: &str,
        diag: &DiagonalCut,
        graph: &RootGraph,
        specials: &[SpecialNode],
        special_tree: &SpecialTree,
        split_pruner: Option<&mut OrthoSplitPruner<'_>>,
        pruner: Option<&WitnessIndex<'_>>,
        multi_factor: Option<f64>,
        cands: &mut Vec<usize>,
        touching: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
        built: &mut Vec<BuiltDiagonal>,
    ) -> Result<(), Raised> {
        budget.take_step()?;
        if (diag.x0 as f64) >= (diag.x1 as f64)
            || (diag.rising && (diag.y0 as f64) >= (diag.y1 as f64))
            || (!diag.rising && (diag.y0 as f64) <= (diag.y1 as f64))
        {
            return Err(Raised::Overflow(
                "a mesh's diagonal endpoints round to one float, its coordinates \
                 past what a float holds to the nanometre"
                    .to_string(),
            ));
        }
        let b_rect = Rect {
            x0: diag.x0,
            y0: diag.y0.min(diag.y1),
            x1: diag.x1,
            y1: diag.y0.max(diag.y1),
        };
        let span = Span::Diagonal {
            x0: diag.x0,
            y0: diag.y0,
            x1: diag.x1,
            y1: diag.y1,
        };
        let diag_len = span.length();
        let line = LocalDiagLine::new(
            &self.mesh.space,
            diag.x0,
            diag.y0,
            diag.x1,
            diag.y1,
            diag.rising,
        );
        if let (Some(sp), Some(mf)) = (split_pruner, multi_factor)
            && sp.prunes(diag, &b_rect, &line, diag_len, mf)
        {
            return Ok(());
        }
        cands.clear();
        let visited = self
            .mesh
            .cell_bvh
            .collect_overlapping_diagonal_line(&line, cands);
        budget.take_steps(visited.max(1))?;
        let b_cells: Vec<usize> = cands
            .iter()
            .copied()
            .filter(|&c| self.mesh.local_cells[c].overlaps_world_rect(&b_rect, &self.mesh.space))
            .collect();
        touching.clear();
        special_tree.collect_overlapping_diagonal_line(&line, touching, budget)?;

        let emit_variants = select_diagonal_variants(
            layer,
            net,
            &self.mesh,
            graph,
            diag,
            &b_rect,
            &b_cells,
            specials,
            touching,
            pruner,
            multi_factor,
            diag_len,
            budget,
        )?;
        if emit_variants.is_empty() {
            return Ok(());
        }
        for (faces, face_charge) in &emit_variants {
            budget.take_diagonal()?;
            budget.take_faces(*face_charge)?;
            validate_diagonal_faces(layer, net, &self.mesh, graph, diag, faces)?;
        }
        let (low_end, high_end) = if layer == "poly" {
            compute_poly_diagonal_ends(
                &self.mesh,
                &self.face_geom,
                graph,
                &self.features,
                diag,
                emit_variants.len(),
                budget,
            )?
        } else {
            (Vec::new(), Vec::new())
        };
        for (faces, _) in emit_variants {
            built.push(BuiltDiagonal {
                run: Run { span, faces },
                low_end: low_end.clone(),
                high_end: high_end.clone(),
            });
        }
        Ok(())
    }

    /// Finalizes candidate diagonal cross-sections against the final electrical
    /// root graph: evaluates reflection-equivariant whole-section `{D_L, D_H}`
    /// variants, runs conservative `±∂_G(R)` pruning (evaluating full
    /// collapsible pairs before discarding `D_H`), validates every surviving
    /// cut's unshorted faces, and records fixed open-port `SectionEnds` on
    /// `poly` layers.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finalize_diagonals_with_graph(
        &self,
        layer: &str,
        net: &str,
        graph: &RootGraph,
        specials: &[SpecialNode],
        witnesses: &[AxisWitnessFamily],
        witness_overflow: bool,
        full_clean_x: &HashMap<(LineKey, i128, i128), CleanChordMeta>,
        full_clean_y: &HashMap<(LineKey, i128, i128), CleanChordMeta>,
        sections: LayerSections,
        budget: &mut DiagonalBudget,
    ) -> Result<Vec<BuiltDiagonal>, Raised> {
        if self.diagonals.is_empty() || !sections.has_sections() {
            return Ok(Vec::new());
        }
        budget.take_steps(specials.len())?;
        let special_tree = SpecialTree::build(specials, &self.mesh.space, budget)?;
        let mut split_pruner = match sections {
            LayerSections::CurrentDensity(_) => OrthoSplitPruner::build(
                &self.mesh,
                &self.features,
                graph,
                specials,
                full_clean_x,
                full_clean_y,
                self.diagonals.len(),
            ),
            LayerSections::None | LayerSections::KeepAllDiagonals => None,
        };
        let pruner = match sections {
            LayerSections::CurrentDensity(_) => WitnessIndex::build(
                witnesses,
                witness_overflow,
                self.diagonals.len(),
                graph,
                &self.mesh,
            ),
            LayerSections::None | LayerSections::KeepAllDiagonals => None,
        };
        let multi_factor = match sections {
            LayerSections::CurrentDensity(f) => Some(f),
            _ => None,
        };

        let mut built = Vec::new();
        let mut cands = Vec::new();
        let mut touching = Vec::new();
        for diag in &self.diagonals {
            self.finalize_one_diagonal(
                layer,
                net,
                diag,
                graph,
                specials,
                &special_tree,
                split_pruner.as_mut(),
                pruner.as_ref(),
                multi_factor,
                &mut cands,
                &mut touching,
                budget,
                &mut built,
            )?;
        }
        Ok(built)
    }
}

#[cfg(test)]
#[path = "finalize_tests.rs"]
mod tests;
