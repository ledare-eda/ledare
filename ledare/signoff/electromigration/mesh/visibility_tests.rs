// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::mesh::{
    DiagonalBudget, LayerSections, LazyRectTree, MOST_CELLS, MOST_DIAGONAL_STEPS, Span, meshed,
    meshed_raw,
};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// Corner-grazing visibility checks (falling and rising): two wide arms whose
/// 1414 nm diagonal passes the orthogonal-width bound, with a 100 x 100 empty
/// hole placed either 1 nm clear of the midpoint (visible) or touching the
/// exact midpoint (not visible).
#[test]
fn diagonal_corner_grazing_hole_visibility() {
    let diagonals = |rects: &[Rect]| -> Vec<Span> {
        meshed(rects, 280.0, 3.0, &[], MOST_CELLS)
            .expect("meshed")
            .sections
            .into_iter()
            .filter(|s| matches!(s.span, Span::Diagonal { .. }))
            .map(|s| s.span)
            .collect()
    };

    let falling_with_hole = |gap: i64| -> Vec<Rect> {
        let h0 = 500 + gap;
        let h1 = 600 + gap;
        vec![
            rect(-5000, -2000, 1000, h0),
            rect(-5000, h0, h0, 1000),
            rect(0, 0, h0, 3000),
            rect(h0, 0, 6000, h0),
            rect(h1, h0, 6000, 3000),
            rect(0, h1, 6000, 3000),
        ]
    };
    let falling_target = Span::Diagonal {
        x0: 0,
        y0: 1000,
        x1: 1000,
        y1: 0,
    };
    assert!(diagonals(&falling_with_hole(1)).contains(&falling_target));
    assert!(!diagonals(&falling_with_hole(0)).contains(&falling_target));

    let rising_with_hole = |gap: i64| -> Vec<Rect> {
        let hx0 = 500 + gap;
        let hx1 = 600 + gap;
        let hy0 = 400 - gap;
        let hy1 = 500 - gap;
        vec![
            rect(-5000, hy1, 1000, 3000),
            rect(-5000, 0, hx0, hy1),
            rect(0, -2000, hx0, 1000),
            rect(hx0, hy1, 6000, 1000),
            rect(hx1, -2000, 6000, hy1),
            rect(0, -2000, 6000, hy0),
        ]
    };
    let rising_target = Span::Diagonal {
        x0: 0,
        y0: 0,
        x1: 1000,
        y1: 1000,
    };
    assert!(diagonals(&rising_with_hole(1)).contains(&rising_target));
    assert!(!diagonals(&rising_with_hole(0)).contains(&rising_target));
}

/// Round-6 Finding 1 regression: opposing concave corners whose y coordinates
/// cannot form a diagonal must be filtered by both coordinates in
/// `O((L + R) log R)` without enumerating non-qualifying pairs or exhausting
/// `MOST_DIAGONAL_STEPS`, in both pruned and unpruned modes.
#[test]
fn non_staggered_corner_pairs_do_not_exhaust_diagonal_budget() {
    let tabs = 8_192i64;
    let pitch = 500i64;
    let tab_w = 250i64;
    let left_span = tabs * pitch;
    let bridge_x0 = left_span;
    let bridge_x1 = bridge_x0 + 500;
    let right_x0 = bridge_x1;
    let right_x1 = right_x0 + tabs * pitch;

    let mut rects = Vec::with_capacity((tabs * 2 + 4) as usize);
    // Left rail [0, left_span] x [0, 500], full-height bridge [bridge_x0, bridge_x1] x [0, 1000],
    // right rail [right_x0, right_x1] x [500, 1000].
    rects.push(rect(0, 0, bridge_x1, 500));
    rects.push(rect(bridge_x0, 0, bridge_x1, 1000));
    rects.push(rect(bridge_x0, 500, right_x1, 1000));
    for k in 0..tabs {
        let lx0 = k * pitch + 100;
        rects.push(rect(lx0, 500, lx0 + tab_w, 1000));
        let rx0 = right_x0 + k * pitch + 100;
        rects.push(rect(rx0, 0, rx0 + tab_w, 500));
    }

    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &rects,
            500.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "mode {mode:?}");
    }

    // Also add one higher tab on the far right overlapping the last downward
    // tab (`right_x1 - 400..right_x1 - 150`) so `b`-ranges overlap across all
    // 8,192 tabs while only 1 staggered falling pair exists.
    rects.push(rect(right_x1 - 200, 1000, right_x1, 1500));
    for (mode, expected) in [
        (LayerSections::CurrentDensity(1.0), 0usize),
        (LayerSections::KeepAllDiagonals, 1usize),
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &rects,
            500.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("shifted-y mode {mode:?} failed: {e:?}"));
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS / 2,
            "mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
        assert_eq!(raw.diagonals.len(), expected, "shifted-y mode {mode:?}");
    }
}

/// Round-7 Finding regression: sparse nets whose `(nx - 1) * (ny - 1)` coarse
/// grid exceeds `MOST_DIAGONAL_STEPS` must discover concave corners from
/// occupied blocks instead of scanning empty grid vertices, both when zero
/// staggered pairs exist and when a real diagonal is present.
#[test]
fn sparse_l_rail_tabs_do_not_scan_empty_grid() {
    let mut rects = Vec::with_capacity(8_202);
    rects.push(rect(0, 0, 820_200, 100));
    rects.push(rect(0, 100, 100, 820_200));
    for t in (200..=820_000i64).step_by(200) {
        rects.push(rect(t, 100, t + 100, 200));
        rects.push(rect(100, t, 200, t + 100));
    }

    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &rects,
            100.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("sparse L-rail mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "mode {mode:?} spent too many steps on sparse grid: {} left",
            budget.steps_left
        );
    }

    // Adding a single corner pad at `(-50, -50, 50, 50)` introduces one visible
    // falling diagonal `(0, 50) -> (50, 0)` on the same 8,200+ x 8,200+ sparse
    // grid; both modes must find it without exhausting `DiagonalBudget`.
    let mut with_diag = rects;
    with_diag.push(rect(-50, -50, 50, 50));
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &with_diag,
            100.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("sparse L-rail + diagonal mode {mode:?} failed: {e:?}"));
        let spans: Vec<(i64, i64, i64, i64)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1))
            .collect();
        assert_eq!(spans, vec![(0, 50, 50, 0)], "mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "mode {mode:?} spent too many steps with diagonal: {} left",
            budget.steps_left
        );
    }

    // Verify all four concave corner types emitted from a single central cell
    // (`+` junction) match identically on the sparse occupied-cell path
    // (`(nx - 1) * (ny - 1) > divided_blocks.len()`).
    let mut sparse_plus = vec![
        rect(0, 100, 300, 200),
        rect(100, 0, 200, 300),
        rect(300, 100, 6_300, 150),
        rect(100, 300, 150, 6_300),
    ];
    for t in (400..=6_100i64).step_by(200) {
        sparse_plus.push(rect(t, 150, t + 100, 180));
        sparse_plus.push(rect(150, t, 180, t + 100));
    }
    let mut plus_budget = DiagonalBudget::default();
    let plus_raw = meshed_raw(
        &sparse_plus,
        10_000.0,
        100.0,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut plus_budget,
    )
    .expect("sparse plus");
    let plus_spans: Vec<(i64, i64, i64, i64)> = plus_raw
        .diagonals
        .iter()
        .map(|d| (d.x0, d.y0, d.x1, d.y1))
        .collect();
    assert!(
        plus_spans.contains(&(100, 100, 200, 200)),
        "missing rising SW->NE diagonal from central cell: {plus_spans:?}"
    );
    assert!(
        plus_spans.contains(&(100, 200, 200, 100)),
        "missing falling NW->SE diagonal from central cell: {plus_spans:?}"
    );

    // Sparse grid where every column has many fine subdivisions inside a single
    // tall coarse row (`y = -20_000..0` subdivided 200x) must jump across fine
    // rows in `O(K_a * (log ny + log col))` instead of falling back to `ny` per
    // column.
    let mut subdivided = Vec::with_capacity(8_203);
    subdivided.push(rect(0, -20_000, 820_200, 100));
    subdivided.push(rect(0, 100, 100, 820_200));
    for t in (200..=820_000i64).step_by(200) {
        subdivided.push(rect(t, 100, t + 100, 200));
        subdivided.push(rect(100, t, 200, t + 100));
    }
    let mut sub_budget = DiagonalBudget::default();
    let sub_raw = meshed_raw(
        &subdivided,
        100.0,
        3.0,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::CurrentDensity(1.0),
        &mut sub_budget,
    )
    .expect("subdivided sparse L-rail");
    assert!(sub_raw.diagonals.is_empty());
    assert!(
        sub_budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
        "subdivided sparse L-rail spent too many steps: {} left",
        sub_budget.steps_left
    );
}

/// Round-8 Finding 1 regression: sparse inverted-L rails whose staggered
/// corners lie on separate arms and cannot see each other must not exhaust
/// `DiagonalBudget` in either `CurrentDensity` or `KeepAllDiagonals`, with or
/// without an extra real diagonal on the untabbed corner.
#[test]
fn sparse_inverted_l_rail_does_not_exhaust_diagonal_budget() {
    let build_inverted_l = |n: i64| -> (i64, Vec<Rect>) {
        let v = 200 * n + 200;
        let mut rects = Vec::with_capacity((2 * n + 3) as usize);
        rects.push(rect(0, v, v + 100, v + 100));
        rects.push(rect(v, 0, v + 100, v));
        for k in 1..=n {
            let t = 200 * k;
            rects.push(rect(t, v + 100, t + 100, v + 200));
            rects.push(rect(v + 100, t, v + 200, t + 100));
        }
        (v, rects)
    };

    // n = 500: both modes succeed with zero diagonals.
    let (_, rects_500) = build_inverted_l(500);
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &rects_500,
            100.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("inverted-L n=500 mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "n=500 mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "n=500 mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
    }

    // n = 4,100: both modes succeed with zero diagonals, and adding a real
    // rising-diagonal pad `(v + 50, -50, v + 150, 50)` finds `(v + 50, 0) -> (v + 100, 50)`.
    let (v, mut rects_4100) = build_inverted_l(4_100);
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &rects_4100,
            100.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("inverted-L n=4100 mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "n=4100 mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "n=4100 mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
    }

    rects_4100.push(rect(v + 50, -50, v + 150, 50));
    for (mode, expect_pruned_count) in [
        (LayerSections::CurrentDensity(1.0), 1usize),
        (LayerSections::KeepAllDiagonals, 4_101usize),
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &rects_4100,
            100.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("inverted-L n=4100 + pad mode {mode:?} failed: {e:?}"));
        let spans: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        assert_eq!(
            spans.len(),
            expect_pruned_count,
            "n=4100 + pad mode {mode:?}"
        );
        assert!(
            spans.contains(&(v + 50, 0, v + 100, 50, true)),
            "missing real rising diagonal on n=4100 + pad mode {mode:?}"
        );
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "n=4100 + pad mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
    }
}

/// Exhaustive equivalence check: the horizontal trapezoidal visibility funnel
/// (including degree-1 convex-hull chain compression) must emit the exact same
/// visible diagonal set as brute-force `visible_falling`/`visible_rising` on
/// all 65,536 `4 x 4` occupancy patterns plus multi-row corridors and holes.
#[test]
fn trapezoid_funnel_matches_brute_force_on_all_4x4_grids_and_holes() {
    for mask in 0u32..65_536 {
        let mut rects = Vec::new();
        for a in 0..4i64 {
            for b in 0..4i64 {
                if (mask & (1u32 << (a * 4 + b))) != 0 {
                    rects.push(rect(a * 100, b * 100, (a + 1) * 100, (b + 1) * 100));
                }
            }
        }
        if rects.is_empty() {
            continue;
        }
        let expected = brute_force_visible_diagonals(&rects, 1000.0, 100.0);
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &rects,
            1000.0,
            100.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("4x4 meshed_raw");
        let mut actual: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, expected, "mismatch on 4x4 mask {mask:#06x}");
    }

    // Multi-bend corridor + holes + non-uniform spacings exercising convex-hull
    // chain compression (`chain_portals.len() >= 4`) in both rising and falling
    // directions.
    let xs_step = [0i64, 70, 210, 290, 500, 620, 900, 1100];
    let ys_step = [0i64, 90, 170, 340, 410, 600, 770, 950];
    let mut seed = 0x1234_5678_9abc_def0u64;
    for trial in 0..256 {
        let mut rects = Vec::new();
        for a in 0..xs_step.len() - 1 {
            for b in 0..ys_step.len() - 1 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let occupied = if trial < 64 {
                    (seed >> 62) != 0 // ~75% dense -> lots of holes
                } else {
                    (seed >> 63) != 0 // ~50% dense -> long corridors & bends
                };
                if occupied {
                    rects.push(rect(xs_step[a], ys_step[b], xs_step[a + 1], ys_step[b + 1]));
                }
            }
        }
        if rects.is_empty() {
            continue;
        }
        let expected = brute_force_visible_diagonals(&rects, 10_000.0, 100.0);
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &rects,
            10_000.0,
            100.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("7x7 meshed_raw");
        let mut actual: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, expected, "mismatch on 7x7 trial {trial}");
    }
}

/// Round-9 Finding 1 regression: a sparse corridor with thousands of eligible
/// sources and zero visible diagonals (both when a downstream portal makes all
/// targets geometrically unreachable and when targets lie strictly right of the
/// bottleneck while interior bars also carry left-side targets) must finish well
/// within the step budget.
#[test]
fn sparse_corridor_with_sources_and_bottleneck_does_not_exhaust_budget() {
    // 1. Exact 9,000-step corridor with a rising target at x = 100 behind
    // a portal x in [200, 300].
    let mut corridor = Vec::with_capacity(18_003);
    for k in 0..9_000i64 {
        corridor.push(rect(0, 200 * k, 300, 200 * k + 100));
        corridor.push(rect(-100, 200 * k + 100, 300, 200 * k + 200));
    }
    let y = 1_800_000i64;
    corridor.push(rect(200, y, 300, y + 100));
    corridor.push(rect(0, y + 100, 300, y + 200));
    corridor.push(rect(0, y + 200, 100, y + 300));

    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &corridor,
            100.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("corridor mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "corridor mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "corridor mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
    }

    // 2. Adversarial CorridorTree test: 4,000 corridor bars where every bar
    // carries a left-side NE-out target at x = -200, every step carries a
    // SW-out source at x = 0, and a target at x = 291 sits above a flush
    // [290, 300] chimney so `e.a0 < max_target_a` (290 < 291) passes on every
    // portal, yet zero of the 4,000 sources at x = 0 can see (291, top + 10_200).
    let build_stubbed = |steps: i64| -> Vec<Rect> {
        let mut rects = Vec::with_capacity((steps as usize) * 3 + 4);
        for k in 0..steps {
            rects.push(rect(-300, 200 * k, 300, 200 * k + 100));
            rects.push(rect(-300, 200 * k + 100, -200, 200 * k + 150));
            rects.push(rect(0, 200 * k + 100, 300, 200 * k + 200));
        }
        let top = 200 * steps;
        rects.push(rect(-300, top, 300, top + 100));
        rects.push(rect(290, top + 100, 300, top + 10_100));
        rects.push(rect(200, top + 10_100, 300, top + 10_200));
        rects.push(rect(200, top + 10_200, 291, top + 10_300));
        rects
    };
    // Exact parity against brute-force visibility on a small instance.
    let small_stubbed = build_stubbed(10);
    let expected_small = brute_force_visible_diagonals(&small_stubbed, 100_000.0, 100.0);
    let mut small_budget = DiagonalBudget::default();
    let small_raw = meshed_raw(
        &small_stubbed,
        100_000.0,
        100.0,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut small_budget,
    )
    .expect("small stubbed corridor");
    let mut actual_small: Vec<(i64, i64, i64, i64, bool)> = small_raw
        .diagonals
        .iter()
        .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
        .collect();
    actual_small.sort_unstable();
    assert_eq!(actual_small, expected_small);

    // Large 4,000-step instance: all 4,001 rising sources enter CorridorTree,
    // only `(290, top + 10_100) -> (291, top + 10_200)` is visible, and >75%
    // of the step budget remains.
    let big_stubbed = build_stubbed(4_000);
    let mut big_budget = DiagonalBudget::default();
    let big_raw = meshed_raw(
        &big_stubbed,
        100_000.0,
        100.0,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut big_budget,
    )
    .expect("4000-step stubbed corridor");
    let rising_diags: Vec<(i64, i64, i64, i64)> = big_raw
        .diagonals
        .iter()
        .filter(|d| d.rising)
        .map(|d| (d.x0, d.y0, d.x1, d.y1))
        .collect();
    let top = 200 * 4_000i64;
    assert_eq!(rising_diags, vec![(290, top + 10_100, 291, top + 10_200)]);
    assert!(
        big_budget.steps_left > MOST_DIAGONAL_STEPS * 3 / 4,
        "4000-step stubbed corridor spent too many steps: {} left",
        big_budget.steps_left
    );
}

/// Round-10 Finding 1 regression (left side): corridors with thousands of
/// sources feeding into hundreds of successive shadowed left-side blockers must
/// prune in polylog steps via `ShadowEnvelope` while staying exact against
/// brute-force visibility.
#[test]
fn left_shadowed_blocker_corridor_prunes_in_polylog_steps() {
    let build_left_shadowed = |n: i64, m: i64, unshadow_idx: Option<i64>| -> Vec<Rect> {
        let mut rects = Vec::with_capacity((2 * n + 4 * m + 1) as usize);
        for k in 0..n {
            rects.push(rect(0, 2 * k, 1, 2 * k + 1));
            rects.push(rect(-1, 2 * k + 1, 1, 2 * k + 2));
        }
        let right = 16 * m + 8;
        let mut y = 2_000_000_000i64;
        rects.push(rect(0, 2 * n, right, y));
        for k in 0..m {
            let l = 8 * m + 8 * k;
            let v = y + (3 * y + l - 1) / l;
            rects.push(rect(l, y, right, v));
            if unshadow_idx == Some(k) {
                // Push the target strictly past the tangent ray from `(l, y)`
                // (which crosses `v` near `l + 3`) while staying strictly
                // inside `right = 16 * m + 8`.
                let t_x = l + 8;
                rects.push(rect(l, v, t_x, v + 1));
                rects.push(rect(t_x + 1, v, right, v + 2));
            } else {
                rects.push(rect(l, v, l + 1, v + 1));
                rects.push(rect(l + 2, v, right, v + 2));
            }
            rects.push(rect(0, v + 2, right, v + 3));
            y = v + 3;
        }
        rects
    };

    // Exact oracle agreement on both fully-shadowed and 1-unshadowed small corridors.
    for unshadow in [None, Some(4)] {
        let small = build_left_shadowed(12, 8, unshadow);
        let expected = brute_force_visible_diagonals(&small, 1e12, f64::INFINITY);
        if unshadow.is_none() {
            assert!(expected.is_empty(), "expected 0 visible diagonals");
        } else {
            assert!(
                !expected.is_empty(),
                "expected unshadowed visible diagonals"
            );
        }
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &small,
            1e12,
            f64::INFINITY,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("small left-shadowed corridor");
        let got: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        assert_eq!(got, expected, "oracle mismatch for unshadow={unshadow:?}");
    }

    // Large Round-10 repro: 15,000 sources x 400 successive shadowed left
    // blockers. Without `ShadowEnvelope` this spent 85.4M steps and exhausted
    // `MOST_DIAGONAL_STEPS`; with `ShadowEnvelope` it finishes with >75% left.
    let large_left = build_left_shadowed(15_000, 400, None);
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &large_left,
            1e12,
            f64::INFINITY,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("corridor(15_000, 400) failed in {mode:?}: {e:?}"));
        assert!(raw.diagonals.is_empty(), "mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 3 / 4,
            "corridor(15_000, 400) spent too many steps in {mode:?}: {} left",
            budget.steps_left
        );
    }
}

/// Round-10 Finding 1 regression (right side): symmetric right-target
/// shadowed-blocker corridor exercises `right_wall_hull`, `own_right_shadow`,
/// and `parent_right_shadow`.
#[test]
fn right_shadowed_blocker_corridor_prunes_in_polylog_steps() {
    let build_right_shadowed = |n: i64, m: i64, unshadow_idx: Option<i64>| -> Vec<Rect> {
        let mut rects = Vec::with_capacity((2 * n + 4 * m + 1) as usize);
        for k in 0..n {
            rects.push(rect(0, 2 * k, 1, 2 * k + 1));
            rects.push(rect(-1, 2 * k + 1, 1, 2 * k + 2));
        }
        let r0 = 8 * m;
        let mut y = 2_000_000_000i64;
        rects.push(rect(0, 2 * n, r0, y));
        for k in 0..m {
            let r = r0 + 5 * k;
            let v = y + (2 * y) / r;
            let y_next = y + (12 * y) / r;
            rects.push(rect(0, y, r, v));
            if unshadow_idx == Some(k) {
                // Step inward by 1 at `v` to create a visible right `NE-out`
                // target at `(r - 1, v)` clearing `(r, v)` and all earlier walls.
                rects.push(rect(0, v, r - 1, v + 2));
            } else {
                // Place the `NE-out` target at `(r + 4, v + 1)`: clears earlier
                // `ray(r_{k-1}, v_{k-1})` yet is strictly shadowed by `(r, v)`.
                rects.push(rect(0, v, r + 5, v + 1));
                rects.push(rect(0, v + 1, r + 4, v + 2));
            }
            rects.push(rect(0, v + 2, r + 5, y_next));
            y = y_next;
        }
        rects
    };

    for unshadow in [None, Some(3)] {
        let small_r = build_right_shadowed(10, 8, unshadow);
        let expected = brute_force_visible_diagonals(&small_r, 1e12, f64::INFINITY);
        if unshadow.is_none() {
            assert!(expected.is_empty(), "expected 0 right-shadowed diagonals");
        } else {
            assert!(!expected.is_empty(), "expected unshadowed right diagonals");
        }
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &small_r,
            1e12,
            f64::INFINITY,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("small right-shadowed corridor");
        let got: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        assert_eq!(
            got, expected,
            "right-shadowed mismatch unshadow={unshadow:?}"
        );
    }

    let large_right = build_right_shadowed(8_000, 250, None);
    let mut right_budget = DiagonalBudget::default();
    let raw_right = meshed_raw(
        &large_right,
        1e12,
        f64::INFINITY,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut right_budget,
    )
    .expect("large right-shadowed corridor");
    assert!(raw_right.diagonals.is_empty());
    assert!(
        right_budget.steps_left > MOST_DIAGONAL_STEPS * 3 / 4,
        "large right-shadowed corridor spent too many steps: {} left",
        right_budget.steps_left
    );
}

/// Round-10 Finding 1 regression (Case-A/Case-B nested trap): each block pairs
/// a locally-unshadowed low-ray target (defeated only by an earlier subtree's
/// `parent_left_shadow`) with a rising left wall and shadowed high-ray target.
#[test]
fn nested_case_a_b_blocker_trap_prunes_in_polylog_steps() {
    let build_nested_trap = |n: i64, m: i64| -> Vec<Rect> {
        let mut rects = Vec::with_capacity((2 * n + 7 * m + 4) as usize);
        for k in 0..n {
            rects.push(rect(0, 2 * k, 1, 2 * k + 1));
            rects.push(rect(-1, 2 * k + 1, 1, 2 * k + 2));
        }
        let right = 16 * m + 64;
        let mut y = 2_000_000_000i64;
        rects.push(rect(0, 2 * n, right, y));
        // Initial portal raising `min_ray` above the low-ray junk targets.
        let l_init = 4 * m;
        rects.push(rect(l_init, y, right, y + 10));
        rects.push(rect(0, y + 10, right, y + 11));
        y += 11;
        for k in 0..m {
            // Locally-unshadowed low-ray target at `x = 2` (clears `l = 0`, fails `l_init`).
            rects.push(rect(0, y, 2, y + 1));
            rects.push(rect(3, y, right, y + 2));
            rects.push(rect(0, y + 2, right, y + 3));
            y += 3;
            // Rising blocker `l` shadowing a high-ray target at `l + 1`.
            let l = 8 * m + 8 * k;
            let v = y + (3 * y + l - 1) / l;
            rects.push(rect(l, y, right, v));
            rects.push(rect(l, v, l + 1, v + 1));
            rects.push(rect(l + 2, v, right, v + 2));
            rects.push(rect(0, v + 2, right, v + 3));
            y = v + 3;
        }
        rects
    };

    let small_trap = build_nested_trap(8, 10);
    let expected_trap = brute_force_visible_diagonals(&small_trap, 1e12, f64::INFINITY);
    assert!(expected_trap.is_empty());
    let mut small_trap_budget = DiagonalBudget::default();
    let raw_small_trap = meshed_raw(
        &small_trap,
        1e12,
        f64::INFINITY,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut small_trap_budget,
    )
    .expect("small nested trap");
    assert!(raw_small_trap.diagonals.is_empty());

    let large_trap = build_nested_trap(6_000, 200);
    let mut trap_budget = DiagonalBudget::default();
    let raw_trap = meshed_raw(
        &large_trap,
        1e12,
        f64::INFINITY,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut trap_budget,
    )
    .expect("large nested Case-A/B trap");
    assert!(raw_trap.diagonals.is_empty());
    assert!(
        trap_budget.steps_left > MOST_DIAGONAL_STEPS * 3 / 4,
        "nested Case-A/B trap spent too many steps: {} left",
        trap_budget.steps_left
    );
}
