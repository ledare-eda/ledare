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
    AxisWitnessFamily, CleanChordMeta, PolyEnds, RootGraph, line_key_from_local_int,
    normalize_weight_map, sample_line_weights_at,
};
use super::ortho_split::OrthoSplitPruner;
use super::pruning::WitnessIndex;
use super::quadtree::PieceFeatures;
use super::strip_bvh::sort_step_cost;
use super::trees::SpecialTree;
use super::{
    Axis, BuiltDiagonal, DiagonalBudget, LayerSections, Mesh, RawMesh, Run, Span, SpecialNode,
};
use crate::Raised;
use crate::exact::sign_side_doubled;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OutsideSide {
    Low,
    High,
    Ambiguous,
}

pub(super) fn cell_outside_box_side(mesh: &Mesh, cell: usize, diag: &DiagonalCut) -> OutsideSide {
    let y_lo = diag.y0.min(diag.y1);
    let y_hi = diag.y0.max(diag.y1);
    let [ex0, ey0, ex1, ey1] = mesh.local_cells[cell].exact_bounds(&mesh.space);
    let bx0 = ExactCoord::from_int(i128::from(diag.x0) - i128::from(mesh.space.origin.0));
    let bx1 = ExactCoord::from_int(i128::from(diag.x1) - i128::from(mesh.space.origin.0));
    let by0 = ExactCoord::from_int(i128::from(y_lo) - i128::from(mesh.space.origin.1));
    let by1 = ExactCoord::from_int(i128::from(y_hi) - i128::from(mesh.space.origin.1));
    let (is_left, is_right, is_below, is_above) = (ex1 <= bx0, ex0 >= bx1, ey1 <= by0, ey0 >= by1);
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
    exact_midpoint_side_of_diagonal(
        spec.exact_box,
        diag.x0,
        diag.y0,
        diag.x1,
        diag.y1,
        diag.rising,
        mesh.space.origin,
    )
}

fn compact_cut_entries(
    entries: &mut Vec<(usize, i8)>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    if entries.is_empty() {
        entries.shrink_to_fit();
        return Ok(());
    }
    let n = entries.len();
    budget.take_steps(sort_step_cost(n).saturating_add(n))?;
    entries.sort_unstable_by_key(|&(f, _)| f);
    let mut write = 0usize;
    let mut i = 0usize;
    while i < n {
        let face = entries[i].0;
        let mut sum = 0i32;
        while i < n && entries[i].0 == face {
            sum += i32::from(entries[i].1);
            i += 1;
        }
        if sum != 0 {
            entries[write] = (face, sum.clamp(-128, 127) as i8);
            write += 1;
        }
    }
    entries.truncate(write);
    entries.shrink_to_fit();
    Ok(())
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
    let mut geom_err: Option<Raised> = None;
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
            geom_err.get_or_insert_with(|| {
                Raised::Electromigration(format!(
                    "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm is bridged \
                     around its concave corner by a shorted node",
                    net, layer, diag.x0, diag.y0, diag.x1, diag.y1
                ))
            });
            flips.clear();
            flips.shrink_to_fit();
            continue;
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
            geom_err.get_or_insert_with(|| {
                Raised::Electromigration(format!(
                    "{}'s {} diagonal cross-section from ({}, {}) to ({}, {}) nm has pin \
                     exits on opposite sides merged into one electrical node",
                    net, layer, diag.x0, diag.y0, diag.x1, diag.y1
                ))
            });
            flips.clear();
            flips.shrink_to_fit();
            continue;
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
        if geom_err.is_none() {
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
    }
    if let Some(err) = geom_err {
        return Err(err);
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
    let mut entries: Vec<(usize, i8)> = Vec::new();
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
                let change = (sb - sa) / 2;
                if change != 0 {
                    entries.push((f, change));
                }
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
        if delta == 0 {
            continue;
        }
        for &f in incident {
            let change = if mesh.a[f] == c { -delta } else { delta };
            entries.push((f, change));
        }
    }
    compact_cut_entries(&mut entries, budget)?;
    Ok(DiagVariant {
        faces: entries,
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
    let at_key = ExactCoord::from_int(at_int);
    let mut total = 0.0;
    for (c0, c1) in chords {
        let s0 = c0.max(lo_int);
        let s1 = c1.min(hi_int);
        if s1 <= s0 {
            continue;
        }
        let lo_key = line_key_from_local_int(s0);
        let hi_key = line_key_from_local_int(s1);
        total += sample_line_weights_at(
            mesh,
            face_geom,
            graph,
            axis,
            at_key,
            0.0,
            lo_key,
            hi_key,
            acc,
            &mut |n| budget.take_steps(n),
        )?;
    }
    Ok(total)
}

type SampledPolyEnds = (BTreeMap<i64, f64>, BTreeMap<i64, f64>, f64, f64);

fn sample_poly_diagonal_ends(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    features: &PieceFeatures,
    diag: &DiagonalCut,
    budget: &mut DiagonalBudget,
) -> Result<SampledPolyEnds, Raised> {
    let y_lo = diag.y0.min(diag.y1);
    let y_hi = diag.y0.max(diag.y1);
    let mut low_acc = BTreeMap::new();
    let mut high_acc = BTreeMap::new();
    let normalize_steps = |err: Raised, budget: &mut DiagonalBudget| match err {
        Raised::Memory(_) => budget.exhaust_steps(),
        other => other,
    };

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
    )
    .map_err(|err| normalize_steps(err, budget))?;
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
    )
    .map_err(|err| normalize_steps(err, budget))?;
    let (low_y, high_y) = if diag.rising {
        (y_hi, y_lo)
    } else {
        (y_lo, y_hi)
    };
    low_len += sample_open_port(
        mesh,
        face_geom,
        graph,
        features,
        Axis::Y,
        low_y,
        diag.x0,
        diag.x1,
        &mut low_acc,
        budget,
    )
    .map_err(|err| normalize_steps(err, budget))?;
    high_len += sample_open_port(
        mesh,
        face_geom,
        graph,
        features,
        Axis::Y,
        high_y,
        diag.x0,
        diag.x1,
        &mut high_acc,
        budget,
    )
    .map_err(|err| normalize_steps(err, budget))?;
    Ok((low_acc, high_acc, low_len, high_len))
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

struct PendingDiagonal<'a> {
    diag: &'a DiagonalCut,
    span: Span,
    variants: Vec<SelectedDiagonal>,
}

impl RawMesh {
    #[allow(clippy::too_many_arguments)]
    fn evaluate_one_diagonal<'a>(
        &self,
        layer: &str,
        net: &str,
        diag: &'a DiagonalCut,
        graph: &RootGraph,
        specials: &[SpecialNode],
        special_tree: &SpecialTree,
        split_pruner: Option<&mut OrthoSplitPruner<'_>>,
        pruner: Option<&WitnessIndex<'_>>,
        multi_factor: Option<f64>,
        cands: &mut Vec<usize>,
        touching: &mut Vec<usize>,
        budget: &mut DiagonalBudget,
    ) -> Result<Option<PendingDiagonal<'a>>, Raised> {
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
            return Ok(None);
        }
        let normalize_steps = |err: Raised, budget: &mut DiagonalBudget| match err {
            Raised::Memory(_) => budget.exhaust_steps(),
            other => other,
        };
        cands.clear();
        self.mesh
            .cell_bvh
            .collect_overlapping_diagonal_line_with_charge(&line, cands, &mut |steps| {
                budget.take_steps(steps)
            })
            .map_err(|err| normalize_steps(err, budget))?;
        let b_cells: Vec<usize> = cands
            .iter()
            .copied()
            .filter(|&c| self.mesh.local_cells[c].overlaps_world_rect(&b_rect, &self.mesh.space))
            .collect();
        touching.clear();
        special_tree
            .collect_overlapping_diagonal_line(&line, touching, budget)
            .map_err(|err| normalize_steps(err, budget))?;

        let variants = select_diagonal_variants(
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
        )
        .map_err(|err| normalize_steps(err, budget))?;
        if variants.is_empty() {
            return Ok(None);
        }
        Ok(Some(PendingDiagonal {
            diag,
            span,
            variants,
        }))
    }

    fn assemble_built_diagonals(
        &self,
        layer: &str,
        net: &str,
        graph: &RootGraph,
        pending: Vec<PendingDiagonal<'_>>,
        budget: &mut DiagonalBudget,
    ) -> Result<Vec<BuiltDiagonal>, Raised> {
        for item in &pending {
            for (faces, _) in &item.variants {
                validate_diagonal_faces(layer, net, &self.mesh, graph, item.diag, faces)?;
            }
        }
        let mut poly_ends: Vec<PolyEnds> = Vec::new();
        if layer == "poly" && !pending.is_empty() {
            if budget.faces_left == 0 {
                return Err(budget.refuse_faces(1));
            }
            let mut total_poly_faces = 0usize;
            for item in &pending {
                let (low_acc, high_acc, low_len, high_len) = sample_poly_diagonal_ends(
                    &self.mesh,
                    &self.face_geom,
                    graph,
                    &self.features,
                    item.diag,
                    budget,
                )?;
                let cand_cost = low_acc
                    .len()
                    .saturating_add(high_acc.len())
                    .saturating_mul(item.variants.len());
                total_poly_faces = total_poly_faces.saturating_add(cand_cost);
                if total_poly_faces > budget.faces_left {
                    poly_ends.clear();
                    poly_ends.shrink_to_fit();
                } else {
                    poly_ends.push((
                        normalize_weight_map(low_acc, low_len),
                        normalize_weight_map(high_acc, high_len),
                    ));
                }
            }
            budget.take_faces(total_poly_faces)?;
        }
        let total_built = pending.iter().map(|p| p.variants.len()).sum();
        let mut built = Vec::with_capacity(total_built);
        let mut ends_iter = poly_ends.into_iter();
        for item in pending {
            let mut ends = if layer == "poly" {
                ends_iter.next().expect("poly_ends matches pending")
            } else {
                (Vec::new(), Vec::new())
            };
            let mut rem = item.variants.len();
            for (faces, _) in item.variants {
                rem -= 1;
                let (low_end, high_end) = if rem == 0 {
                    std::mem::take(&mut ends)
                } else {
                    ends.clone()
                };
                built.push(BuiltDiagonal {
                    run: Run {
                        span: item.span,
                        faces,
                        exact_at: None,
                    },
                    low_end,
                    high_end,
                });
            }
        }
        Ok(built)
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
        budget.take_steps(self.diagonals.len())?;
        for diag in &self.diagonals {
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
        }

        let mut pending: Vec<PendingDiagonal<'_>> = Vec::new();
        let mut geom_err: Option<Raised> = None;
        let mut total_diags = 0usize;
        let mut total_faces = 0usize;
        let mut cands = Vec::new();
        let mut touching = Vec::new();
        for diag in &self.diagonals {
            let item = match self.evaluate_one_diagonal(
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
            ) {
                Ok(Some(item)) => item,
                Ok(None) => continue,
                Err(err @ Raised::Electromigration(_)) => {
                    geom_err.get_or_insert(err);
                    pending.clear();
                    pending.shrink_to_fit();
                    continue;
                }
                Err(err) => return Err(err),
            };
            let cand_diags = item.variants.len();
            let cand_faces: usize = item
                .variants
                .iter()
                .fold(0usize, |acc, (_, c)| acc.saturating_add(*c));
            total_diags = total_diags.saturating_add(cand_diags);
            total_faces = total_faces.saturating_add(cand_faces);
            if geom_err.is_some()
                || total_diags > budget.diagonals_left
                || total_faces > budget.faces_left
            {
                pending.clear();
                pending.shrink_to_fit();
            } else {
                pending.push(item);
            }
        }
        if let Some(err) = geom_err {
            return Err(err);
        }
        if total_diags > budget.diagonals_left {
            return Err(budget.take_diagonals(total_diags).unwrap_err());
        }
        if total_faces > budget.faces_left {
            return Err(budget.refuse_faces(total_faces));
        }
        budget.take_diagonals(total_diags)?;
        budget.take_faces(total_faces)?;
        self.assemble_built_diagonals(layer, net, graph, pending, budget)
    }
}

#[cfg(test)]
#[path = "finalize_tests.rs"]
mod tests;
