// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::mesh::{
    DiagonalBudget, LayerSections, LazyRectTree, MOST_CELLS, MOST_DIAGONAL_STEPS, RawMesh, Span,
    brute_force_visible_diagonals, meshed, meshed_raw,
};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// Verifies that incremental `canonical_union_strips` matches a brute-force 2D
/// exact-union grid oracle and produces pairwise-disjoint, maximally merged
/// horizontal strips across 200 randomized overlapping, abutting, and nested
/// rectangle configurations.
#[test]
fn canonical_union_strips_matches_grid_oracle_on_random_and_abutting_layouts() {
    let mut seed = 0x5eed_cafe_1234_5678u64;
    let mut next_u64 = || -> u64 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed
    };

    for case in 0..200 {
        let count = 1 + (next_u64() % 24) as usize;
        let mut rects = Vec::with_capacity(count);
        for _ in 0..count {
            let x0 = (next_u64() % 10) as i64;
            let x1 = x0 + 1 + (next_u64() % 6) as i64;
            let y0 = (next_u64() % 10) as i64;
            let y1 = y0 + 1 + (next_u64() % 6) as i64;
            rects.push(rect(x0, y0, x1, y1));
        }
        // Add an abutting stacked pair and a buried rect to stress equal-y
        // `+1`/`-1` cancellation and zero-flip updates.
        if case % 2 == 0 {
            rects.push(rect(0, 2, 12, 5));
            rects.push(rect(0, 5, 12, 8));
            rects.push(rect(1, 3, 11, 7));
        }

        let mut budget = DiagonalBudget::default();
        let strips = canonical_union_strips(&rects, &mut budget).expect("canonical strips");

        // Build brute-force occupancy over `[0..16) x [0..16)`.
        let mut expected = [[false; 16]; 16];
        for r in &rects {
            for x in r.x0..r.x1 {
                for y in r.y0..r.y1 {
                    expected[x as usize][y as usize] = true;
                }
            }
        }
        let mut covered = [[0usize; 16]; 16];
        for s in &strips {
            assert!(
                s.x0 < s.x1 && s.y0 < s.y1,
                "case {case}: non-positive {s:?}"
            );
            for x in s.x0..s.x1 {
                for y in s.y0..s.y1 {
                    covered[x as usize][y as usize] += 1;
                }
            }
        }
        for x in 0..16 {
            for y in 0..16 {
                let want = usize::from(expected[x][y]);
                assert_eq!(
                    covered[x][y], want,
                    "case {case}: occupancy mismatch at ({x}, {y}); strips={strips:?}"
                );
            }
        }
        // Verify maximality: no two strips can merge horizontally or vertically.
        for i in 0..strips.len() {
            for j in (i + 1)..strips.len() {
                let (a, b) = (strips[i], strips[j]);
                assert!(
                    !(a.y0 == b.y0 && a.y1 == b.y1 && (a.x1 == b.x0 || b.x1 == a.x0)),
                    "case {case}: horizontally mergeable {a:?} and {b:?}"
                );
                assert!(
                    !(a.x0 == b.x0 && a.x1 == b.x1 && (a.y1 == b.y0 || b.y1 == a.y0)),
                    "case {case}: vertically mergeable {a:?} and {b:?}"
                );
            }
        }
    }
}

/// Finding 5 regression: exact integer endpoints preserve diagonal width past
/// `2^53` nm where f64 rounding shifts `(b + 1, 6) -> (b + 8, 0)` from
/// `sqrt(85)` nm to `10` nm.
#[test]
fn diagonal_exact_integer_endpoints_past_2_to_53() {
    let b: i64 = 1i64 << 53;
    let piece = [
        rect(b - 1000, -100, b + 8, 6),
        rect(b + 1, 0, b + 1000, 100),
    ];
    let mesh = meshed(&piece, 100.0, 3.0, &[], MOST_CELLS).expect("meshed");
    let diags: Vec<Span> = mesh
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(
        diags,
        vec![Span::Diagonal {
            x0: b + 1,
            y0: 6,
            x1: b + 8,
            y1: 0,
        }]
    );
    assert!(
        (diags[0].length() - 85_f64.sqrt()).abs() < 1e-12,
        "expected sqrt(85), got {}",
        diags[0].length()
    );
}

/// Round-8 Finding 3 regression: a fully buried rectangle whose edge rounds
/// onto the same `f64` mesh line past `2^53` nm must not alter diagonal
/// endpoints or reported diagonal width.
#[test]
fn buried_edge_past_2_to_53_does_not_change_diagonal_width() {
    let b: i64 = 1_i64 << 53;
    let base = [rect(b, 0, b + 8, 8), rect(b + 4, 4, b + 12, 12)];
    let with_buried = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 12, 12),
        rect(b, 1, b + 3, 2),
    ];
    let with_buried_in_ne = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 12, 12),
        rect(b + 5, 4, b + 8, 12),
    ];
    let diag_spans = |rects: &[Rect], cuts: &[Rect]| -> Vec<Span> {
        let m = meshed(rects, 100.0, f64::INFINITY, cuts, MOST_CELLS).expect("meshed");
        m.sections
            .iter()
            .map(|s| s.span)
            .filter(|s| matches!(s, Span::Diagonal { .. }))
            .collect()
    };
    let expected = vec![Span::Diagonal {
        x0: b + 4,
        y0: 8,
        x1: b + 8,
        y1: 4,
    }];
    let base_diags = diag_spans(&base, &[]);
    let buried_diags = diag_spans(&with_buried, &[]);
    let ne_buried_diags = diag_spans(&with_buried_in_ne, &[]);
    let cut_collided_diags = diag_spans(&base, &[rect(b, 1, b + 3, 2)]);
    assert_eq!(base_diags, expected);
    assert_eq!(buried_diags, expected);
    assert_eq!(ne_buried_diags, expected);
    assert_eq!(cut_collided_diags, expected);
    assert_eq!(
        buried_diags[0].length().to_bits(),
        base_diags[0].length().to_bits()
    );
}

/// Round-9 Finding 2A regression: past `2^53` nm, exact ray `(b+1, 0) -> (b+8, 2)`
/// crosses `y = 1` strictly inside the metal even though `(b+1) as f64 == b`
/// hits the corner `(b+4, 1)`.
#[test]
fn exact_i64_hidden_visible_diagonal_past_2_to_53() {
    let b: i64 = 1_i64 << 53;
    let hidden_visible = [
        rect(b + 1, -1, b + 12, 0),
        rect(b - 4, 0, b + 12, 1),
        rect(b + 4, 1, b + 12, 2),
        rect(b + 4, 2, b + 8, 3),
    ];
    let expected_hidden = vec![(b + 1, 0, b + 8, 2, true)];
    assert_eq!(
        brute_force_visible_diagonals(&hidden_visible, 100.0, f64::INFINITY),
        expected_hidden
    );
    let mut budget = DiagonalBudget::default();
    let raw_hidden = meshed_raw(
        &hidden_visible,
        100.0,
        f64::INFINITY,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut budget,
    )
    .expect("hidden_visible meshed_raw");
    let got_hidden: Vec<(i64, i64, i64, i64, bool)> = raw_hidden
        .diagonals
        .iter()
        .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
        .collect();
    assert_eq!(got_hidden, expected_hidden);
    // Finalizing with KeepAllDiagonals (as poly does) emits the exact diagonal;
    // adding a cut in the dead-end overhang also keeps it under CurrentDensity.
    let finalized_keep = raw_hidden
        .finalize_diagonals(
            "poly",
            "a",
            0,
            &mut |k| k,
            &[],
            &mut LazyRectTree::empty(),
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("hidden keep_all finalize");
    assert!(finalized_keep.iter().any(|d| {
        d.run.span
            == Span::Diagonal {
                x0: b + 1,
                y0: 0,
                x1: b + 8,
                y1: 2,
            }
    }));
    // Putting two vertically stacked cuts across the 8 nm horizontal neck
    // (`b+4..b+8, 1..2` on the low side and `b+4..b+8, 0..1` on the high side)
    // invalidates every orthogonal KCL bound so CurrentDensity also keeps the
    // narrower 7.28 nm diagonal `(b+1, 0) -> (b+8, 2)`.
    let finalized_with_cut = meshed(
        &hidden_visible,
        100.0,
        f64::INFINITY,
        &[rect(b + 4, 1, b + 8, 2), rect(b + 4, 0, b + 8, 1)],
        MOST_CELLS,
    )
    .expect("hidden with cuts meshed");
    assert!(finalized_with_cut.sections.iter().any(|s| {
        s.span
            == Span::Diagonal {
                x0: b + 1,
                y0: 0,
                x1: b + 8,
                y1: 2,
            }
    }));
}

/// Round-9 Finding 2B regression: exact ray `(b+3, 0) -> (b+14, 4)` crosses
/// `y = 1` outside the metal and must not be emitted even though `f64` rounding
/// shifts `(b+3)` to `b+4`.
#[test]
fn exact_i64_rejects_spurious_outside_diagonal_past_2_to_53() {
    let b: i64 = 1_i64 << 53;
    let spurious_outside = [
        rect(b + 3, -1, b + 18, 0),
        rect(b - 4, 0, b + 18, 1),
        rect(b + 6, 1, b + 18, 4),
        rect(b + 6, 4, b + 14, 5),
    ];
    assert!(brute_force_visible_diagonals(&spurious_outside, 100.0, f64::INFINITY).is_empty());
    let mut budget = DiagonalBudget::default();
    let raw_spurious = meshed_raw(
        &spurious_outside,
        100.0,
        f64::INFINITY,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut budget,
    )
    .expect("spurious_outside meshed_raw");
    assert!(
        raw_spurious.diagonals.is_empty(),
        "spurious outside-metal diagonal emitted: {:?}",
        raw_spurious
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1))
            .collect::<Vec<_>>()
    );
}

/// Round-9 Finding 3 regression: splitting `(b+4, 4, b+12, 12)` across a
/// sub-ULP seam preserves the exact integer union and diagonal width.
#[test]
fn exact_i64_split_rectangle_invariance_past_2_to_53() {
    let b: i64 = 1_i64 << 53;
    let unsplit = [rect(b, 0, b + 8, 8), rect(b + 4, 4, b + 12, 12)];
    let split_rects = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 5, 12),
        rect(b + 5, 4, b + 12, 12),
    ];
    let expected_span = vec![Span::Diagonal {
        x0: b + 4,
        y0: 8,
        x1: b + 8,
        y1: 4,
    }];
    let to_spans = |raw: &RawMesh| -> Vec<Span> {
        raw.diagonals
            .iter()
            .map(|d| Span::Diagonal {
                x0: d.x0,
                y0: d.y0,
                x1: d.x1,
                y1: d.y1,
            })
            .collect()
    };
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut b1 = DiagonalBudget::default();
        let r1 = meshed_raw(
            &unsplit,
            100.0,
            f64::INFINITY,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut b1,
        )
        .expect("unsplit");
        let mut b2 = DiagonalBudget::default();
        let r2 = meshed_raw(
            &split_rects,
            100.0,
            f64::INFINITY,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut b2,
        )
        .expect("split");
        assert_eq!(to_spans(&r1), expected_span, "unsplit mode {mode:?}");
        assert_eq!(to_spans(&r2), expected_span, "split mode {mode:?}");
    }
    let finalized_split =
        meshed(&split_rects, 100.0, f64::INFINITY, &[], MOST_CELLS).expect("split meshed");
    let diag_spans: Vec<Span> = finalized_split
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(diag_spans, expected_span);
    assert_eq!(diag_spans[0].length().to_bits(), 32.0_f64.sqrt().to_bits());
}

/// Sparse exact-i64 grid past `2^53` (`grid_cells > MOST_PREFIX_ENTRIES = 1M`)
/// exercises `ExactGrid::Sparse` without dense `O(enx * eny)` allocation or scan.
#[test]
fn exact_i64_sparse_grid_past_2_to_53_avoids_dense_scan() {
    let b: i64 = 1_i64 << 53;
    let sbase = b + 1;
    let mut sparse_hi = Vec::with_capacity(1_102);
    sparse_hi.push(rect(sbase, 0, sbase + 120_200, 100));
    sparse_hi.push(rect(sbase, 100, sbase + 100, 120_200));
    for k in 1..=550i64 {
        let t = 200 * k;
        sparse_hi.push(rect(sbase + t, 100, sbase + t + 100, 200));
        sparse_hi.push(rect(sbase + 100, t, sbase + 200, t + 100));
    }
    let mut sparse_budget = DiagonalBudget::default();
    let sparse_raw = meshed_raw(
        &sparse_hi,
        100.0,
        3.0,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut sparse_budget,
    )
    .expect("sparse exact-i64 grid past 2^53");
    assert!(sparse_raw.diagonals.is_empty());
    assert!(
        sparse_budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
        "sparse exact-i64 spent too many steps: {} left",
        sparse_budget.steps_left
    );
}

/// Round-10 Finding 2 regression: past `2^53` nm, splitting a rectangle on an
/// inexact `f64` seam or adding a buried rectangle produces the exact same mesh
/// and diagonal even at finite `aspect = 3.0`, and a visible diagonal whose
/// endpoints collapse to one `f64` raises `Overflow` rather than a misleading
/// `Electromigration` error.
#[test]
fn inexact_split_buried_and_collapsed_diagonal_past_2_to_53() {
    let b: i64 = 1_i64 << 53;
    let base_x = [rect(b, 0, b + 8, 8), rect(b + 4, 4, b + 12, 12)];
    let split_x = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 5, 12),
        rect(b + 5, 4, b + 12, 12),
    ];
    let buried_x = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 12, 12),
        rect(b, 1, b + 3, 2),
    ];
    let base_y = [rect(0, b, 8, b + 8), rect(4, b + 4, 12, b + 12)];
    let split_y = [
        rect(0, b, 8, b + 8),
        rect(4, b + 4, 12, b + 5),
        rect(4, b + 5, 12, b + 12),
    ];

    for aspect in [3.0, f64::INFINITY] {
        let m_base = meshed(&base_x, 100.0, aspect, &[], MOST_CELLS).expect("base_x");
        let m_split = meshed(&split_x, 100.0, aspect, &[], MOST_CELLS).expect("split_x");
        let m_buried = meshed(&buried_x, 100.0, aspect, &[], MOST_CELLS).expect("buried_x");
        assert_eq!(m_split.xs, m_base.xs, "split_x xs aspect={aspect}");
        assert_eq!(m_split.ys, m_base.ys, "split_x ys aspect={aspect}");
        assert_eq!(m_split.cells, m_base.cells, "split_x cells aspect={aspect}");
        assert_eq!(
            m_split.sections, m_base.sections,
            "split_x sections aspect={aspect}"
        );
        assert_eq!(m_buried.xs, m_base.xs, "buried_x xs aspect={aspect}");
        assert_eq!(m_buried.ys, m_base.ys, "buried_x ys aspect={aspect}");
        assert_eq!(
            m_buried.cells, m_base.cells,
            "buried_x cells aspect={aspect}"
        );
        assert_eq!(
            m_buried.sections, m_base.sections,
            "buried_x sections aspect={aspect}"
        );
        let diags: Vec<Span> = m_split
            .sections
            .iter()
            .map(|s| s.span)
            .filter(|s| matches!(s, Span::Diagonal { .. }))
            .collect();
        assert_eq!(
            diags,
            vec![Span::Diagonal {
                x0: b + 4,
                y0: 8,
                x1: b + 8,
                y1: 4,
            }]
        );
        assert_eq!(diags[0].length().to_bits(), 32.0_f64.sqrt().to_bits());

        let my_base = meshed(&base_y, 100.0, aspect, &[], MOST_CELLS).expect("base_y");
        let my_split = meshed(&split_y, 100.0, aspect, &[], MOST_CELLS).expect("split_y");
        assert_eq!(my_split.xs, my_base.xs, "split_y xs aspect={aspect}");
        assert_eq!(my_split.ys, my_base.ys, "split_y ys aspect={aspect}");
        assert_eq!(
            my_split.sections, my_base.sections,
            "split_y sections aspect={aspect}"
        );
    }

    // 1x1 nm overlap at 2^53 nm: exact diagonal `(b, 8) -> (b+1, 7)` collapses
    // onto one float x-coordinate and must raise `Overflow` in both modes and
    // at both finite and infinite aspect (never `Electromigration`).
    let collapsed = [rect(b - 8, 0, b + 1, 8), rect(b, 7, b + 8, 15)];
    for aspect in [3.0, f64::INFINITY] {
        for mode in [
            LayerSections::CurrentDensity(1.0),
            LayerSections::KeepAllDiagonals,
        ] {
            let mut budget = DiagonalBudget::default();
            let err = meshed_raw(
                &collapsed,
                100.0,
                aspect,
                &[],
                &mut LazyRectTree::empty(),
                MOST_CELLS,
                mode,
                &mut budget,
            );
            assert!(
                matches!(err, Err(Raised::Overflow(_))),
                "expected Overflow for collapsed diagonal (aspect={aspect}, mode={mode:?}), got {:?}",
                err.err()
            );
        }
    }
}

/// Round-11 Finding 1 regression: when a concave corner's rounded coordinate
/// collapses onto an outer mesh boundary (`ip == 0`, `xs[iq] == xs[columns]`,
/// `j_lo == 0`, `ys[j_hi] == ys[rows]`) or loses an occupied neighbor block in
/// `f64`, exact discovery must raise `Raised::Overflow` rather than panicking
/// on `diag.ip - 1` during poly boundary averaging.
#[test]
fn rounded_boundary_concave_corner_raises_overflow_not_panic() {
    let b: i64 = 1_i64 << 54;
    let cases: [(&str, Vec<Rect>); 5] = [
        // Exact repro: left endpoint rounds onto mesh index 0 (`ip == 0`).
        (
            "west boundary collapse",
            vec![rect(b - 1, 0, b + 8, 8), rect(b, 4, b + 12, 12)],
        ),
        // Mirrored east boundary collapse (`xs[iq] == xs[columns]`).
        (
            "east boundary collapse",
            vec![rect(b - 12, 0, b, 8), rect(b - 8, 4, b + 1, 12)],
        ),
        // South boundary collapse (`j_lo == 0`).
        (
            "south boundary collapse",
            vec![rect(0, b - 1, 8, b + 8), rect(4, b, 12, b + 12)],
        ),
        // North boundary collapse (`ys[j_hi] == ys[rows]`).
        (
            "north boundary collapse",
            vec![rect(0, b - 12, 8, b), rect(4, b - 8, 12, b + 1)],
        ),
        // Non-boundary west foot with sub-ULP collapsed arm `[b - 1, b]`:
        // `ip == 1 > 0` but occupied west neighbor `(ip - 1, jp - 1)` is lost.
        (
            "lost west neighbor",
            vec![
                rect(b - 10, 0, b - 1, 2),
                rect(b - 1, 0, b + 8, 8),
                rect(b, 4, b + 12, 12),
            ],
        ),
    ];
    for (name, rects) in cases {
        for mode in [
            LayerSections::KeepAllDiagonals,
            LayerSections::CurrentDensity(1.0),
        ] {
            let mut budget = DiagonalBudget::default();
            let err = meshed_raw(
                &rects,
                2.0,
                f64::INFINITY,
                &[],
                &mut LazyRectTree::empty(),
                MOST_CELLS,
                mode,
                &mut budget,
            );
            assert!(
                matches!(err, Err(Raised::Overflow(_))),
                "{name} ({mode:?}): expected Overflow, got {:?}",
                err.err()
            );
        }
    }
}

/// Round-11 Finding 3 regression: 400 nested rectangles past `2^53` nm whose
/// union is a single rectangle must canonicalize in `O(N log N)` via the
/// coverage sweep without repeatedly filling covered grid cells or exhausting
/// the diagonal budget, whether sections are disabled or enabled.
#[test]
fn nested_redundant_rectangles_past_2_to_53_do_not_exhaust_budget() {
    let b: i64 = 1_i64 << 53;
    let nested: Vec<Rect> = (0..400i64)
        .map(|k| rect(b + k, k, b + 800 - k, 800 - k))
        .collect();

    for mode in [
        LayerSections::None,
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = meshed_raw(
            &nested,
            1000.0,
            3.0,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("400 nested rects failed in {mode:?}: {e:?}"));
        assert_eq!(raw.mesh.cells.len(), 1, "mode {mode:?}");
        assert!(raw.diagonals.is_empty(), "mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 99 / 100,
            "400 nested rects spent too many steps in {mode:?}: {} left",
            budget.steps_left
        );
    }

    // 400 nested rectangles inside the lower arm of a corner overlap still
    // canonicalize cleanly and measure the exact diagonal `(b+400, 800)->(b+800, 400)`.
    let mut nested_corner = nested;
    nested_corner.push(rect(b + 400, 400, b + 1200, 1200));
    let mut corner_budget = DiagonalBudget::default();
    let raw_corner = meshed_raw(
        &nested_corner,
        1000.0,
        3.0,
        &[],
        &mut LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut corner_budget,
    )
    .expect("nested corner");
    assert_eq!(raw_corner.diagonals.len(), 1);
    let d = &raw_corner.diagonals[0];
    assert_eq!((d.x0, d.y0, d.x1, d.y1), (b + 400, 800, b + 800, 400));
    assert!(
        corner_budget.steps_left > MOST_DIAGONAL_STEPS * 99 / 100,
        "nested corner spent too many steps: {} left",
        corner_budget.steps_left
    );
}

/// Round-12 Finding 1 regression: a connected comb with 3,800 persistent teeth
/// past `2^53` nm plus 3,000 buried rectangles inside one tooth at distinct
/// heights must canonicalize incrementally in `O((N + S) log N)` without
/// rescanning unchanged runs, matching the bare comb in all three section modes.
#[test]
fn comb_with_many_buried_rects_past_2_to_53_stays_o_n_log_n() {
    let b: i64 = 1_i64 << 53;
    let teeth = 3_800i64;
    let tooth_h = 10_000i64;
    // Spine across all 3,800 teeth at y in [0, 4] plus teeth of width 4 nm on
    // 8 nm pitch (`x in [b + 8*t, b + 8*t + 4], y in [4, 10_004]`), all exact
    // in `f64` at `2^53` nm so the bare comb meshes into `3 * 3800 - 1 = 11_399`
    // cells at large `size` and infinite aspect.
    let mut bare_comb = Vec::with_capacity(teeth as usize + 1);
    bare_comb.push(rect(b, 0, b + 8 * teeth - 4, 4));
    for t in 0..teeth {
        bare_comb.push(rect(b + 8 * t, 4, b + 8 * t + 4, 4 + tooth_h));
    }

    let mut buried_comb = bare_comb.clone();
    for k in 0..3_000i64 {
        let y0 = 10 + 3 * k;
        buried_comb.push(rect(b + 1, y0, b + 3, y0 + 2));
    }

    for mode in [
        LayerSections::None,
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut bare_budget = DiagonalBudget::default();
        let bare_raw = meshed_raw(
            &bare_comb,
            100_000.0,
            f64::INFINITY,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut bare_budget,
        )
        .unwrap_or_else(|e| panic!("bare comb failed in {mode:?}: {e:?}"));
        assert_eq!(bare_raw.mesh.cells.len(), 11_399);

        let mut buried_budget = DiagonalBudget::default();
        let buried_raw = meshed_raw(
            &buried_comb,
            100_000.0,
            f64::INFINITY,
            &[],
            &mut LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut buried_budget,
        )
        .unwrap_or_else(|e| panic!("buried comb failed in {mode:?}: {e:?}"));
        assert_eq!(buried_raw.mesh.xs, bare_raw.mesh.xs, "mode {mode:?}");
        assert_eq!(buried_raw.mesh.ys, bare_raw.mesh.ys, "mode {mode:?}");
        assert_eq!(
            buried_raw.mesh.cells.len(),
            bare_raw.mesh.cells.len(),
            "mode {mode:?}"
        );
        assert_eq!(
            buried_raw.diagonals.len(),
            bare_raw.diagonals.len(),
            "mode {mode:?}"
        );
        assert!(
            buried_budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "3800-tooth comb + 3000 buried rects spent too many steps in {mode:?}: {} left",
            buried_budget.steps_left
        );
    }
}
