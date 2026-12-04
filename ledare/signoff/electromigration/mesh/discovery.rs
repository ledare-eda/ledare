// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Candidate diagonal cross-section discovery on both lossless `f64` grids and
//! exact `i64` coordinate-compressed unions (past `2^53` nm), orchestrating
//! concave-corner visibility and sound KCL pruning.

use geometry::Rect;

use super::pruning::{
    CrossingSums, DiagonalCut, EmptyGrid, SplitGrid, edge_grid, pair_certificates,
    pair_visible_pruned, walk_down, walk_left, walk_right, walk_up,
};
use super::trees::{LazyRectTree, RectTree};
use super::union_sweep::{build_exact_union, canonical_union_strips};
use super::visibility::{
    Concave, ConcaveCorners, TrapezoidMap, collect_concave_corners, has_staggered_pair,
};
use super::{DiagonalBudget, LayerSections, searchsorted};
use crate::Raised;
use crate::exact::{binary_search_steps, bvh_build_steps, sort_budgeted_by};

#[allow(clippy::too_many_arguments)]
fn emit_all_visible_in_direction(
    traps: &TrapezoidMap,
    left: &[Concave],
    right: &[Concave],
    rising: bool,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    budget: &mut DiagonalBudget,
    found: &mut Vec<DiagonalCut>,
) -> Result<(), Raised> {
    let index = traps.index_direction(left, right, rising, gx, gy, budget)?;
    traps.visit_visible(&index, gx, gy, rising, budget, |li, ri, budget| {
        let (p, q) = (left[li], right[ri]);
        budget.take_raw_diagonal()?;
        found.push(DiagonalCut {
            ap: p.a,
            bp: p.b,
            aq: q.a,
            bq: q.b,
            ip: p.ix,
            jp: p.iy,
            iq: q.ix,
            jq: q.iy,
            x0: p.x,
            y0: p.y,
            x1: q.x,
            y1: q.y,
            rising,
            low_cert: None,
            high_cert: None,
            pad_cert: None,
        });
        Ok(())
    })
}

#[allow(clippy::too_many_arguments)]
fn collect_pruned_diagonals(
    traps: &TrapezoidMap,
    corners: &mut ConcaveCorners,
    has_falling: bool,
    has_rising: bool,
    gx: Vec<(usize, i128)>,
    gy: Vec<(usize, i128)>,
    xs: &[f64],
    ys: &[f64],
    inside: &[bool],
    rows: usize,
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    multi_factor: f64,
    budget: &mut DiagonalBudget,
    found: &mut Vec<DiagonalCut>,
) -> Result<Option<SplitGrid>, Raised> {
    let cell = |a: usize, b: usize| -> bool { inside[gx[a].0 * rows + gy[b].0] };
    let mut empty_grid: Option<EmptyGrid> = None;
    let mut cut_tree: Option<RectTree> = None;
    let mut sums = CrossingSums::new(&gx, &gy, &cell);
    if has_falling {
        pair_visible_pruned(
            traps,
            &mut corners.nw_out,
            &mut corners.se_out,
            false,
            &gx,
            &gy,
            xs,
            ys,
            &cell,
            cuts,
            &mut empty_grid,
            &mut cut_tree,
            &mut sums,
            extra_obstacles,
            multi_factor,
            budget,
            found,
        )?;
    }
    if has_rising {
        pair_visible_pruned(
            traps,
            &mut corners.sw_out,
            &mut corners.ne_out,
            true,
            &gx,
            &gy,
            xs,
            ys,
            &cell,
            cuts,
            &mut empty_grid,
            &mut cut_tree,
            &mut sums,
            extra_obstacles,
            multi_factor,
            budget,
            found,
        )?;
    }
    if found.is_empty() {
        Ok(None)
    } else {
        let CrossingSums { v_pre, h_pre, .. } = sums;
        Ok(Some(SplitGrid {
            gx,
            gy,
            v_pre,
            h_pre,
        }))
    }
}

/// Opposing concave corners of the merged union whose open segment stays inside
/// the union and is not guaranteed to be bounded in current density by a
/// source-free orthogonal cutset satisfying its figure-safe reported-width bound.
#[allow(clippy::too_many_arguments)]
pub(super) fn find_diagonals(
    rects: &[Rect],
    already_canonical: bool,
    x_edges: &[i64],
    y_edges: &[i64],
    xs: &[f64],
    ys: &[f64],
    inside: &[bool],
    divided_blocks: &[(usize, usize, usize, usize)],
    columns: usize,
    rows: usize,
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<(Vec<DiagonalCut>, Option<SplitGrid>), Raised> {
    if x_edges.len() < 3 || y_edges.len() < 3 {
        return Ok((Vec::new(), None));
    }
    let (gx, all_exact_x) = edge_grid(x_edges, xs, columns, budget)?;
    let (gy, all_exact_y) = edge_grid(y_edges, ys, rows, budget)?;
    if !all_exact_x || !all_exact_y {
        return find_diagonals_exact_i64(
            rects,
            already_canonical,
            xs,
            ys,
            inside,
            columns,
            rows,
            gx,
            gy,
            cuts,
            extra_obstacles,
            sections,
            budget,
        );
    }
    if gx.len() < 3 || gy.len() < 3 {
        return Ok((Vec::new(), None));
    }
    let cell = |a: usize, b: usize| -> bool { inside[gx[a].0 * rows + gy[b].0] };
    let mut corners = collect_concave_corners(&gx, &gy, divided_blocks, &cell, budget)?;

    let has_falling = has_staggered_pair(&corners.nw_out, &corners.se_out, false, budget)?;
    let has_rising = has_staggered_pair(&corners.sw_out, &corners.ne_out, true, budget)?;
    if !has_falling && !has_rising {
        return Ok((Vec::new(), None));
    }

    let traps = TrapezoidMap::build(&gx, &gy, divided_blocks, &cell, budget)?;
    let mut found = Vec::new();
    let split_grid = match sections {
        LayerSections::None => None,
        LayerSections::KeepAllDiagonals => {
            if has_falling {
                emit_all_visible_in_direction(
                    &traps,
                    &corners.nw_out,
                    &corners.se_out,
                    false,
                    &gx,
                    &gy,
                    budget,
                    &mut found,
                )?;
            }
            if has_rising {
                emit_all_visible_in_direction(
                    &traps,
                    &corners.sw_out,
                    &corners.ne_out,
                    true,
                    &gx,
                    &gy,
                    budget,
                    &mut found,
                )?;
            }
            None
        }
        LayerSections::CurrentDensity(multi_factor) => collect_pruned_diagonals(
            &traps,
            &mut corners,
            has_falling,
            has_rising,
            gx,
            gy,
            xs,
            ys,
            inside,
            rows,
            cuts,
            extra_obstacles,
            multi_factor,
            budget,
            &mut found,
        )?,
    };
    sort_budgeted_by(
        &mut found,
        |a, b| (a.x0, a.y0, a.x1, a.y1).cmp(&(b.x0, b.y0, b.x1, b.y1)),
        || budget.take_step(),
    )?;
    Ok((found, split_grid))
}

/// Rejects any visible exact diagonal whose endpoints collapse onto each other,
/// onto an outer piece boundary, or lose the occupied mesh blocks adjacent to
/// either concave corner due to `f64` rounding.
#[allow(clippy::too_many_arguments)]
fn endpoints_collapsed(
    xs: &[f64],
    ys: &[f64],
    inside: &[bool],
    columns: usize,
    rows: usize,
    ip: usize,
    jp: usize,
    iq: usize,
    jq: usize,
    rising: bool,
) -> bool {
    let (j_lo, j_hi) = if rising { (jp, jq) } else { (jq, jp) };
    if ip == 0
        || iq >= columns
        || j_lo == 0
        || j_hi >= rows
        || ip >= iq
        || xs[ip] >= xs[iq]
        || xs[ip] <= xs[0]
        || xs[iq] >= xs[columns]
        || (rising && (jp >= jq || ys[jp] >= ys[jq]))
        || (!rising && (jp <= jq || ys[jp] <= ys[jq]))
        || ys[j_lo] <= ys[0]
        || ys[j_hi] >= ys[rows]
    {
        return true;
    }
    let has_neighbors = if rising {
        inside[(ip - 1) * rows + jp]
            && inside[ip * rows + (jp - 1)]
            && inside[ip * rows + jp]
            && inside[(iq - 1) * rows + (jq - 1)]
            && inside[(iq - 1) * rows + jq]
            && inside[iq * rows + (jq - 1)]
    } else {
        inside[(ip - 1) * rows + (jp - 1)]
            && inside[ip * rows + (jp - 1)]
            && inside[ip * rows + jp]
            && inside[(iq - 1) * rows + (jq - 1)]
            && inside[(iq - 1) * rows + jq]
            && inside[iq * rows + jq]
    };
    !has_neighbors
}

#[allow(clippy::too_many_arguments)]
fn map_exact_endpoints(
    xs: &[f64],
    ys: &[f64],
    inside: &[bool],
    columns: usize,
    rows: usize,
    p: Concave,
    q: Concave,
    rising: bool,
    mesh_lookup_cost: usize,
    budget: &mut DiagonalBudget,
) -> Result<(usize, usize, usize, usize), Raised> {
    budget.take_steps(mesh_lookup_cost)?;
    let ip = searchsorted(xs, p.x as f64, false).min(columns);
    let jp = searchsorted(ys, p.y as f64, false).min(rows);
    let iq = searchsorted(xs, q.x as f64, false).min(columns);
    let jq = searchsorted(ys, q.y as f64, false).min(rows);
    if endpoints_collapsed(xs, ys, inside, columns, rows, ip, jp, iq, jq, rising) {
        return Err(Raised::Overflow(
            "a mesh's diagonal endpoints round to one float, its coordinates \
             past what a float holds to the nanometre"
                .to_string(),
        ));
    }
    Ok((ip, jp, iq, jq))
}

#[allow(clippy::too_many_arguments)]
fn match_mesh_concave_pair(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    mesh_cell: &impl Fn(usize, usize) -> bool,
    ip: usize,
    jp: usize,
    iq: usize,
    jq: usize,
    rising: bool,
) -> Option<(usize, usize, usize, usize)> {
    if gx.len() < 3 || gy.len() < 3 {
        return None;
    }
    let (mnx, mny) = (gx.len() - 1, gy.len() - 1);
    match (
        gx.binary_search_by_key(&ip, |g| g.0),
        gy.binary_search_by_key(&jp, |g| g.0),
        gx.binary_search_by_key(&iq, |g| g.0),
        gy.binary_search_by_key(&jq, |g| g.0),
    ) {
        (Ok(ap), Ok(bp), Ok(aq), Ok(bq))
            if ap > 0
                && ap < mnx
                && aq > 0
                && aq < mnx
                && bp > 0
                && bp < mny
                && bq > 0
                && bq < mny
                && ap < aq
                && ((rising && bp < bq) || (!rising && bp > bq)) =>
        {
            let p_ok = if rising {
                !mesh_cell(ap - 1, bp - 1)
                    && mesh_cell(ap, bp - 1)
                    && mesh_cell(ap - 1, bp)
                    && mesh_cell(ap, bp)
            } else {
                !mesh_cell(ap - 1, bp)
                    && mesh_cell(ap - 1, bp - 1)
                    && mesh_cell(ap, bp - 1)
                    && mesh_cell(ap, bp)
            };
            let q_ok = if rising {
                !mesh_cell(aq, bq)
                    && mesh_cell(aq - 1, bq - 1)
                    && mesh_cell(aq, bq - 1)
                    && mesh_cell(aq - 1, bq)
            } else {
                !mesh_cell(aq, bq - 1)
                    && mesh_cell(aq - 1, bq - 1)
                    && mesh_cell(aq - 1, bq)
                    && mesh_cell(aq, bq)
            };
            (p_ok && q_ok).then_some((ap, bp, aq, bq))
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_unpruned_exact_diagonal(
    p: Concave,
    q: Concave,
    ip: usize,
    jp: usize,
    iq: usize,
    jq: usize,
    rising: bool,
    budget: &mut DiagonalBudget,
    found: &mut Vec<DiagonalCut>,
) -> Result<(), Raised> {
    budget.take_raw_diagonal()?;
    found.push(DiagonalCut {
        ap: 0,
        bp: 0,
        aq: 0,
        bq: 0,
        ip,
        jp,
        iq,
        jq,
        x0: p.x,
        y0: p.y,
        x1: q.x,
        y1: q.y,
        rising,
        low_cert: None,
        high_cert: None,
        pad_cert: None,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn evaluate_exact_current_density_pair<F: Fn(usize, usize) -> bool>(
    p: Concave,
    q: Concave,
    ip: usize,
    jp: usize,
    iq: usize,
    jq: usize,
    rising: bool,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    xs: &[f64],
    ys: &[f64],
    mesh_cell: &F,
    cuts: &[Rect],
    empty_grid: &mut Option<EmptyGrid>,
    cut_tree: &mut Option<RectTree>,
    sums: &mut CrossingSums<'_, F>,
    extra_obstacles: &mut LazyRectTree<'_>,
    multi_factor: f64,
    any_mesh_valid: &mut bool,
    budget: &mut DiagonalBudget,
    found: &mut Vec<DiagonalCut>,
) -> Result<(), Raised> {
    let Some((ap, bp, aq, bq)) = match_mesh_concave_pair(gx, gy, mesh_cell, ip, jp, iq, jq, rising)
    else {
        return push_unpruned_exact_diagonal(p, q, ip, jp, iq, jq, rising, budget, found);
    };
    let (mnx, mny) = (gx.len() - 1, gy.len() - 1);
    if empty_grid.is_none() {
        *empty_grid = Some(EmptyGrid::build(mnx, mny, mesh_cell, budget)?);
    }
    if cut_tree.is_none() {
        budget.take_steps(cuts.len().saturating_add(bvh_build_steps(cuts.len())))?;
        *cut_tree = Some(RectTree::build_precharged(
            cuts.iter()
                .enumerate()
                .map(|(i, r)| ([r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64], i))
                .collect(),
        ));
    }
    let eg = empty_grid.as_ref().expect("initialized");
    let (p_vend, p_hend, q_vend, q_hend) = if rising {
        (
            walk_up(ap, bp, mny, mesh_cell, eg, budget)?,
            walk_right(ap, bp, mnx, mesh_cell, eg, budget)?,
            walk_down(aq, bq, mesh_cell, eg, budget)?,
            walk_left(aq, bq, mesh_cell, eg, budget)?,
        )
    } else {
        (
            walk_down(ap, bp, mesh_cell, eg, budget)?,
            walk_right(ap, bp, mnx, mesh_cell, eg, budget)?,
            walk_up(aq, bq, mny, mesh_cell, eg, budget)?,
            walk_left(aq, bq, mesh_cell, eg, budget)?,
        )
    };
    let mp = Concave {
        a: ap,
        b: bp,
        ix: ip,
        iy: jp,
        x: p.x,
        y: p.y,
        h_end: p_hend,
        v_end: p_vend,
    };
    let mq = Concave {
        a: aq,
        b: bq,
        ix: iq,
        iy: jq,
        x: q.x,
        y: q.y,
        h_end: q_hend,
        v_end: q_vend,
    };
    let certs = pair_certificates(
        mp,
        mq,
        rising,
        gx,
        gy,
        xs,
        ys,
        sums,
        cut_tree.as_ref().expect("initialized"),
        extra_obstacles,
        multi_factor,
        budget,
    )?;
    if certs.pruned {
        return Ok(());
    }
    *any_mesh_valid = true;
    budget.take_raw_diagonal()?;
    found.push(DiagonalCut {
        ap,
        bp,
        aq,
        bq,
        ip,
        jp,
        iq,
        jq,
        x0: p.x,
        y0: p.y,
        x1: q.x,
        y1: q.y,
        rising,
        low_cert: certs.low_cert,
        high_cert: certs.high_cert,
        pad_cert: certs.pad_cert,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn collect_exact_current_density(
    traps: &TrapezoidMap,
    corners: &ConcaveCorners,
    has_falling: bool,
    has_rising: bool,
    egx: &[(usize, i128)],
    egy: &[(usize, i128)],
    xs: &[f64],
    ys: &[f64],
    inside: &[bool],
    columns: usize,
    rows: usize,
    gx: Vec<(usize, i128)>,
    gy: Vec<(usize, i128)>,
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    multi_factor: f64,
    mesh_lookup_cost: usize,
    budget: &mut DiagonalBudget,
    found: &mut Vec<DiagonalCut>,
) -> Result<Option<SplitGrid>, Raised> {
    let mesh_cell = |a: usize, b: usize| -> bool { inside[gx[a].0 * rows + gy[b].0] };
    let mut empty_grid: Option<EmptyGrid> = None;
    let mut cut_tree: Option<RectTree> = None;
    let mut sums = CrossingSums::new(&gx, &gy, &mesh_cell);
    let mut any_mesh_valid = false;
    for (left, right, rising) in [
        (&corners.nw_out, &corners.se_out, false),
        (&corners.sw_out, &corners.ne_out, true),
    ] {
        if (rising && !has_rising) || (!rising && !has_falling) {
            continue;
        }
        let index = traps.index_direction(left, right, rising, egx, egy, budget)?;
        traps.visit_visible(&index, egx, egy, rising, budget, |li, ri, budget| {
            let (p, q) = (left[li], right[ri]);
            let (ip, jp, iq, jq) = map_exact_endpoints(
                xs,
                ys,
                inside,
                columns,
                rows,
                p,
                q,
                rising,
                mesh_lookup_cost,
                budget,
            )?;
            evaluate_exact_current_density_pair(
                p,
                q,
                ip,
                jp,
                iq,
                jq,
                rising,
                &gx,
                &gy,
                xs,
                ys,
                &mesh_cell,
                cuts,
                &mut empty_grid,
                &mut cut_tree,
                &mut sums,
                extra_obstacles,
                multi_factor,
                &mut any_mesh_valid,
                budget,
                found,
            )
        })?;
    }
    if found.is_empty() || !any_mesh_valid {
        Ok(None)
    } else {
        let CrossingSums { v_pre, h_pre, .. } = sums;
        Ok(Some(SplitGrid {
            gx,
            gy,
            v_pre,
            h_pre,
        }))
    }
}

/// Exact `i64` union discovery used when any input coordinate exceeds `2^53` nm
/// and rounds in `f64`. Discovers concave corners and strict-interior visibility
/// on the exact integer union of `rects` (so buried shapes, split rectangles,
/// colliding cuts, and `f64` rounding never alter endpoints or visibility), then
/// maps each visible diagonal onto the solved mesh grid for sound KCL pruning.
#[allow(clippy::too_many_arguments)]
fn find_diagonals_exact_i64(
    rects: &[Rect],
    already_canonical: bool,
    xs: &[f64],
    ys: &[f64],
    inside: &[bool],
    columns: usize,
    rows: usize,
    gx: Vec<(usize, i128)>,
    gy: Vec<(usize, i128)>,
    cuts: &[Rect],
    extra_obstacles: &mut LazyRectTree<'_>,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<(Vec<DiagonalCut>, Option<SplitGrid>), Raised> {
    let owned_strips;
    let disjoint_rects = if already_canonical || rects.len() < 2 {
        rects
    } else {
        owned_strips = canonical_union_strips(rects, budget)?;
        &owned_strips
    };
    let exact = build_exact_union(disjoint_rects, budget)?;
    if exact.ex.len() < 3 || exact.ey.len() < 3 {
        return Ok((Vec::new(), None));
    }
    let Some(traps) = &exact.traps else {
        return Ok((Vec::new(), None));
    };
    let egx = &exact.egx;
    let egy = &exact.egy;
    let exact_cell = |a: usize, b: usize| -> bool { exact.cell(a, b) };
    let corners = collect_concave_corners(egx, egy, &exact.exact_blocks, &exact_cell, budget)?;

    let has_falling = has_staggered_pair(&corners.nw_out, &corners.se_out, false, budget)?;
    let has_rising = has_staggered_pair(&corners.sw_out, &corners.ne_out, true, budget)?;
    if !has_falling && !has_rising {
        return Ok((Vec::new(), None));
    }

    let mut found = Vec::new();
    let mesh_lookup_cost = 2 * binary_search_steps(xs.len())
        + 2 * binary_search_steps(ys.len())
        + 2 * binary_search_steps(gx.len())
        + 2 * binary_search_steps(gy.len());

    let split_grid = match sections {
        LayerSections::None => None,
        LayerSections::KeepAllDiagonals => {
            for (left, right, rising) in [
                (&corners.nw_out, &corners.se_out, false),
                (&corners.sw_out, &corners.ne_out, true),
            ] {
                if (rising && !has_rising) || (!rising && !has_falling) {
                    continue;
                }
                let index = traps.index_direction(left, right, rising, egx, egy, budget)?;
                traps.visit_visible(&index, egx, egy, rising, budget, |li, ri, budget| {
                    let (p, q) = (left[li], right[ri]);
                    let (ip, jp, iq, jq) = map_exact_endpoints(
                        xs,
                        ys,
                        inside,
                        columns,
                        rows,
                        p,
                        q,
                        rising,
                        mesh_lookup_cost,
                        budget,
                    )?;
                    push_unpruned_exact_diagonal(p, q, ip, jp, iq, jq, rising, budget, &mut found)
                })?;
            }
            None
        }
        LayerSections::CurrentDensity(multi_factor) => collect_exact_current_density(
            traps,
            &corners,
            has_falling,
            has_rising,
            egx,
            egy,
            xs,
            ys,
            inside,
            columns,
            rows,
            gx,
            gy,
            cuts,
            extra_obstacles,
            multi_factor,
            mesh_lookup_cost,
            budget,
            &mut found,
        )?,
    };
    sort_budgeted_by(
        &mut found,
        |a, b| (a.x0, a.y0, a.x1, a.y1).cmp(&(b.x0, b.y0, b.x1, b.y1)),
        || budget.take_step(),
    )?;
    Ok((found, split_grid))
}
