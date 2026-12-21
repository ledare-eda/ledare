// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide::locals` (`reach_of`, `try_add_lp_bounds`, and
//! `GridBounds`).

use super::*;
use geometry::Rect;

#[test]
fn reach_of_rounds_up_to_grid_and_scales_with_bound_lines() {
    let shapes = [Shape::new("m1", Rect::new(-100, 0, 500, 200), "n")];
    let base = reach_of(&shapes, &[], None, 0, 5).expect("base reach");
    assert!(base > 0);
    let bound = BoundLine {
        label: "line".into(),
        axis: request::LineAxis::Y,
        at_nm: 1000,
        source: request::LineSource::Single(request::LineTerm::Segment("s".into())),
    };
    let expanded = reach_of(&shapes, &[bound], None, 0, 5).expect("bound reach");
    assert!(expanded >= base);
}

#[test]
fn try_add_lp_bounds_emits_equality_range_and_respects_ceiling() {
    let mut c = Constraints::new(5, &[], metric::Native);
    let names = vec!["s0".to_string()];

    // Equal bounds emit a single equality row `v - 10*g == 0`.
    assert!(try_add_lp_bounds(
        &mut c, "v.x", "g0", 10, 10, "eq", "lo", "hi", &names
    ));
    assert_eq!(c.sums().len(), 1);
    assert_eq!(c.sums()[0].lower, 0);
    assert_eq!(c.sums()[0].upper, Some(0));
    assert_eq!(
        c.sums()[0].terms,
        vec![("v.x".into(), 1), ("g0".into(), -10)]
    );

    // Range bounds emit two LP-visible rows `v - lo*g >= 0` and `-v + hi*g >= 0`.
    assert!(try_add_lp_bounds(
        &mut c, "v.y", "g0", -5, 20, "eq", "lo", "hi", &names
    ));
    assert_eq!(c.sums().len(), 3);
    assert!(c.sums()[1].enforcement.is_none());
    assert!(c.sums()[2].enforcement.is_none());

    // Bounds past `1 << 60` are declined without adding rows.
    let huge = (1i128 << 60) + 1;
    assert!(!try_add_lp_bounds(
        &mut c, "v.z", "g0", -huge, 0, "eq", "lo", "hi", &names
    ));
    assert_eq!(c.sums().len(), 3);
}

#[test]
fn grid_bounds_reads_zero_pinned_and_inward_rounded_probe_bounds() {
    let mut probe = Constraints::new(5, &[], metric::Native);
    // `$zero <= x` by 12 nm (rounds up to 3 grid units = 15 nm) and
    // `x <= $zero + 28 nm` (rounds down to 5 grid units = 25 nm).
    probe.add("$zero", "x", 12, "lo", &[], "").unwrap();
    probe.add("x", "$zero", -28, "hi", &[], "").unwrap();
    let pinned = BTreeMap::from([("p".to_string(), 100i64)]);
    let mut gb = GridBounds::new(Some(&mut probe), pinned, 5);

    assert_eq!(gb.of("$zero").unwrap(), (Some(0), Some(0)));
    assert_eq!(gb.of("p").unwrap(), (Some(20), Some(20)));
    assert_eq!(gb.of("x").unwrap(), (Some(3), Some(5)));
    // Second lookup serves the cached entry identically.
    assert_eq!(gb.of("x").unwrap(), (Some(3), Some(5)));
    assert_eq!(gb.of("free").unwrap(), (None, None));
}
