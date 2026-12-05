// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Candidate diagonal cross-section discovery directly from the exact
//! canonical horizontal strip decomposition `H_strips`, using heavy-light
//! corridor compression and exact `ShadowEnvelope` strict-interior visibility.

use geometry::Rect;

use super::strip_bvh::sort_step_cost;
use super::union_sweep::PieceUnion;
use super::visibility::{Concave, TrapezoidMap, has_staggered_pair};
use super::{DiagonalBudget, LayerSections};
use crate::Raised;

/// One strictly visible opposing concave-corner diagonal candidate `(x0, y0) -> (x1, y1)`
/// (`x0 < x1`, `y0 != y1`) discovered directly from `H_strips`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiagonalCut {
    pub(crate) x0: i64,
    pub(crate) y0: i64,
    pub(crate) x1: i64,
    pub(crate) y1: i64,
    pub(crate) rising: bool,
}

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
            x0: p.x,
            y0: p.y,
            x1: q.x,
            y1: q.y,
            rising,
        });
        Ok(())
    })
}

fn emit_from_data(
    data: &super::visibility::StripVisibilityData,
    has_falling: bool,
    has_rising: bool,
    budget: &mut DiagonalBudget,
) -> Result<Vec<DiagonalCut>, Raised> {
    let mut found = Vec::new();
    if has_falling {
        emit_all_visible_in_direction(
            &data.traps,
            &data.corners.nw_out,
            &data.corners.se_out,
            false,
            &data.gx,
            &data.gy,
            budget,
            &mut found,
        )?;
    }
    if has_rising {
        emit_all_visible_in_direction(
            &data.traps,
            &data.corners.sw_out,
            &data.corners.ne_out,
            true,
            &data.gx,
            &data.gy,
            budget,
            &mut found,
        )?;
    }
    budget.take_steps(sort_step_cost(found.len()))?;
    found.sort_unstable_by_key(|a| (a.x0, a.y0, a.x1, a.y1));
    Ok(found)
}

fn reflect_x_strips(strips: &[Rect]) -> (Vec<Rect>, i128) {
    let min_x = strips.iter().map(|r| r.x0).min().unwrap_or(0);
    let max_x = strips.iter().map(|r| r.x1).max().unwrap_or(0);
    let sum = i128::from(min_x) + i128::from(max_x);
    let mut out: Vec<Rect> = strips
        .iter()
        .map(|r| Rect {
            x0: (sum - i128::from(r.x1)) as i64,
            y0: r.y0,
            x1: (sum - i128::from(r.x0)) as i64,
            y1: r.y1,
        })
        .collect();
    out.sort_unstable_by_key(|r| (r.y0, r.x0));
    (out, sum)
}

fn reflect_x_diagonals(diags: &mut [DiagonalCut], sum: i128) {
    for d in diags.iter_mut() {
        *d = DiagonalCut {
            x0: (sum - i128::from(d.x1)) as i64,
            y0: d.y1,
            x1: (sum - i128::from(d.x0)) as i64,
            y1: d.y0,
            rising: !d.rising,
        };
    }
    diags.sort_unstable_by_key(|a| (a.x0, a.y0, a.x1, a.y1));
}

fn err_tie_key(err: &Raised) -> (u8, &str) {
    match err {
        Raised::Memory(msg) => (0, msg.as_str()),
        Raised::Overflow(msg) => (1, msg.as_str()),
        Raised::Value(msg) => (2, msg.as_str()),
        Raised::Electromigration(msg) => (3, msg.as_str()),
        Raised::Assertion(msg) => (4, msg.as_str()),
        Raised::Index(msg) => (5, msg.as_str()),
        Raised::ZeroDivision(msg) => (6, msg.as_str()),
        Raised::Key(_) => (7, ""),
    }
}

fn select_tighter_refusal(
    b_a: DiagonalBudget,
    ea: Raised,
    b_b: DiagonalBudget,
    eb: Raised,
    budget: &mut DiagonalBudget,
) -> Raised {
    let key_a = (b_a.raw_diagonals_left, b_a.steps_left, err_tie_key(&ea));
    let key_b = (b_b.raw_diagonals_left, b_b.steps_left, err_tie_key(&eb));
    if key_a <= key_b {
        *budget = b_a;
        ea
    } else {
        *budget = b_b;
        eb
    }
}

/// Minimum initial step charge of `emit_from_data` on the X-reflected
/// `TrapezoidMap` (matching `build_reachability_dag`'s first charge), checked
/// before allocating or sorting reflected strips.
fn min_reflected_emit_steps(
    data: &super::visibility::StripVisibilityData,
    has_rising: bool,
) -> usize {
    let (first_left, first_right) = if has_rising {
        (data.corners.ne_out.len(), data.corners.sw_out.len())
    } else {
        (data.corners.se_out.len(), data.corners.nw_out.len())
    };
    data.traps
        .trap_count()
        .saturating_mul(4)
        .saturating_add(data.traps.portal_count().saturating_mul(2))
        .saturating_add(first_left)
        .saturating_add(first_right)
}

fn emit_reflected(
    h_strips: &[Rect],
    data: &super::visibility::StripVisibilityData,
    has_falling: bool,
    has_rising: bool,
    budget: &mut DiagonalBudget,
) -> Result<(Vec<DiagonalCut>, i128), Raised> {
    let min_steps = min_reflected_emit_steps(data, has_rising);
    if budget.steps_left < min_steps {
        budget.take_steps(min_steps)?;
    }
    let (reflected, sum) = reflect_x_strips(h_strips);
    let mut scratch = DiagonalBudget {
        steps_left: usize::MAX,
        ..DiagonalBudget::default()
    };
    let ref_data = TrapezoidMap::from_h_strips(&reflected, &mut scratch)?;
    let diags = emit_from_data(&ref_data, has_rising, has_falling, budget)?;
    Ok((diags, sum))
}

/// Discovers all strictly visible opposing concave-corner diagonal candidates
/// directly from canonical `H_strips` (without allocating any Cartesian grid),
/// canonicalizing X-reflection direction so step budgets stay invariant under
/// both X- and Y-reflections.
pub(super) fn find_diagonals_from_h_strips(
    h_strips: &[Rect],
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<Vec<DiagonalCut>, Raised> {
    if !sections.has_sections() || h_strips.len() < 2 {
        return Ok(Vec::new());
    }
    let data = TrapezoidMap::from_h_strips(h_strips, budget)?;
    if data.gx.len() < 3 || data.gy.len() < 3 {
        return Ok(Vec::new());
    }
    let has_falling =
        has_staggered_pair(&data.corners.nw_out, &data.corners.se_out, false, budget)?;
    let has_rising = has_staggered_pair(&data.corners.sw_out, &data.corners.ne_out, true, budget)?;
    if !has_falling && !has_rising {
        return Ok(Vec::new());
    }

    let l_key = (
        data.corners.nw_out.len() + data.corners.sw_out.len(),
        data.corners.nw_out.len().max(data.corners.sw_out.len()),
    );
    let r_key = (
        data.corners.ne_out.len() + data.corners.se_out.len(),
        data.corners.ne_out.len().max(data.corners.se_out.len()),
    );
    match l_key.cmp(&r_key) {
        std::cmp::Ordering::Less => emit_from_data(&data, has_falling, has_rising, budget),
        std::cmp::Ordering::Greater => {
            let (mut diags, sum) =
                emit_reflected(h_strips, &data, has_falling, has_rising, budget)?;
            reflect_x_diagonals(&mut diags, sum);
            Ok(diags)
        }
        std::cmp::Ordering::Equal => {
            let mut b_a = *budget;
            let mut b_b = *budget;
            let res_a = emit_from_data(&data, has_falling, has_rising, &mut b_a);
            let res_b =
                emit_reflected(h_strips, &data, has_falling, has_rising, &mut b_b).map(|(d, _)| d);
            match (res_a, res_b) {
                (Ok(diags), Ok(_)) => {
                    budget.steps_left = b_a.steps_left.min(b_b.steps_left);
                    budget.raw_diagonals_left = b_a.raw_diagonals_left.min(b_b.raw_diagonals_left);
                    Ok(diags)
                }
                (Err(e), Ok(_)) => {
                    *budget = b_a;
                    Err(e)
                }
                (Ok(_), Err(e)) => {
                    *budget = b_b;
                    Err(e)
                }
                (Err(ea), Err(eb)) => Err(select_tighter_refusal(b_a, ea, b_b, eb, budget)),
            }
        }
    }
}

fn transpose_strips(strips: &[Rect]) -> Vec<Rect> {
    let mut out: Vec<Rect> = strips
        .iter()
        .map(|r| Rect {
            x0: r.y0,
            y0: r.x0,
            x1: r.y1,
            y1: r.x1,
        })
        .collect();
    out.sort_unstable_by_key(|r| (r.y0, r.x0));
    out
}

fn transpose_diagonals(diags: &mut [DiagonalCut]) {
    for d in diags.iter_mut() {
        if d.rising {
            *d = DiagonalCut {
                x0: d.y0,
                y0: d.x0,
                x1: d.y1,
                y1: d.x1,
                rising: true,
            };
        } else {
            *d = DiagonalCut {
                x0: d.y1,
                y0: d.x1,
                x1: d.y0,
                y1: d.x0,
                rising: false,
            };
        }
    }
    diags.sort_unstable_by_key(|a| (a.x0, a.y0, a.x1, a.y1));
}

/// Discovers all strictly visible opposing concave-corner diagonal candidates
/// from `union`, selecting the smaller of `H_strips` / `V_strips` (and
/// evaluating both symmetrically on equal strip counts) so discovery cost and
/// budget refusals stay invariant under transposition and `D_4` symmetries.
pub(super) fn find_diagonals_from_union(
    union: &PieceUnion,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<Vec<DiagonalCut>, Raised> {
    if !sections.has_sections() || union.h_strips.len() < 2 || union.v_strips.len() < 2 {
        return Ok(Vec::new());
    }
    match union.h_strips.len().cmp(&union.v_strips.len()) {
        std::cmp::Ordering::Less => find_diagonals_from_h_strips(&union.h_strips, sections, budget),
        std::cmp::Ordering::Greater => {
            let min_steps = union.v_strips.len().saturating_mul(4);
            if budget.steps_left < min_steps {
                budget.take_steps(min_steps)?;
            }
            let v_as_h = transpose_strips(&union.v_strips);
            let mut diags = find_diagonals_from_h_strips(&v_as_h, sections, budget)?;
            transpose_diagonals(&mut diags);
            Ok(diags)
        }
        std::cmp::Ordering::Equal => {
            let min_steps = union.h_strips.len().saturating_mul(4);
            if budget.steps_left < min_steps {
                budget.take_steps(min_steps)?;
            }
            let mut b_h = *budget;
            let mut b_v = *budget;
            let res_h = find_diagonals_from_h_strips(&union.h_strips, sections, &mut b_h);
            let v_as_h = transpose_strips(&union.v_strips);
            let res_v = find_diagonals_from_h_strips(&v_as_h, sections, &mut b_v);
            match (res_h, res_v) {
                (Ok(diags), Ok(_)) => {
                    budget.steps_left = b_h.steps_left.min(b_v.steps_left);
                    budget.raw_diagonals_left = b_h.raw_diagonals_left.min(b_v.raw_diagonals_left);
                    Ok(diags)
                }
                (Err(e), Ok(_)) => {
                    *budget = b_h;
                    Err(e)
                }
                (Ok(_), Err(e)) => {
                    *budget = b_v;
                    Err(e)
                }
                (Err(eh), Err(ev)) => Err(select_tighter_refusal(b_h, eh, b_v, ev, budget)),
            }
        }
    }
}
