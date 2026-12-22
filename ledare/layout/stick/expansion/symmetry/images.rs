// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! When two contacts are each other's images as the rows place them: on one
//! layer, their windows at each other's mirror places ([`Mirror`]), and their
//! canonical site regions, where either carries one, each the other's exact
//! reflection ([`images`]).

use std::collections::BTreeMap;

use cell_rust_proto::ledare::Rect;
use placed_rust_proto::ledare::rows::{Contact, Rows};
use stick_frontend::Span;
use stick_frontend::variant::SymmetryKind;

use super::Expander;

/// Validates and decodes a placed contact's canonical site region.
///
/// Any `checked_site` contact must carry a present, valid, non-empty canonical
/// `site_region`; falling back to its rectangular bounding box is refused.
pub(super) fn checked_contact_region(
    contact: &Contact,
) -> Result<Option<physical_interface::Region>, String> {
    if contact.checked_site {
        let Some(proto_reg) = contact.site_region.as_option() else {
            return Err(format!(
                "checked site `{}` is missing its canonical site_region",
                contact.name
            ));
        };
        let reg = physical_interface::Region::from_proto_normalized(proto_reg).map_err(|e| {
            format!(
                "checked site `{}` has malformed canonical site_region: {e}",
                contact.name
            )
        })?;
        if reg.is_empty() {
            return Err(format!(
                "checked site `{}` has an empty canonical site_region",
                contact.name
            ));
        }
        Ok(Some(reg))
    } else {
        Ok(contact
            .site_region
            .as_option()
            .and_then(|r| physical_interface::Region::from_proto_normalized(r).ok())
            .filter(|r| !r.is_empty()))
    }
}

/// Decodes a placed contact's canonical site region when present and nonempty
/// (caller has already validated all `checked_site` contacts via
/// [`Expander::validate_checked_site_regions`]).
pub(super) fn contact_region(contact: &Contact) -> Option<physical_interface::Region> {
    checked_contact_region(contact).ok().flatten()
}

/// How a statement's image of a window stands: about the centre whose x,
/// four times over, is `centre`, at the same height where `level`, as
/// `mirror_x` keeps each line's height, so that a rigid cell's pin, which a
/// quarter turn may stand at another height than the pin mirrored across
/// from it, has as image a window of its own height alone; with the same x
/// under `mirror_y`, where `centre` is `None`; and under `mirror_y` and
/// `half_turn` at any height, their centre's y being no expansion's.
#[derive(Clone, Copy)]
pub(super) struct Mirror {
    pub(super) kind: SymmetryKind,
    pub(super) centre: Option<i64>,
    pub(super) level: bool,
}

/// Whether two contacts, their windows `a` and `b`, optional canonical site
/// regions `a_reg` and `b_reg`, and layers `x` and `y`, are each other's exact
/// images under `mirror`: on one layer, at each other's mirror places
/// ([`mirrored`]), and—whenever either carries an authored canonical site
/// region—identical as transformed canonical slab regions independent of
/// rectangle subdivision.
pub(super) fn images(
    a: &Rect,
    a_reg: Option<&physical_interface::Region>,
    x: &str,
    b: &Rect,
    b_reg: Option<&physical_interface::Region>,
    y: &str,
    mirror: Mirror,
) -> bool {
    x == y && mirrored(a, b, mirror) && regions_mirror(a, a_reg, b, b_reg, mirror)
}

/// Whether two contacts' exact canonical regions reflect onto each other under
/// `mirror`. When neither contact carries a canonical site region, the
/// rectangular bounding-window check in [`mirrored`] is already exact.
fn regions_mirror(
    a_win: &Rect,
    a_reg: Option<&physical_interface::Region>,
    b_win: &Rect,
    b_reg: Option<&physical_interface::Region>,
    mirror: Mirror,
) -> bool {
    if a_reg.is_none() && b_reg.is_none() {
        return true;
    }
    let single_a;
    let a_slabs: &[physical_interface::Slab] = match a_reg {
        Some(r) => r.slabs(),
        None => {
            if a_win.x0 >= a_win.x1 || a_win.y0 >= a_win.y1 {
                return false;
            }
            single_a = [physical_interface::Slab {
                x0: a_win.x0,
                x1: a_win.x1,
                y_intervals: vec![physical_interface::YInterval {
                    y0: a_win.y0,
                    y1: a_win.y1,
                }],
            }];
            &single_a
        }
    };
    let single_b;
    let b_slabs: &[physical_interface::Slab] = match b_reg {
        Some(r) => r.slabs(),
        None => {
            if b_win.x0 >= b_win.x1 || b_win.y0 >= b_win.y1 {
                return false;
            }
            single_b = [physical_interface::Slab {
                x0: b_win.x0,
                x1: b_win.x1,
                y_intervals: vec![physical_interface::YInterval {
                    y0: b_win.y0,
                    y1: b_win.y1,
                }],
            }];
            &single_b
        }
    };
    if a_slabs.is_empty() || a_slabs.len() != b_slabs.len() {
        return false;
    }
    let bounds = |slabs: &[physical_interface::Slab]| -> (i128, i128, i128, i128) {
        let x0 = i128::from(slabs[0].x0);
        let x1 = i128::from(slabs[slabs.len() - 1].x1);
        let mut y0 = i128::MAX;
        let mut y1 = i128::MIN;
        for s in slabs {
            if let Some(lo) = s.y_intervals.first() {
                y0 = y0.min(i128::from(lo.y0));
            }
            if let Some(hi) = s.y_intervals.last() {
                y1 = y1.max(i128::from(hi.y1));
            }
        }
        (x0, y0, x1, y1)
    };
    let (ax0, ay0, ax1, ay1) = bounds(a_slabs);
    let (bx0, by0, bx1, by1) = bounds(b_slabs);
    match mirror.kind {
        SymmetryKind::MirrorX => {
            let four_x = mirror.centre.map_or(2 * (ax0 + bx1), i128::from);
            if 2 * (ax0 + bx1) != four_x || 2 * (ax1 + bx0) != four_x || ay0 != by0 || ay1 != by1 {
                return false;
            }
            a_slabs.iter().zip(b_slabs.iter().rev()).all(|(sa, sb)| {
                2 * (i128::from(sa.x0) + i128::from(sb.x1)) == four_x
                    && 2 * (i128::from(sa.x1) + i128::from(sb.x0)) == four_x
                    && sa.y_intervals == sb.y_intervals
            })
        }
        SymmetryKind::MirrorY => {
            if ax0 != bx0 || ax1 != bx1 || (ay1 - ay0) != (by1 - by0) {
                return false;
            }
            let y_sum = ay0 + by1;
            a_slabs.iter().zip(b_slabs.iter()).all(|(sa, sb)| {
                sa.x0 == sb.x0
                    && sa.x1 == sb.x1
                    && sa.y_intervals.len() == sb.y_intervals.len()
                    && sa
                        .y_intervals
                        .iter()
                        .zip(sb.y_intervals.iter().rev())
                        .all(|(ya, yb)| {
                            i128::from(ya.y0) + i128::from(yb.y1) == y_sum
                                && i128::from(ya.y1) + i128::from(yb.y0) == y_sum
                        })
            })
        }
        SymmetryKind::HalfTurn => {
            let four_x = mirror.centre.map_or(2 * (ax0 + bx1), i128::from);
            if 2 * (ax0 + bx1) != four_x || 2 * (ax1 + bx0) != four_x || (ay1 - ay0) != (by1 - by0)
            {
                return false;
            }
            let y_sum = ay0 + by1;
            a_slabs.iter().zip(b_slabs.iter().rev()).all(|(sa, sb)| {
                2 * (i128::from(sa.x0) + i128::from(sb.x1)) == four_x
                    && 2 * (i128::from(sa.x1) + i128::from(sb.x0)) == four_x
                    && sa.y_intervals.len() == sb.y_intervals.len()
                    && sa
                        .y_intervals
                        .iter()
                        .zip(sb.y_intervals.iter().rev())
                        .all(|(ya, yb)| {
                            i128::from(ya.y0) + i128::from(yb.y1) == y_sum
                                && i128::from(ya.y1) + i128::from(yb.y0) == y_sum
                        })
            })
        }
    }
}

/// Whether two contacts' windows `a` and `b` stand at each other's mirror
/// places under `mirror`: across x the same under `mirror_y`, else mirrored
/// about its centre, and at the same height where it is level.
pub(super) fn mirrored(a: &Rect, b: &Rect, mirror: Mirror) -> bool {
    match mirror.centre {
        None => a.x0 == b.x0 && a.x1 == b.x1,
        Some(four) => {
            2 * (a.x0 + b.x1) == four
                && 2 * (a.x1 + b.x0) == four
                && (!mirror.level || (a.y0 == b.y0 && a.y1 == b.y1))
        }
    }
}

/// The window that `mirror` makes the image of window `a`: across x the
/// same under `mirror_y`, else mirrored about its centre.
pub(super) fn image_window(a: &Rect, mirror: Mirror) -> Rect {
    let mut image = a.clone();
    if let Some(four) = mirror.centre {
        image.x0 = four / 2 - a.x1;
        image.x1 = four / 2 - a.x0;
    }
    image
}

impl Expander<'_> {
    /// Rejects any placed `checked_site` contact whose canonical `site_region`
    /// is missing, malformed, or empty so expansion never falls back to a
    /// rectangular bounding box.
    pub(in crate::expand) fn validate_checked_site_regions(&mut self, rows: &Rows) {
        let mut span_by_row: BTreeMap<&str, Span> = BTreeMap::new();
        for thing in &self.variant.things {
            if let Some(label) = thing.label.as_deref() {
                span_by_row.insert(label, thing.range);
            }
        }
        for row in &rows.rows {
            let span = span_by_row
                .get(row.name.as_str())
                .copied()
                .unwrap_or_default();
            for contact in &row.contacts {
                if let Err(msg) = checked_contact_region(contact) {
                    self.fail(span, msg);
                }
            }
            if let Some(rail) = row.rail.as_option()
                && let Err(msg) = checked_contact_region(rail)
            {
                self.fail(span, msg);
            }
        }
    }
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod images_tests;
