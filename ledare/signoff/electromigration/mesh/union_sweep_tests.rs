// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};

use super::*;
use crate::mesh::{
    DiagonalBudget, LayerSections, MOST_CELLS, MOST_DIAGONAL_STEPS, MeshSize, OrthoBudget, RawMesh,
    Span, brute_force_visible_diagonals, meshed, meshed_raw_for_test,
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
        if case % 2 == 0 {
            rects.push(rect(0, 2, 12, 5));
            rects.push(rect(0, 5, 12, 8));
            rects.push(rect(1, 3, 11, 7));
        }

        let mut budget = DiagonalBudget::default();
        let strips = canonical_union_strips(&rects, &mut budget).expect("canonical strips");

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

/// Exact integer endpoints preserve diagonal width past `2^53` nm where f64
/// rounding shifts `(b + 1, 6) -> (b + 8, 0)` from `sqrt(85)` nm to `10` nm.
#[test]
fn diagonal_exact_integer_endpoints_past_2_to_53() {
    let b: i64 = 1i64 << 53;
    let piece = [
        rect(b - 1000, -100, b + 8, 6),
        rect(b + 1, 0, b + 1000, 100),
    ];
    let mut budget = DiagonalBudget::default();
    let union = build_piece_union(&piece, &mut budget).expect("piece union");
    let raw_diags = crate::mesh::discovery::find_diagonals_from_union(
        &union,
        LayerSections::KeepAllDiagonals,
        &mut budget,
    )
    .expect("discover");
    let diags: Vec<Span> = raw_diags
        .iter()
        .map(|d| Span::Diagonal {
            x0: d.x0,
            y0: d.y0,
            x1: d.x1,
            y1: d.y1,
        })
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
    // With representable even offsets at 2^53 nm (`b - 1000` and `b + 1002`),
    // the full mesher emits exact world-f64 cell edges and the exact diagonal.
    let even_piece = [
        rect(b - 1000, -100, b + 8, 6),
        rect(b + 1, 0, b + 1002, 100),
    ];
    let mesh = meshed(&even_piece, MeshSize::int(100), 3.0, &[], MOST_CELLS).expect("meshed");
    let mesh_diags: Vec<Span> = mesh
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(mesh_diags, diags);
}

/// A fully buried rectangle whose edge rounds onto the same `f64` coordinate
/// past `2^53` nm never alters diagonal endpoints or reported diagonal width.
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
        let m = meshed(rects, MeshSize::int(100), f64::INFINITY, cuts, MOST_CELLS).expect("meshed");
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
    let cut_collided_diags = diag_spans(&base, &[rect(b, 1, b + 4, 2)]);
    assert_eq!(base_diags, expected);
    assert_eq!(buried_diags, expected);
    assert_eq!(ne_buried_diags, expected);
    assert_eq!(cut_collided_diags, expected);
    assert_eq!(
        buried_diags[0].length().to_bits(),
        base_diags[0].length().to_bits()
    );
}

/// Past `2^53` nm, exact ray `(b+1, 0) -> (b+8, 2)` crosses `y = 1` strictly
/// inside the metal even though `(b+1) as f64 == b` hits `(b+4, 1)`.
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
    let raw_hidden = meshed_raw_for_test(
        &hidden_visible,
        MeshSize::int(100),
        f64::INFINITY,
        &[],
        &[],
        &[],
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
    let empty_set = HashSet::new();
    let empty_pins = HashMap::new();
    let finalized_keep = raw_hidden
        .finalize_sections(
            "poly",
            "a",
            0,
            &mut |k| k,
            &empty_set,
            &empty_pins,
            &empty_set,
            LayerSections::KeepAllDiagonals,
            Some(1.0),
            &mut OrthoBudget::default(),
            &mut budget,
        )
        .expect("hidden keep_all finalize");
    assert!(finalized_keep.diagonals.iter().any(|d| {
        d.run.span
            == Span::Diagonal {
                x0: b + 1,
                y0: 0,
                x1: b + 8,
                y1: 2,
            }
    }));
    let finalized_with_cut = meshed(
        &hidden_visible,
        MeshSize::int(100),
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

/// Exact ray `(b+3, 0) -> (b+14, 4)` crosses `y = 1` outside the metal and
/// must not be emitted even though `f64` rounding shifts `(b+3)` to `b+4`.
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
    let raw_spurious = meshed_raw_for_test(
        &spurious_outside,
        MeshSize::int(100),
        f64::INFINITY,
        &[],
        &[],
        &[],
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

/// Splitting `(b+4, 4, b+12, 12)` across a sub-ULP seam preserves the exact
/// integer union and diagonal width.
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
        let r1 = meshed_raw_for_test(
            &unsplit,
            MeshSize::int(100),
            f64::INFINITY,
            &[],
            &[],
            &[],
            MOST_CELLS,
            mode,
            &mut b1,
        )
        .expect("unsplit");
        let mut b2 = DiagonalBudget::default();
        let r2 = meshed_raw_for_test(
            &split_rects,
            MeshSize::int(100),
            f64::INFINITY,
            &[],
            &[],
            &[],
            MOST_CELLS,
            mode,
            &mut b2,
        )
        .expect("split");
        assert_eq!(to_spans(&r1), expected_span, "unsplit mode {mode:?}");
        assert_eq!(to_spans(&r2), expected_span, "split mode {mode:?}");
    }
    let finalized_split = meshed(
        &split_rects,
        MeshSize::int(100),
        f64::INFINITY,
        &[],
        MOST_CELLS,
    )
    .expect("split meshed");
    let diag_spans: Vec<Span> = finalized_split
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(diag_spans, expected_span);
    assert_eq!(diag_spans[0].length().to_bits(), 32.0_f64.sqrt().to_bits());
}

/// Sparse exact-i64 piece past `2^53` discovers diagonals directly on
/// `H_strips` without dense `O(enx * eny)` allocation or scan.
#[test]
fn exact_i64_sparse_grid_past_2_to_53_avoids_dense_scan() {
    let b: i64 = 1_i64 << 53;
    let sbase = b + 2;
    let mut sparse_hi = Vec::with_capacity(1_102);
    sparse_hi.push(rect(sbase, 0, sbase + 120_200, 100));
    sparse_hi.push(rect(sbase, 100, sbase + 100, 120_200));
    for k in 1..=550i64 {
        let t = 200 * k;
        sparse_hi.push(rect(sbase + t, 100, sbase + t + 100, 200));
        sparse_hi.push(rect(sbase + 100, t, sbase + 200, t + 100));
    }
    let mut sparse_budget = DiagonalBudget::default();
    let sparse_raw = meshed_raw_for_test(
        &sparse_hi,
        MeshSize::int(100),
        3.0,
        &[],
        &[],
        &[],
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

/// Past `2^53` nm, splitting a rectangle on an inexact `f64` seam or adding a
/// buried rectangle produces the exact same mesh and diagonal even at finite
/// `aspect = 3.0`, and a collapsed cell/diagonal raises `Overflow`.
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
        let m_base = meshed(&base_x, MeshSize::int(100), aspect, &[], MOST_CELLS).expect("base_x");
        let m_split =
            meshed(&split_x, MeshSize::int(100), aspect, &[], MOST_CELLS).expect("split_x");
        let m_buried =
            meshed(&buried_x, MeshSize::int(100), aspect, &[], MOST_CELLS).expect("buried_x");
        assert_eq!(m_split.cells, m_base.cells, "split_x cells aspect={aspect}");
        assert_eq!(
            m_split.sections, m_base.sections,
            "split_x sections aspect={aspect}"
        );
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

        let my_base = meshed(&base_y, MeshSize::int(100), aspect, &[], MOST_CELLS).expect("base_y");
        let my_split =
            meshed(&split_y, MeshSize::int(100), aspect, &[], MOST_CELLS).expect("split_y");
        assert_eq!(
            my_split.cells, my_base.cells,
            "split_y cells aspect={aspect}"
        );
        assert_eq!(
            my_split.sections, my_base.sections,
            "split_y sections aspect={aspect}"
        );
    }

    let collapsed = [rect(b - 8, 0, b + 1, 8), rect(b, 7, b + 8, 15)];
    for aspect in [3.0, f64::INFINITY] {
        // Standalone `meshed` refuses world-f64 cell-edge collapse with `Overflow`.
        let err = meshed(&collapsed, MeshSize::int(100), aspect, &[], MOST_CELLS);
        assert!(
            matches!(err, Err(Raised::Overflow(_))),
            "expected Overflow for standalone collapsed world cell (aspect={aspect}), got {:?}",
            err.err()
        );
        // Exact piece-local electrical raw meshing succeeds without world-f64 collapse.
        for mode in [
            LayerSections::CurrentDensity(1.0),
            LayerSections::KeepAllDiagonals,
        ] {
            let mut budget = DiagonalBudget::default();
            let raw = meshed_raw_for_test(
                &collapsed,
                MeshSize::int(100),
                aspect,
                &[],
                &[],
                &[],
                MOST_CELLS,
                mode,
                &mut budget,
            )
            .unwrap_or_else(|e| {
                panic!("raw exact mesh failed (aspect={aspect}, mode={mode:?}): {e:?}")
            });
            assert!(!raw.mesh.cells.is_empty());
        }
    }
}

/// Collapsed world-f64 cell edges near `2^54` nm raise `Raised::Overflow`
/// cleanly in standalone `meshed` and succeed cleanly in exact piece-local
/// electrical meshing without panicking.
#[test]
fn rounded_boundary_concave_corner_raises_overflow_not_panic() {
    let b: i64 = 1_i64 << 54;
    let cases: [(&str, Vec<Rect>); 5] = [
        (
            "west boundary collapse",
            vec![rect(b - 1, 0, b + 8, 8), rect(b, 4, b + 12, 12)],
        ),
        (
            "east boundary collapse",
            vec![rect(b - 12, 0, b, 8), rect(b - 8, 4, b + 1, 12)],
        ),
        (
            "south boundary collapse",
            vec![rect(0, b - 1, 8, b + 8), rect(4, b, 12, b + 12)],
        ),
        (
            "north boundary collapse",
            vec![rect(0, b - 12, 8, b), rect(4, b - 8, 12, b + 1)],
        ),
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
        let standalone = meshed(&rects, MeshSize::int(2), f64::INFINITY, &[], MOST_CELLS);
        assert!(
            matches!(standalone, Err(Raised::Overflow(_))),
            "{name}: expected Overflow in standalone meshed, got {:?}",
            standalone.err()
        );
        for mode in [
            LayerSections::KeepAllDiagonals,
            LayerSections::CurrentDensity(1.0),
        ] {
            let mut budget = DiagonalBudget::default();
            let raw = meshed_raw_for_test(
                &rects,
                MeshSize::int(2),
                f64::INFINITY,
                &[],
                &[],
                &[],
                MOST_CELLS,
                mode,
                &mut budget,
            )
            .unwrap_or_else(|e| panic!("{name} ({mode:?}): exact raw mesh failed: {e:?}"));
            assert!(!raw.mesh.cells.is_empty());
        }
    }
}

/// 400 nested rectangles past `2^53` nm whose union is a single rectangle
/// canonicalize in `O(N log N)` via the coverage sweep without exhausting the
/// diagonal budget in any section mode.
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
        let raw = meshed_raw_for_test(
            &nested,
            MeshSize::int(1000),
            3.0,
            &[],
            &[],
            &[],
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

    let mut nested_corner = nested;
    nested_corner.push(rect(b + 400, 400, b + 1200, 1200));
    let mut corner_budget = DiagonalBudget::default();
    let raw_corner = meshed_raw_for_test(
        &nested_corner,
        MeshSize::int(1000),
        3.0,
        &[],
        &[],
        &[],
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

/// A connected comb with 3,800 persistent teeth past `2^53` nm plus 3,000
/// buried rectangles inside one tooth canonicalizes incrementally in
/// `O((N + S) log N)`, matching the bare comb identically in all section modes.
#[test]
fn comb_with_many_buried_rects_past_2_to_53_stays_o_n_log_n() {
    let b: i64 = 1_i64 << 53;
    let teeth = 3_800i64;
    let tooth_h = 10_000i64;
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
        let bare_raw = meshed_raw_for_test(
            &bare_comb,
            MeshSize::int(100_000),
            f64::INFINITY,
            &[],
            &[],
            &[],
            MOST_CELLS,
            mode,
            &mut bare_budget,
        )
        .unwrap_or_else(|e| panic!("bare comb failed in {mode:?}: {e:?}"));
        assert_eq!(bare_raw.mesh.cells.len(), 11_399);

        let mut buried_budget = DiagonalBudget::default();
        let buried_raw = meshed_raw_for_test(
            &buried_comb,
            MeshSize::int(100_000),
            f64::INFINITY,
            &[],
            &[],
            &[],
            MOST_CELLS,
            mode,
            &mut buried_budget,
        )
        .unwrap_or_else(|e| panic!("buried comb failed in {mode:?}: {e:?}"));
        assert_eq!(buried_raw.mesh.cells, bare_raw.mesh.cells, "mode {mode:?}");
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

#[test]
fn union_sweep_charges_uncovered_runs_before_collecting_and_refuses_transpose_invariantly() {
    // 1. Staggered teeth bridged by a full-width span: uncovered runs are
    //    counted in `O(log N)` and charged before collecting or storing flipped
    //    intervals, while matching exact brute-force strips on full budget.
    let teeth_and_bridge = [
        rect(0, 0, 1, 3),
        rect(2, 0, 3, 3),
        rect(4, 0, 5, 3),
        rect(0, 1, 5, 2),
    ];
    let mut b_tight = DiagonalBudget {
        steps_left: 127,
        ..DiagonalBudget::default()
    };
    assert!(
        matches!(
            canonical_union_strips(&teeth_and_bridge, &mut b_tight),
            Err(Raised::Memory(_))
        ),
        "tight budget 127 must refuse before collecting bridged gaps"
    );
    let mut b_full = DiagonalBudget::default();
    let strips = canonical_union_strips(&teeth_and_bridge, &mut b_full).expect("full bridge");
    assert_eq!(
        strips,
        vec![
            rect(0, 0, 1, 1),
            rect(2, 0, 3, 1),
            rect(4, 0, 5, 1),
            rect(0, 1, 5, 2),
            rect(0, 2, 1, 3),
            rect(2, 2, 3, 3),
            rect(4, 2, 5, 3),
        ]
    );

    // 2. Single-rectangle tight budgets must never spend more than `1x` caller
    //    budget, never reserve the event vector before charging endpoint
    //    lookups, and refuse before boundary-edge construction once both
    //    sweeps exhaust a 40-step caller budget.
    let unit = [rect(0, 0, 10, 10)];
    for cap in [0usize, 4, 20, 40] {
        let mut b = DiagonalBudget {
            steps_left: cap,
            ..DiagonalBudget::default()
        };
        assert!(matches!(
            build_piece_union(&unit, &mut b),
            Err(Raised::Memory(_))
        ));
        assert_eq!(b.steps_left, 0, "exhausted union budget must drain to 0");
    }

    // 3. Abutting-square, asymmetric-buried, L-shape, and rotated T-shape
    //    pieces (including boundary edges and concave corners) must produce
    //    bit-for-bit identical refusal messages and remaining budgets across
    //    all 8 `D_4` orientations (rotations, reflections, transpositions) for
    //    every cap `0..=exact`.
    let d4_rect = |r: Rect, op: u8| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if (op & 4) != 0 {
                *x = -*x;
            }
            for _ in 0..(op & 3) {
                (*x, *y) = (-*y, *x);
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    let horiz = [rect(0, 0, 1, 1), rect(1, 0, 2, 1)];
    let asym_buried = [rect(0, 0, 6, 6), rect(1, 1, 2, 2), rect(5, 4, 6, 5)];
    let l_shape = [rect(0, 0, 2, 1), rect(0, 1, 1, 2)];
    let t_shape = [rect(0, 0, 2, 4), rect(2, 1, 4, 3)];
    let seam_pair = [rect(0, 0, 2, 1), rect(1, 1, 3, 2)];
    for (name, base) in [
        ("abutting_pair", horiz.as_slice()),
        ("asym_buried", asym_buried.as_slice()),
        ("l_shape", l_shape.as_slice()),
        ("t_shape", t_shape.as_slice()),
        ("seam_pair", seam_pair.as_slice()),
    ] {
        let mut b_base = DiagonalBudget::default();
        let start = b_base.steps_left;
        build_piece_union(base, &mut b_base).expect("base union");
        let exact = start - b_base.steps_left;
        for cap in 0..=exact {
            let mut expected: Option<(Result<(), String>, usize, usize)> = None;
            for op in 0..8u8 {
                let tr: Vec<Rect> = base.iter().map(|&r| d4_rect(r, op)).collect();
                let mut b = DiagonalBudget {
                    steps_left: cap,
                    ..DiagonalBudget::default()
                };
                let res = build_piece_union(&tr, &mut b);
                let key = (
                    res.as_ref().map(|_| ()).map_err(|e| format!("{e:?}")),
                    b.steps_left,
                    b.raw_diagonals_left,
                );
                if cap == exact {
                    assert!(key.0.is_ok(), "{name}: exact {exact} refused at op={op}");
                } else {
                    assert!(
                        key.0.is_err(),
                        "{name}: cap {cap} < {exact} accepted at op={op}"
                    );
                    assert_eq!(b.steps_left, 0, "{name}: refused cap {cap} left steps");
                }
                match &expected {
                    None => expected = Some(key),
                    Some(exp) => assert_eq!(
                        &key, exp,
                        "{name}: D_4 union refusal drifted at cap={cap}, op={op}"
                    ),
                }
            }
        }
    }
}

/// Covered singleton queries on a plus-only level that also emits an uncovered
/// run still traverse their root-to-leaf paths during `collect_uncovered_intervals`;
/// `process_y_level` must charge all three passes (`count`, `collect`, `update`)
/// for every event on the level so total charged work strictly covers actual
/// tree-node visits.
#[test]
fn union_sweep_charges_collection_pass_on_covered_queries() {
    let mut tree = vec![super::UNCOVERED_NODE; 64];
    for i in (0..16usize).step_by(2) {
        super::cover_increment(&mut tree, 1, 0, 16, i, i + 1, 1);
    }
    let plus: Vec<(i64, i32, usize, usize)> = [1usize, 4, 6, 8, 10, 12, 14]
        .into_iter()
        .map(|i| (1i64, 1i32, i, i + 1))
        .collect();
    let mut q_plus = Vec::new();
    let mut q_minus = Vec::new();
    let mut added = Vec::new();
    let mut removed = Vec::new();

    // 7 singleton queries on depth-4 tree visit 5 nodes each in count, collect,
    // and update passes (105 tree-node visits total); budget 104 must refuse.
    let mut tight = DiagonalBudget {
        steps_left: 104,
        ..DiagonalBudget::default()
    };
    assert!(
        matches!(
            super::process_y_level(
                &plus,
                &[],
                16,
                4,
                &mut tree,
                &mut q_plus,
                &mut q_minus,
                &mut added,
                &mut removed,
                &mut tight,
            ),
            Err(Raised::Memory(_))
        ),
        "104-step budget must refuse 105-visit plus-only level"
    );

    let mut full = DiagonalBudget::default();
    let start = full.steps_left;
    super::process_y_level(
        &plus,
        &[],
        16,
        4,
        &mut tree,
        &mut q_plus,
        &mut q_minus,
        &mut added,
        &mut removed,
        &mut full,
    )
    .expect("full budget");
    let spent = start - full.steps_left;
    assert_eq!(added, vec![(1, 2)]);
    assert!(
        spent >= 105,
        "expected >= 105 charged steps to cover 105 tree-node visits, got {spent}"
    );

    // Buried full-span event `[0, 1] x [1, 2]` while `[0, 1] x [0, 3]` is
    // active emits no run, yet still executes cost-calc scan, interval merge,
    // count root visit, and update root visit (4 ops total); 3 steps must refuse.
    let mut buried_tree = vec![super::UNCOVERED_NODE; 4];
    super::cover_increment(&mut buried_tree, 1, 0, 1, 0, 1, 1);
    let buried_ev = [(1i64, 1i32, 0usize, 1usize)];
    let mut b3 = DiagonalBudget {
        steps_left: 3,
        ..DiagonalBudget::default()
    };
    assert!(
        matches!(
            super::process_y_level(
                &buried_ev,
                &[],
                1,
                1,
                &mut buried_tree,
                &mut q_plus,
                &mut q_minus,
                &mut added,
                &mut removed,
                &mut b3,
            ),
            Err(Raised::Memory(_))
        ),
        "3-step budget must refuse 4-op buried event level"
    );
    let mut b4 = DiagonalBudget {
        steps_left: 4,
        ..DiagonalBudget::default()
    };
    added.clear();
    removed.clear();
    super::process_y_level(
        &buried_ev,
        &[],
        1,
        1,
        &mut buried_tree,
        &mut q_plus,
        &mut q_minus,
        &mut added,
        &mut removed,
        &mut b4,
    )
    .expect("4-step budget covers buried level");
    assert_eq!(b4.steps_left, 0);
    assert!(added.is_empty());

    // Event-grouping scan across `events` must be precharged before the sweep
    // loop reads any event: a unit rectangle spends 10 setup steps + 4 tree
    // steps + 2 event-scan steps = 16 before `process_y_level`, so 14 or 15
    // steps must refuse cleanly, and 500 repeated copies must refuse before
    // grouping all 500 start events when only setup + tree steps remain.
    let unit = [rect(0, 0, 1, 1)];
    for cap in [14usize, 15] {
        let mut b = DiagonalBudget {
            steps_left: cap,
            ..DiagonalBudget::default()
        };
        assert!(
            matches!(
                canonical_union_strips(&unit, &mut b),
                Err(Raised::Memory(_))
            ),
            "cap={cap} must refuse before grouping unit-rect events"
        );
    }
    let repeated = vec![rect(0, 0, 1, 1); 500];
    let mut probe_b = DiagonalBudget::default();
    let probe_start = probe_b.steps_left;
    let (_, evs) = super::build_sweep_events(&repeated, &mut probe_b)
        .expect("events")
        .expect("non-empty");
    let setup_plus_tree = (probe_start - probe_b.steps_left) + 4;
    let mut tight_rep = DiagonalBudget {
        steps_left: setup_plus_tree + evs.len() - 1,
        ..DiagonalBudget::default()
    };
    assert!(
        matches!(
            canonical_union_strips(&repeated, &mut tight_rep),
            Err(Raised::Memory(_))
        ),
        "repeated-rect budget short of events.len() must refuse before level grouping"
    );
}

/// `build_piece_union` must charge the transposed input copy before allocating
/// `transposed` and charge post-sweep strip scans while keeping every refusal
/// threshold and remaining step count invariant across all eight `D_4`
/// orientations.
#[test]
fn build_piece_union_charges_transpose_copy_and_post_sweep_scans() {
    let unit = [rect(0, 0, 1, 1)];
    let mut probe = DiagonalBudget::default();
    let start = probe.steps_left;
    let _ = canonical_union_strips(&unit, &mut probe).expect("h sweep");
    let h_cost = start - probe.steps_left;

    // Leaving exactly `2 * N = 2` units after the horizontal sweep covers the
    // vertical sweep's minimum event setup but leaves zero room for copying
    // `transposed`, so `build_piece_union` must refuse and exhaust `steps_left`.
    let mut b_no_transpose = DiagonalBudget {
        steps_left: h_cost + 2,
        ..DiagonalBudget::default()
    };
    assert!(
        matches!(
            build_piece_union(&unit, &mut b_no_transpose),
            Err(Raised::Memory(_))
        ),
        "h_cost + 2N must refuse before copying transposed input"
    );
    assert_eq!(b_no_transpose.steps_left, 0);

    // Leaving room for H sweep + transpose copy + V sweep, short of the
    // post-sweep `h_strips.len() + v_strips.len()` scan, must also refuse.
    let mut b_no_post = DiagonalBudget {
        steps_left: 2 * h_cost + unit.len(),
        ..DiagonalBudget::default()
    };
    assert!(
        matches!(
            build_piece_union(&unit, &mut b_no_post),
            Err(Raised::Memory(_))
        ),
        "budget short of post-sweep strip scans must refuse"
    );
    assert_eq!(b_no_post.steps_left, 0);

    // Measure full unit-rectangle union cost (includes H sweep, transpose copy,
    // V sweep, post-sweep strip scans, and boundary/concave extraction).
    let mut b_full = DiagonalBudget::default();
    let full_unit_start = b_full.steps_left;
    let u_full = build_piece_union(&unit, &mut b_full).expect("full unit budget");
    let exact_unit = full_unit_start - b_full.steps_left;
    assert_eq!(u_full.h_strips.len(), 1);
    assert_eq!(u_full.v_strips.len(), 1);
    assert!(
        exact_unit >= 2 * h_cost + unit.len() + 2,
        "expected exact_unit={exact_unit} >= {}",
        2 * h_cost + unit.len() + 2
    );

    let mut b_short = DiagonalBudget {
        steps_left: exact_unit - 1,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        build_piece_union(&unit, &mut b_short),
        Err(Raised::Memory(_))
    ));
    assert_eq!(b_short.steps_left, 0);

    let mut b_exact = DiagonalBudget {
        steps_left: exact_unit,
        ..DiagonalBudget::default()
    };
    let u = build_piece_union(&unit, &mut b_exact).expect("exact unit budget");
    assert_eq!(u.h_strips.len(), 1);
    assert_eq!(u.v_strips.len(), 1);
    assert_eq!(b_exact.steps_left, 0);

    // Sweep every cap on an asymmetric L-shape across all 8 D_4 orientations.
    let l_shape = [rect(0, 0, 10, 2), rect(0, 2, 3, 7)];
    let d4 = |op: u8, r: Rect| -> Rect {
        let (x0, y0, x1, y1) = match op {
            0 => (r.x0, r.y0, r.x1, r.y1),
            1 => (-r.x1, r.y0, -r.x0, r.y1),
            2 => (r.x0, -r.y1, r.x1, -r.y0),
            3 => (-r.x1, -r.y1, -r.x0, -r.y0),
            4 => (r.y0, r.x0, r.y1, r.x1),
            5 => (-r.y1, r.x0, -r.y0, r.x1),
            6 => (r.y0, -r.x1, r.y1, -r.x0),
            _ => (-r.y1, -r.x1, -r.y0, -r.x0),
        };
        rect(x0, y0, x1, y1)
    };
    let run = |op: u8, cap: usize| -> (Result<usize, String>, usize) {
        let rs: Vec<Rect> = l_shape.iter().map(|&r| d4(op, r)).collect();
        let mut b = DiagonalBudget {
            steps_left: cap,
            ..DiagonalBudget::default()
        };
        let res = build_piece_union(&rs, &mut b)
            .map(|u| u.h_strips.len() + u.v_strips.len())
            .map_err(|e| format!("{e:?}"));
        (res, b.steps_left)
    };
    let mut full = DiagonalBudget::default();
    let full_start = full.steps_left;
    build_piece_union(&l_shape, &mut full).expect("full L");
    let exact_l = full_start - full.steps_left;
    for cap in 0..=exact_l {
        let expected = run(0, cap);
        for op in 1..8u8 {
            assert_eq!(run(op, cap), expected, "cap={cap} drifted at D_4 op={op}");
        }
    }
}

/// Translating a valid mesh past `2^53` nm must not reject a diagonal whose
/// exact integer endpoints are distinct merely because casting those endpoints
/// to `f64` collides while every emitted cell retains positive width.
#[test]
fn translated_diagonal_with_distinct_exact_endpoints_succeeds_past_2_to_53() {
    let b: i64 = 1_i64 << 53;
    let origin_rects = [
        rect(0, 0, 104, 100),
        rect(-100, 100, 104, 200),
        rect(-100, 200, 1, 300),
    ];
    let shifted_rects = [
        rect(b, 0, b + 104, 100),
        rect(b - 100, 100, b + 104, 200),
        rect(b - 100, 200, b + 1, 300),
    ];

    let base = meshed(
        &origin_rects,
        MeshSize::int(8),
        f64::INFINITY,
        &[],
        MOST_CELLS,
    )
    .expect("origin");
    let shifted = meshed(
        &shifted_rects,
        MeshSize::int(8),
        f64::INFINITY,
        &[],
        MOST_CELLS,
    )
    .expect("translated past 2^53 must succeed");

    assert_eq!(shifted.cells.len(), base.cells.len());
    let base_diags: Vec<Span> = base
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    let shifted_diags: Vec<Span> = shifted
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(
        base_diags,
        vec![Span::Diagonal {
            x0: 0,
            y0: 100,
            x1: 1,
            y1: 200,
        }]
    );
    assert_eq!(
        shifted_diags,
        vec![Span::Diagonal {
            x0: b,
            y0: 100,
            x1: b + 1,
            y1: 200,
        }]
    );
    assert_eq!(
        shifted_diags[0].length().to_bits(),
        base_diags[0].length().to_bits()
    );
}
