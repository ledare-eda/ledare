// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether and where a footprint about its contact's point fits a maximal
//! rectangle of a child's checked site, on the grid; a pad's box as such a
//! footprint; and the names and the bound of the choices between those
//! rectangles. The sites' windows, the accesses' landings and the pads'
//! orientations share them.

use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use placing::{Region, Wide};
use shapes::Shape;

/// Returns the valid contact-point bounds `(low_x, high_x, low_y, high_y)` for
/// footprint `fp` inside maximal rectangle `rect`, or `None` if no grid point
/// `(x, y)` relative to `(frame_at, row_at)` satisfies exact containment when
/// snapped inward to `grid`. Keeps exact equality (`dx_lo + dx_hi == 0`).
pub(super) fn rect_bounds_for_footprint(
    rect: &Rect,
    fp: Region,
    frame_at: i128,
    row_at: i128,
    grid: i128,
) -> Option<(i128, i128, i128, i128)> {
    let low_x = i128::from(rect.x0) - fp.x0;
    let high_x = i128::from(rect.x1) - fp.x1;
    let low_y = i128::from(rect.y0) - fp.y0;
    let high_y = i128::from(rect.y1) - fp.y1;
    let ceil_div = |n: i128| -floor_div_wide(-n, grid);
    let dx_lo = ceil_div(low_x - frame_at);
    let dx_hi = ceil_div(frame_at - high_x);
    let dy_lo = ceil_div(low_y - row_at);
    let dy_hi = ceil_div(row_at - high_y);
    if dx_lo + dx_hi > 0 || dy_lo + dy_hi > 0 {
        return None;
    }
    Some((low_x, high_x, low_y, high_y))
}

/// Rounds `fp` outward to multiples of `grid`, matching `via_rows::choice_footprints`.
pub(super) fn round_out_region(fp: Region, grid: i128) -> Region {
    Region {
        x0: floor_div_wide(fp.x0, grid) * grid,
        y0: floor_div_wide(fp.y0, grid) * grid,
        x1: -floor_div_wide(-fp.x1, grid) * grid,
        y1: -floor_div_wide(-fp.y1, grid) * grid,
    }
}

/// Bounding box of `shapes` on `layer`, or `None` if no shape lies on `layer`.
pub(super) fn pad_box_on_layer(shapes: &[Shape], layer: &str) -> Option<Region> {
    shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| Region::of(&s.rect))
        .reduce(|a, b| Region {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        })
}

/// Encodes a sequence of identifier parts injectively as length-prefixed
/// tokens (`<len>:<part>` joined by `.`) so legal dotted names such as
/// `(p, a.v)` and `(p.a, v)` never collide in solver choice or binary names.
pub(super) fn encoded_key(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| format!("{}:{part}", part.len()))
        .collect::<Vec<_>>()
        .join(".")
}

/// Maximum distance spread across options for any shared `(before, after)`
/// difference pair, used to size `big` for multi-orientation `Constraints::one_of`.
pub(super) fn max_diff_span(options: &[Vec<Wide>]) -> i128 {
    let mut bounds: Ordered<(&str, &str), (i128, i128)> = Ordered::new();
    for opt in options {
        for d in opt {
            let key = (d.before.as_str(), d.after.as_str());
            let (lo, hi) = bounds
                .get(&key)
                .copied()
                .unwrap_or((d.distance, d.distance));
            bounds.insert(key, (lo.min(d.distance), hi.max(d.distance)));
        }
    }
    bounds
        .iter()
        .map(|(_, &(lo, hi))| hi - lo)
        .max()
        .unwrap_or(0)
}
