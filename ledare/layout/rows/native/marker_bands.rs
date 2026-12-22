// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The MOSFET markers' bands of a frame whose rows stand under one set of
//! markers, and the bounds that keep its shapes inside them ([`super::mixed`]
//! has those of any other frame).

use devices::{Rect, Shape};
use placed::{Apart, Edges};
use python_format::{format_g, true_divide};
use tech::{LeastRows, Tech};

use super::{ByShape, Failure, Native, Placing, refused};
use crate::Error;
use crate::stacking::{self, Stacked};

/// Assemble one marker band rectangle per MOSFET marker of `tech.markers()`
/// around the frame's contributors (diffusion, taps, poly, wells; never
/// implants), append each band to `shapes` with its outer-row `edges`, check
/// that every contributor stays enclosed at the placed `offsets`, and return
/// the deduplicated contributor bounds (`Rows.marker_bounds`).
#[allow(clippy::too_many_arguments)]
pub(super) fn assemble_marker_bands(
    tech: &Tech,
    least: LeastRows,
    rows: &[Native],
    built: &[Stacked],
    groups: &[Option<usize>],
    offsets: &[i64],
    shapes: &mut Vec<Shape>,
    owners: &ByShape<String>,
    edges: &mut ByShape<Edges>,
) -> Placing<Vec<Apart>> {
    if tech.markers().is_empty() || rows.is_empty() {
        return Ok(Vec::new());
    }
    let n = rows.len();
    let index_of = |name: &str| -> usize {
        let k = rows.iter().position(|r| r.name() == name).expect("a row");
        n - 1 - k
    };
    let bottom_idx = 0usize;
    let top_idx = n - 1;
    let bottom_name = rows[n - 1].name();
    let top_name = rows[0].name();

    // Outer rows' least distance: depends only on `built` (independent of
    // stated or solved gaps) so band edges depend on outer rows alone and
    // re-placing after a solve reproduces the exact band.
    let zeros = vec![0; built.len().saturating_sub(1)];
    let least_offsets =
        stacking::native_offsets_abutting(tech, least, built, &zeros, &[], groups)?.0;
    let least_span = least_offsets[top_idx] - least_offsets[bottom_idx];

    let least_cap = tech.extension("poly", "diff")?;
    let cap_growth = tech
        .relaxed_end_cap()?
        .map_or(0, |relaxed| (relaxed - least_cap).max(0));

    #[derive(Clone, Copy)]
    enum Kind {
        Diffusion,
        Poly,
        Well,
    }
    struct Contributor<'a> {
        layer: &'a str,
        rect: Rect,
        kind: Kind,
        low_i: usize,
        low_c: i64,
        high_i: usize,
        high_c: i64,
    }

    let mut contributors: Vec<Contributor<'_>> = Vec::new();
    for s in shapes.iter() {
        let kind = match s.layer.as_str() {
            "diff" | "tap" => Kind::Diffusion,
            "poly" => Kind::Poly,
            "nwell" => Kind::Well,
            _ => continue,
        };
        let (low_i, low_c, high_i, high_c) = if let Some(((lo, lo_c), (hi, hi_c))) = edges.get(s) {
            (index_of(lo), *lo_c, index_of(hi), *hi_c)
        } else if let Some(owner) = owners.get(s) {
            let idx = index_of(owner);
            (idx, s.rect.y0 - offsets[idx], idx, s.rect.y1 - offsets[idx])
        } else {
            return Err(Failure::Error(Error::Assertion(format!(
                "contributor {} {} has neither owner nor edges",
                s.layer, s.rect
            ))));
        };
        contributors.push(Contributor {
            layer: s.layer.as_str(),
            rect: s.rect,
            kind,
            low_i,
            low_c,
            high_i,
            high_c,
        });
    }
    if contributors.is_empty() {
        return Ok(Vec::new());
    }

    let mut bands: Vec<(Shape, Edges)> = Vec::new();
    let mut bounds: Vec<Apart> = Vec::new();
    let mut record_bound = |lower: String, upper: String, need: i64, reason: String| {
        if let Some(existing) = bounds
            .iter_mut()
            .find(|b| b.lower == lower && b.upper == upper)
        {
            if need > existing.least {
                existing.least = need;
                existing.reason = reason;
            }
        } else {
            bounds.push(Apart {
                lower,
                upper,
                least: need,
                reason,
            });
        }
    };

    for marker_name in tech.markers() {
        let marker = tech.mos_marker(marker_name).expect("active MOSFET marker");
        let min_width = tech.layer(marker_name)?.min_width_nm;
        let reach_x = |kind: Kind| -> i64 {
            match kind {
                Kind::Diffusion => marker.diffusion_enclosure_nm,
                Kind::Poly => marker.poly_enclosure_nm,
                Kind::Well => 0,
            }
        };
        let reach_y = |kind: Kind| -> i64 {
            match kind {
                Kind::Diffusion => marker.diffusion_enclosure_nm,
                Kind::Poly => marker.poly_enclosure_nm + cap_growth,
                Kind::Well => 0,
            }
        };

        let raw_x0 = contributors
            .iter()
            .map(|c| c.rect.x0 - reach_x(c.kind))
            .min()
            .expect("non-empty contributors");
        let raw_x1 = contributors
            .iter()
            .map(|c| c.rect.x1 + reach_x(c.kind))
            .max()
            .expect("non-empty contributors");
        let mut x0 = tech.snap_down(raw_x0)?;
        let mut x1 = tech.snap_up(raw_x1)?;
        if x1 - x0 < min_width {
            let short = min_width - (x1 - x0);
            let grow = tech.snap_up(devices::ceil(short, 2)?)?;
            x0 -= grow;
            x1 += grow;
        }

        let raw_bottom = contributors
            .iter()
            .filter(|c| c.low_i == bottom_idx)
            .map(|c| c.low_c - reach_y(c.kind))
            .min()
            .ok_or_else(|| {
                Failure::Error(Error::Assertion(format!(
                    "bottom row {bottom_name} has no contributor for marker {marker_name}"
                )))
            })?;
        let raw_top = contributors
            .iter()
            .filter(|c| c.high_i == top_idx)
            .map(|c| c.high_c + reach_y(c.kind))
            .max()
            .ok_or_else(|| {
                Failure::Error(Error::Assertion(format!(
                    "top row {top_name} has no contributor for marker {marker_name}"
                )))
            })?;
        let mut const_bottom = tech.snap_down(raw_bottom)?;
        let mut const_top = tech.snap_up(raw_top)?;
        let min_height = least_span + const_top - const_bottom;
        if min_height < min_width {
            let short = min_width - min_height;
            let grow = tech.snap_up(devices::ceil(short, 2)?)?;
            const_bottom -= grow;
            const_top += grow;
        }

        let y0 = offsets[bottom_idx] + const_bottom;
        let y1 = offsets[top_idx] + const_top;
        let band = Shape::new(marker_name, Rect::checked(x0, y0, x1, y1)?, "");
        let band_edges = (
            (bottom_name.clone(), const_bottom),
            (top_name.clone(), const_top),
        );

        for c in &contributors {
            let enc = reach_y(c.kind);
            if c.low_i != bottom_idx {
                let need = const_bottom - c.low_c + enc;
                let actual_dist = offsets[c.low_i] - offsets[bottom_idx];
                let row_name = rows[n - 1 - c.low_i].name();
                if actual_dist < need {
                    let shortfall = need - actual_dist;
                    return refused(format!(
                        "row {row_name}'s {} shape {} breaks marker {marker_name}'s bottom edge \
                         by {shortfall} nm (needs {need} nm above bottom row {bottom_name}, \
                         placed at {actual_dist} nm)",
                        c.layer, c.rect
                    ));
                }
                let reason = format!(
                    "row {row_name} at least {} um above row {bottom_name}: keep {} inside \
                     marker {marker_name}'s bottom edge",
                    format_g(true_divide(need, 1000)),
                    c.layer
                );
                record_bound(bottom_name.clone(), row_name, need, reason);
            }
            if c.high_i != top_idx {
                let need = c.high_c + enc - const_top;
                let actual_dist = offsets[top_idx] - offsets[c.high_i];
                let row_name = rows[n - 1 - c.high_i].name();
                if actual_dist < need {
                    let shortfall = need - actual_dist;
                    return refused(format!(
                        "row {row_name}'s {} shape {} breaks marker {marker_name}'s top edge by \
                         {shortfall} nm (needs {need} nm below top row {top_name}, placed at \
                         {actual_dist} nm)",
                        c.layer, c.rect
                    ));
                }
                let reason = format!(
                    "row {top_name} at least {} um above row {row_name}: keep {} inside marker \
                     {marker_name}'s top edge",
                    format_g(true_divide(need, 1000)),
                    c.layer
                );
                record_bound(row_name, top_name.clone(), need, reason);
            }
        }
        bands.push((band, band_edges));
    }

    for (band, band_edges) in bands {
        edges.insert(&band, band_edges);
        shapes.push(band);
    }
    Ok(bounds)
}
