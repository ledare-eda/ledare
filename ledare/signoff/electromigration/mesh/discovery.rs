// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Candidate diagonal cross-section discovery directly from the exact
//! canonical horizontal strip decomposition `H_strips`, using heavy-light
//! corridor compression and exact `ShadowEnvelope` strict-interior visibility.

use geometry::Rect;

use super::visibility::{Concave, TrapezoidMap, has_staggered_pair};
use super::{DiagonalBudget, LayerSections};
use crate::Raised;
use crate::exact::sort_budgeted_by;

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

/// Discovers all strictly visible opposing concave-corner diagonal candidates
/// directly from canonical `H_strips` (without allocating any Cartesian grid).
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
    sort_budgeted_by(
        &mut found,
        |a, b| (a.x0, a.y0, a.x1, a.y1).cmp(&(b.x0, b.y0, b.x1, b.y1)),
        || budget.take_step(),
    )?;
    Ok(found)
}
