// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};

use geometry::Rect;

use crate::Raised;
use crate::mesh::{
    DiagonalBudget, LayerSections, MOST_CELLS, MeshSize, OrthoBudget, Run, Span, meshed,
    meshed_raw_for_test,
};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn diagonals_of(rects: &[Rect]) -> Vec<Span> {
    meshed(rects, MeshSize::int(280), 3.0, &[], MOST_CELLS)
        .expect("meshed")
        .sections
        .into_iter()
        .filter(|s| matches!(s.span, Span::Diagonal { .. }))
        .map(|s| s.span)
        .collect()
}

/// Falling and rising diagonal cross-sections across narrow corner overlaps,
/// plus wider overlaps, full-width L-bends, and corner-touching shapes that
/// leave no narrow diagonal.
#[test]
fn diagonal_falling_and_rising_corner_overlaps() {
    let a = rect(0, 0, 10000, 1500);
    let b = rect(9700, 1200, 11200, 11200);
    assert_eq!(
        diagonals_of(&[a, b]),
        vec![Span::Diagonal {
            x0: 9700,
            y0: 1500,
            x1: 10000,
            y1: 1200,
        }]
    );
    let rising_mesh = meshed(
        &[rect(0, 9700, 10000, 11200), rect(9700, 0, 11200, 10000)],
        MeshSize::int(280),
        3.0,
        &[],
        MOST_CELLS,
    )
    .expect("meshed");
    let rising_runs: Vec<&Run> = rising_mesh
        .sections
        .iter()
        .filter(|s| matches!(s.span, Span::Diagonal { .. }))
        .collect();
    assert_eq!(rising_runs.len(), 1);
    assert_eq!(
        rising_runs[0].span,
        Span::Diagonal {
            x0: 9700,
            y0: 9700,
            x1: 10000,
            y1: 10000,
        }
    );
    assert!(rising_runs[0].faces.iter().any(|&(_, s)| s == 1));
    assert!(rising_runs[0].faces.iter().any(|&(_, s)| s == -1));
    for other in [
        rect(8800, 300, 10300, 10300),
        rect(8500, 0, 10000, 10000),
        rect(9700, 1200, 10000, 11200),
        rect(10000, 1500, 11500, 11500),
    ] {
        assert_eq!(diagonals_of(&[a, other]), Vec::new(), "{other}");
    }
}

/// Stepped third-shape overlap, filled L-corner, buried shape under a pin
/// column, and three non-overlapping rectangles forming a diagonal narrowing
/// on the merged union.
#[test]
fn diagonal_stepped_overlap_buried_shape_and_staircase() {
    let a = rect(0, 0, 10000, 1500);
    let b = rect(9700, 1200, 11200, 11200);
    let partial = [a, b, rect(9500, 1000, 10200, 1700)];
    assert_eq!(
        diagonals_of(&partial),
        vec![
            Span::Diagonal {
                x0: 9500,
                y0: 1500,
                x1: 10000,
                y1: 1000,
            },
            Span::Diagonal {
                x0: 9500,
                y0: 1500,
                x1: 10200,
                y1: 1200,
            },
            Span::Diagonal {
                x0: 9700,
                y0: 1700,
                x1: 10000,
                y1: 1000,
            },
            Span::Diagonal {
                x0: 9700,
                y0: 1700,
                x1: 10200,
                y1: 1200,
            },
        ]
    );
    let full_l = [a, b, rect(9700, 0, 11200, 1500)];
    assert_eq!(diagonals_of(&full_l), Vec::new());
    let buried = rect(-218580, 1050, -218300, 1950);
    let pad = rect(-218780, 505, -218400, 1125);
    let column = rect(-218580, 0, -218080, 2500);
    assert_eq!(diagonals_of(&[buried, pad, column]), Vec::new());
    let staircase = [
        rect(-5000, 0, 0, 1000),
        rect(0, 0, 500, 1800),
        rect(500, 800, 5000, 1800),
    ];
    assert_eq!(
        diagonals_of(&staircase),
        vec![Span::Diagonal {
            x0: 0,
            y0: 1000,
            x1: 500,
            y1: 800,
        }]
    );
}

/// A `+` crossing whose arms carry current keeps both diagonals, while a
/// cut-free `+` crossing and a comb rail with opposite-side narrower dead-end
/// teeth are soundly pruned by KCL.
#[test]
fn diagonal_cross_junction_and_comb_pruning() {
    let cross = [rect(-5000, 0, 5000, 1000), rect(0, -5000, 2000, 5000)];
    assert_eq!(diagonals_of(&cross), Vec::new());
    let cross_cuts = [
        rect(-4900, 200, -4700, 800),
        rect(4700, 200, 4900, 800),
        rect(500, -4900, 1500, -4700),
        rect(500, 4700, 1500, 4900),
    ];
    let cross_diags: Vec<Span> = meshed(&cross, MeshSize::int(500), 2.0, &cross_cuts, MOST_CELLS)
        .unwrap()
        .sections
        .into_iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(
        cross_diags,
        vec![
            Span::Diagonal {
                x0: 0,
                y0: 0,
                x1: 2000,
                y1: 1000,
            },
            Span::Diagonal {
                x0: 0,
                y0: 1000,
                x1: 2000,
                y1: 0,
            },
        ]
    );
    // Dead-end comb whose opposite-side teeth lie within `MAX_PRUNE_ROOTS`:
    // all diagonals prune cleanly via `±∂_G(R)`.
    let mut comb = vec![rect(0, 0, 1000, 4000)];
    for k in 0..2 {
        comb.push(rect(-1000, k * 2000, 0, k * 2000 + 500));
        comb.push(rect(1000, k * 2000 + 1000, 2000, k * 2000 + 1500));
    }
    assert_eq!(diagonals_of(&comb), Vec::new());
}

/// Pruning certificates use `Span::Diagonal::length` (`portable_hypot`), matching
/// reported diagonal length bit for bit even where native `f64::hypot` rounds 1 ULP
/// higher (`5_014_049_949_260_864` vs `5_014_049_949_260_863` nm).
#[test]
fn pruning_uses_portable_hypot_length() {
    let dx: i64 = 4_345_284_283_225_751;
    let dy: i64 = 2_501_839_601_500_092;
    let reported_len: i64 = 5_014_049_949_260_863;
    let native_hypot_len: i64 = 5_014_049_949_260_864;
    let diag = Span::Diagonal {
        x0: 0,
        y0: dy,
        x1: dx,
        y1: 0,
    };
    assert_eq!(diag.length(), reported_len as f64);

    let kept_rects = [
        rect(-1_000_000_000_000_000, dy - native_hypot_len, dx, dy),
        rect(0, 0, dx + 6_000_000_000_000_000, dy + 6_000_000_000_000_000),
    ];
    let kept = meshed(
        &kept_rects,
        MeshSize::int(100_000_000_000_000_000),
        100.0,
        &[],
        MOST_CELLS,
    )
    .expect("meshed");
    let kept_diags: Vec<Span> = kept
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(kept_diags, vec![diag]);

    let pruned_rects = [
        rect(-1_000_000_000_000_000, dy - reported_len, dx, dy),
        rect(0, 0, dx + 6_000_000_000_000_000, dy + 6_000_000_000_000_000),
    ];
    let pruned = meshed(
        &pruned_rects,
        MeshSize::int(100_000_000_000_000_000),
        100.0,
        &[],
        MOST_CELLS,
    )
    .expect("meshed");
    let pruned_diags: Vec<Span> = pruned
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(pruned_diags, Vec::new());
}

/// Diagonal discovery refuses cleanly with zero remaining step budget before
/// building strip or corridor structures.
#[test]
fn diagonal_discovery_respects_zero_step_budget() {
    let mut zero_budget = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    let res = meshed_raw_for_test(
        &[rect(0, 0, 100_000, 2), rect(50_000, 1, 100_000, 4)],
        MeshSize::int(100_000),
        3.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut zero_budget,
    );
    assert!(matches!(
        res,
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));
}

/// Post-cut KCL diagonal pruning is isolated from `DiagonalBudget` (a pruned
/// diagonal consumes strictly fewer `DiagonalBudget` steps than an unpruned
/// diagonal because it never enters diagonal storage, while witness indexing
/// and coboundary certification never deduct from `DiagonalBudget`).
#[test]
fn kcl_pruning_is_isolated_from_diagonal_budget() {
    let prunable_corner = [rect(0, 0, 1000, 300), rect(400, 100, 1200, 1200)];
    let mut disc_budget = DiagonalBudget::default();
    let raw = meshed_raw_for_test(
        &prunable_corner,
        MeshSize::int(200),
        2.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::CurrentDensity(1.0),
        &mut disc_budget,
    )
    .expect("raw");
    assert_eq!(raw.diagonals.len(), 1);

    let empty_set = HashSet::new();
    let empty_pins = HashMap::new();
    let mut keep_budget = DiagonalBudget::default();
    let kept = raw
        .finalize_sections(
            "m1",
            "a",
            0,
            &mut |k| k,
            &empty_set,
            &empty_pins,
            &empty_set,
            LayerSections::KeepAllDiagonals,
            None,
            &mut OrthoBudget::default(),
            &mut keep_budget,
        )
        .expect("keep");
    assert_eq!(kept.diagonals.len(), 1);

    let mut prune_budget = DiagonalBudget::default();
    let pruned = raw
        .finalize_sections(
            "m1",
            "a",
            0,
            &mut |k| k,
            &empty_set,
            &empty_pins,
            &empty_set,
            LayerSections::CurrentDensity(1.0),
            None,
            &mut OrthoBudget::default(),
            &mut prune_budget,
        )
        .expect("prune");
    assert!(pruned.diagonals.is_empty());
    assert!(prune_budget.steps_left >= keep_budget.steps_left);
    assert_eq!(
        prune_budget.faces_left,
        DiagonalBudget::default().faces_left
    );
}
