// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A band about a target, `within(value, target, <keyword> = ...)`, of the
//! kind that its one keyword states (docs/bench_format.md): `absolute`, the
//! target less to the target plus a tolerance in the unit of its
//! differences; `relative`, the same of a fraction of its magnitude; and
//! `factor`, the target over a factor to the target times it.

pub use bounds::Band;

use crate::model::{Expression, Tolerance, tolerance};

/// `tolerance`'s band, its kind and its tolerance; None of a model that
/// states none, which the checker refuses.
pub fn band(tolerance: &Tolerance) -> Option<(Band, &Expression)> {
    match &tolerance.by {
        Some(tolerance::By::Absolute(by)) => Some((Band::Absolute, by)),
        Some(tolerance::By::Relative(by)) => Some((Band::Relative, by)),
        Some(tolerance::By::Factor(by)) => Some((Band::Factor, by)),
        None => None,
    }
}

/// `tolerance`'s band's tolerance, to change in place.
pub fn band_mut(tolerance: &mut Tolerance) -> Option<&mut Expression> {
    match &mut tolerance.by {
        Some(
            tolerance::By::Absolute(by) | tolerance::By::Relative(by) | tolerance::By::Factor(by),
        ) => Some(by),
        None => None,
    }
}
