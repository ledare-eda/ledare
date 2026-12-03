// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::mesh::{LayerSections, MOST_CELLS, Run, meshed, meshed_raw};
use crate::tests::peak_of;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn diagonals_of(rects: &[Rect]) -> Vec<Span> {
    meshed(rects, 280.0, 3.0, &[], MOST_CELLS)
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
    // Falling diagonal across a 0.3 x 0.3 um corner overlap of 1.5 um wires.
    assert_eq!(
        diagonals_of(&[a, b]),
        vec![Span::Diagonal {
            x0: 9700,
            y0: 1500,
            x1: 10000,
            y1: 1200,
        }]
    );
    // Rising diagonal (SW-out to NE-out), whose cut uses both +1 and -1 faces.
    let rising_mesh = meshed(
        &[rect(0, 9700, 10000, 11200), rect(9700, 0, 11200, 10000)],
        280.0,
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
    // Overlaps wider than a wire, full-width L-bends, and corner-touching
    // shapes leave no narrow diagonal.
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
/// column (`dac_driver` vss regression), and three non-overlapping rectangles
/// forming a diagonal narrowing on the merged union.
#[test]
fn diagonal_stepped_overlap_buried_shape_and_staircase() {
    let a = rect(0, 0, 10000, 1500);
    let b = rect(9700, 1200, 11200, 11200);
    // A small third shape over the overlap widens the neck from 0.424 um to
    // 0.707 um, still narrower than the 1.5 um wires: all four opposing
    // concave-corner pairs across the stepped overlap are detected on the
    // merged union.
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
    // Filling the L-corner removes the opposing concave corner altogether.
    let full_l = [a, b, rect(9700, 0, 11200, 1500)];
    assert_eq!(diagonals_of(&full_l), Vec::new());
    // Exact geometry from the dac_driver vss bug report: a 0.28 x 0.90 um
    // buried shape inside a 0.50 x 2.50 um pin column plus a 0.38 x 0.62 um
    // parent landing pad. The merged union has no narrow diagonal at all.
    let buried = rect(-218580, 1050, -218300, 1950);
    let pad = rect(-218780, 505, -218400, 1125);
    let column = rect(-218580, 0, -218080, 2500);
    assert_eq!(diagonals_of(&[buried, pad, column]), Vec::new());
    // Three non-overlapping rectangles forming a diagonal narrowing (a 1.0 um
    // left wire, a 0.5 um middle bar, and a 1.0 um right wire offset by 0.8 um)
    // is caught on the merged union even though no two rectangles overlap.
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

/// A `+` crossing whose arms carry current (cuts on all four ends) keeps both
/// diagonals, while a cut-free `+` crossing and a comb rail with opposite-side
/// narrower dead-end teeth are soundly pruned by KCL.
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
    let cross_diags: Vec<Span> = meshed(&cross, 500.0, 2.0, &cross_cuts, MOST_CELLS)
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
    let mut comb = vec![rect(0, 0, 1000, 20000)];
    for k in 0..10 {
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

    // Axis overhang equal to native `f64::hypot` (1 nm wider than `portable_hypot`)
    // must NOT prune the diagonal.
    let kept_rects = [
        rect(-1_000_000_000_000_000, dy - native_hypot_len, dx, dy),
        rect(0, 0, dx + 6_000_000_000_000_000, dy + 6_000_000_000_000_000),
    ];
    let kept = meshed(&kept_rects, 1e17, 100.0, &[], MOST_CELLS).expect("meshed");
    let kept_diags: Vec<Span> = kept
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(kept_diags, vec![diag]);

    // Shrinking the west overhang by 1 nm to match `portable_hypot` allows pruning.
    let pruned_rects = [
        rect(-1_000_000_000_000_000, dy - reported_len, dx, dy),
        rect(0, 0, dx + 6_000_000_000_000_000, dy + 6_000_000_000_000_000),
    ];
    let pruned = meshed(&pruned_rects, 1e17, 100.0, &[], MOST_CELLS).expect("meshed");
    let pruned_diags: Vec<Span> = pruned
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(pruned_diags, Vec::new());
}

/// Round-8 Finding 2 regression: diagonal discovery must not allocate or
/// binary-search edge maps with zero remaining step budget.
#[test]
fn diagonal_discovery_respects_zero_step_budget() {
    let cuts: Vec<Rect> = (0..50_000i64)
        .map(|i| rect(2 * i, 0, 2 * i + 1, 1))
        .collect();
    // 1D strip (`y_edges.len() == 2`): returns immediately without building
    // either edge map or consuming steps.
    let mut zero_1d = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    let raw_1d = meshed_raw(
        &[rect(0, 0, 100_000, 1)],
        100_000.0,
        3.0,
        &cuts,
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut zero_1d,
    )
    .expect("1D strip with zero steps");
    assert!(raw_1d.diagonals.is_empty());
    assert_eq!(zero_1d.steps_left, 0);

    // 2D piece (`x_edges.len() >= 3` and `y_edges.len() >= 3`): `edge_grid`
    // must fail immediately with `steps_left == 0` before allocating edge maps.
    let mut zero_2d = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    let res_2d = meshed_raw(
        &[rect(0, 0, 100_000, 2)],
        100_000.0,
        3.0,
        &cuts,
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut zero_2d,
    );
    assert!(matches!(
        res_2d,
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));
}

/// Obstacle BVH construction and queries during discovery must charge
/// `steps_left`, and exhausting `steps_left` after collection must fail before
/// reserving item or node buffers.
#[test]
fn obstacle_bvh_charges_steps_and_refuses_before_allocating() {
    let prune = LayerSections::CurrentDensity(1.0);
    // Use an overlap whose orthogonal overhang satisfies `cutset_fits` so
    // `pair_certificates` queries `extra_obstacles`.
    let prunable_corner = [rect(0, 0, 1000, 300), rect(400, 100, 1200, 1200)];
    let mut bare_budget = DiagonalBudget::default();
    let _ = meshed_raw(
        &prunable_corner,
        200.0,
        2.0,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        prune,
        &mut bare_budget,
    )
    .expect("bare");
    let many_obstacles: Vec<[f64; 4]> = (0..128)
        .map(|k| {
            let x = (450 + k * 4) as f64;
            let y = (100 + k) as f64;
            [x, y, x + 2.0, y + 2.0]
        })
        .collect();
    let mut obstacle_budget = DiagonalBudget::default();
    let _ = meshed_raw(
        &prunable_corner,
        200.0,
        2.0,
        &[],
        &mut LazyRectTree::from_rects(many_obstacles),
        MOST_CELLS,
        prune,
        &mut obstacle_budget,
    )
    .expect("with obstacles");
    assert!(
        obstacle_budget.steps_left < bare_budget.steps_left,
        "obstacle BVH work must deduct from steps_left ({} vs {})",
        obstacle_budget.steps_left,
        bare_budget.steps_left
    );

    // Exhausting `steps_left` after collection (enough steps to collect items
    // but not to build the BVH) must fail BEFORE reserving item or node buffers.
    let big_count = 1usize << 20;
    let mut big_lazy = LazyRectTree::lazy(big_count, move || vec![[0.0, 0.0, 1.0, 1.0]; big_count]);
    let mut collection_only = DiagonalBudget {
        steps_left: big_count,
        ..DiagonalBudget::default()
    };
    let (res, held) = peak_of(|| big_lazy.any_touches(&[0.0, 0.0, 1.0, 1.0], &mut collection_only));
    assert!(matches!(res, Err(Raised::Memory(msg)) if msg.contains("steps")));
    assert!(
        held < 64 << 10,
        "lazy BVH reserved buffer before checking build budget: {held} bytes"
    );
}
