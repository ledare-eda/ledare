// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A graph's pin that is a child's checked pin, as what lands on it is held
//! there (`Contact`): whether and where a footprint about its point fits a
//! maximal rectangle of the pin, on the grid, and the differences that hold it
//! there; a pad's box as such a footprint; and the names and the bound of the
//! choices between those rectangles. The pins' windows, the accesses'
//! landings and the pads' orientations share them.

use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use placing::{Footprint, Region, Wide};
use reading::RowsHeld;
use results::{CutChoice, way};
use shapes::Shape;
use via_rows::OptionRows;

/// Where a contact's point may stand, `(low_x, high_x, low_y, high_y)`.
pub(super) type PointBounds = (i128, i128, i128, i128);

/// A graph's pin (`pin`) that is a child's checked pin (`checked`), on
/// `layer`: how the reasons say it (`desc`); the variables that it moves with, its
/// frame's in x and its row's in y, each with its offset as placed
/// (`frame_at`, `row_at`), as the pin's region stands as placed; and the
/// grid.
pub(super) struct Contact<'a> {
    pub(super) pin: &'a str,
    pub(super) layer: &'a str,
    pub(super) checked: &'a lowered_rows::CheckedPin,
    pub(super) desc: String,
    pub(super) frame: &'a str,
    pub(super) frame_at: i128,
    pub(super) row: &'a str,
    pub(super) row_at: i128,
    pub(super) grid: i128,
}

impl<'a> Contact<'a> {
    pub(super) fn of(
        held_rows: &'a RowsHeld,
        pin: &'a str,
        layer: &'a str,
        checked: &'a lowered_rows::CheckedPin,
        grid: i64,
    ) -> Contact<'a> {
        let frame = held_rows
            .pin_frames
            .get(pin)
            .map_or("$zero", String::as_str);
        let row = held_rows.pin_rows.get(pin).map_or("$zero", String::as_str);
        Contact {
            pin,
            layer,
            checked,
            desc: checked.describe(pin, layer),
            frame,
            frame_at: i128::from(held_rows.rows_at.get(frame).copied().unwrap_or(0)),
            row,
            row_at: i128::from(held_rows.rows_at.get(row).copied().unwrap_or(0)),
            grid: i128::from(grid),
        }
    }

    /// Where the point that footprint `fp` is about may stand so that `rect`,
    /// a rectangle of the pin's, holds `fp` (`rect_bounds_for_footprint`).
    pub(super) fn fits(&self, rect: &Rect, fp: Region) -> Option<PointBounds> {
        rect_bounds_for_footprint(rect, fp, self.frame_at, self.row_at, self.grid)
    }

    /// The differences that hold `node`'s point within `bounds`, each saying
    /// `what` of the pin it is and naming `names`.
    pub(super) fn point_within(
        &self,
        node: &str,
        bounds: PointBounds,
        what: &str,
        names: &[&str],
    ) -> Vec<Wide> {
        let (x, y) = (format!("{node}.x"), format!("{node}.y"));
        self.within([&x, &x, &y, &y], bounds, what, names)
    }

    /// The differences that hold `pad`, via `via`'s on the pin's layer, whose
    /// edges are the solve's own, within `rect` of the pin.
    pub(super) fn pad_within(
        &self,
        via: &str,
        pad: &Footprint,
        rect: &Rect,
        what: &str,
    ) -> Vec<Wide> {
        self.within(
            [&pad.x0, &pad.x1, &pad.y0, &pad.y1].map(|e| e.variable.as_str()),
            (
                i128::from(rect.x0) - pad.x0.offset,
                i128::from(rect.x1) - pad.x1.offset,
                i128::from(rect.y0) - pad.y0.offset,
                i128::from(rect.y1) - pad.y1.offset,
            ),
            &format!("{via} {what}"),
            &[self.pin, via],
        )
    }

    /// The four differences that hold the variables `left` and `right` in x
    /// and `bottom` and `top` in y within `bounds`: the left one from below,
    /// the right one from above, and so in y.
    fn within(
        &self,
        [left, right, bottom, top]: [&str; 4],
        (low_x, high_x, low_y, high_y): PointBounds,
        what: &str,
        names: &[&str],
    ) -> Vec<Wide> {
        let (frame, frame_at, row, row_at) = (self.frame, self.frame_at, self.row, self.row_at);
        [
            (frame, left, low_x - frame_at, "lower x"),
            (right, frame, frame_at - high_x, "upper x"),
            (row, bottom, low_y - row_at, "lower y"),
            (top, row, row_at - high_y, "upper y"),
        ]
        .map(|(before, after, distance, end)| {
            let reason = format!("{}: {what} {end}", self.desc);
            Wide::new(before, after, distance, &reason, names)
        })
        .into()
    }
}

/// Whether the solve may take option `k` of `choice`: one that isn't left out
/// of it and that nothing has ruled out so far (`OptionRows::drop`).
pub(super) fn may_take(choice: &CutChoice, k: usize, option_rows: &OptionRows) -> bool {
    !choice.left_out.contains(&way(&choice.options[k]))
        && !option_rows
            .dropped
            .get(choice.name.as_str())
            .is_some_and(|d| d.contains_key(&k))
}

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
) -> Option<PointBounds> {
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
    let on_layer = shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| Region::of(&s.rect));
    bounding(on_layer)
}

/// The box of `regions`, None of none.
pub(super) fn bounding(regions: impl IntoIterator<Item = Region>) -> Option<Region> {
    regions.into_iter().reduce(|a, b| Region {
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
