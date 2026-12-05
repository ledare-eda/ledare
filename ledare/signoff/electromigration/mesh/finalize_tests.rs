// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeSet, HashMap, HashSet};

use geometry::Rect;

use crate::exact::sort_budgeted_by;
use crate::mesh::{
    DiagonalBudget, LayerSections, MOST_CELLS, MOST_DIAGONAL_STEPS, MeshSize, OrthoBudget, Span,
    collect_specials, meshed, meshed_raw_for_test,
};
use crate::tests::peak_of;
use crate::{Raised, Sets};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// Diagonal cut faces match a brute-force 2D cell-side scan for both falling
/// and rising multi-block overlaps.
#[test]
fn diagonal_1d_strip_matches_2d_cell_scan() {
    for (rects, rising) in [
        (
            [rect(0, 0, 10000, 1500), rect(9400, 900, 11200, 11200)],
            false,
        ),
        (
            [rect(0, 900, 10000, 2400), rect(9400, -8000, 11200, 1500)],
            true,
        ),
    ] {
        let mesh = meshed(&rects, MeshSize::int(150), 2.0, &[], MOST_CELLS).expect("meshed");
        let diag = mesh
            .sections
            .iter()
            .find(|s| matches!(s.span, Span::Diagonal { .. }))
            .expect("diagonal section");
        let Span::Diagonal { x0, y0, x1, y1 } = diag.span else {
            unreachable!()
        };
        let (x_p, x_q) = (x0 as f64, x1 as f64);
        let (y_lo, y_hi) = (y0.min(y1) as f64, y0.max(y1) as f64);
        let (dx, h) = (x_q - x_p, y_hi - y_lo);
        let is_high = |k: usize| -> bool {
            let c = mesh.cells[k];
            let (cx, cy) = ((c[0] + c[2]) * 0.5, (c[1] + c[3]) * 0.5);
            if x_p <= cx && cx <= x_q && y_lo <= cy && cy <= y_hi {
                let ox = (c[0] - x_p) + (c[2] - x_q);
                let oy = (c[1] - y_lo) + (c[3] - y_hi);
                (if rising {
                    ox * h - oy * dx
                } else {
                    ox * h + oy * dx
                }) > 0.0
            } else if rising {
                (cx >= x_q && cy <= y_hi) || (cx >= x_p && cy <= y_lo)
            } else {
                (cx >= x_q && cy >= y_lo) || (cx >= x_p && cy >= y_hi)
            }
        };
        let mut expected: Vec<(usize, i8)> = Vec::new();
        for f in 0..mesh.a.len() {
            let sa = is_high(mesh.a[f]) as i8;
            let sb = is_high(mesh.b[f]) as i8;
            if sb != sa {
                expected.push((f, sb - sa));
            }
        }
        assert_eq!(diag.faces, expected, "rising={rising}");
    }
}

/// Explicit `DiagonalBudget` caps refuse steps, diagonals, and face entries
/// cleanly with `Raised::Memory` before unbounded allocation.
#[test]
fn diagonal_budget_caps_steps_diagonals_and_faces() {
    let staircase = [
        rect(0, 0, 10000, 1500),
        rect(9700, 1200, 11200, 11200),
        rect(9500, 1000, 10200, 1700),
    ];
    let prune = LayerSections::CurrentDensity(1.0);
    let mut tight_steps = DiagonalBudget {
        steps_left: 2,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        meshed_raw_for_test(
            &staircase,
            MeshSize::int(200),
            2.0,
            &[],
            &[],
            &[],
            MOST_CELLS,
            prune,
            &mut tight_steps,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));
    let mut tight_diags = DiagonalBudget {
        diagonals_left: 1,
        ..DiagonalBudget::default()
    };
    let raw = meshed_raw_for_test(
        &staircase,
        MeshSize::int(200),
        2.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        prune,
        &mut tight_diags,
    )
    .expect("raw");
    let mut nodes = Sets::default();
    for _ in 0..raw.mesh.cells.len() {
        nodes.add();
    }
    let empty_set = HashSet::new();
    let empty_pins = HashMap::new();
    assert!(matches!(
        raw.finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &empty_pins,
            &empty_set,
            prune,
            None,
            &mut OrthoBudget::default(),
            &mut tight_diags,
        ),
        Err(Raised::Memory(msg)) if msg.contains("diagonal cross-sections")
    ));
    let mut tight_faces = DiagonalBudget {
        faces_left: 1,
        ..DiagonalBudget::default()
    };
    let raw = meshed_raw_for_test(
        &staircase,
        MeshSize::int(200),
        2.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        prune,
        &mut tight_faces,
    )
    .expect("raw");
    assert!(matches!(
        raw.finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &empty_pins,
            &empty_set,
            prune,
            None,
            &mut OrthoBudget::default(),
            &mut tight_faces,
        ),
        Err(Raised::Memory(msg)) if msg.contains("face entries")
    ));
}

/// Exhausting `steps_left` after discovery must fail `collect_specials` and
/// `finalize_sections` before scanning the mesh or emitting any diagonal, and
/// cloning pin points in `collect_specials` must charge `steps_left`.
#[test]
fn exhausted_step_budget_fails_collect_specials_and_finalize() {
    let staircase = [
        rect(0, 0, 10000, 1500),
        rect(9700, 1200, 11200, 11200),
        rect(9500, 1000, 10200, 1700),
    ];
    let prune = LayerSections::CurrentDensity(1.0);
    let mut after_discovery = DiagonalBudget::default();
    let raw = meshed_raw_for_test(
        &staircase,
        MeshSize::int(200),
        2.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        prune,
        &mut after_discovery,
    )
    .expect("raw");
    assert!(!raw.diagonals.is_empty());
    let mut nodes = Sets::default();
    for _ in 0..raw.mesh.cells.len() {
        nodes.add();
    }
    let empty_set = HashSet::new();
    let empty_pins = HashMap::new();
    let mut zero_steps = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        collect_specials(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &empty_pins,
            &mut zero_steps,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));
    assert!(matches!(
        raw.finalize_sections(
            "m1",
            "a",
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &empty_pins,
            &empty_set,
            prune,
            None,
            &mut OrthoBudget::default(),
            &mut zero_steps,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));

    let many_pins: HashMap<usize, Vec<(i128, i128)>> =
        HashMap::from([(nodes.find(0), vec![(0, 0); 1024])]);
    let mut pin_budget = DiagonalBudget {
        steps_left: raw.mesh.cells.len() * 3
            + crate::mesh::strip_bvh::sort_step_cost(raw.mesh.cells.len())
            + 16,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        collect_specials(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &many_pins,
            &mut pin_budget,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));

    // A piece of `N` cells merged into one single cut root with no pins and
    // `N + 1` steps must refuse before scanning all `N` cells for bounds, and
    // succeed at `2 * N + 1` with zero steps remaining.
    let n_cells = raw.mesh.cells.len();
    assert!(n_cells >= 16);
    let single_cut = HashSet::from([0usize]);
    for short in [n_cells + 1, 2 * n_cells] {
        let mut b = DiagonalBudget {
            steps_left: short,
            ..DiagonalBudget::default()
        };
        assert!(
            matches!(
                collect_specials(&raw.mesh, 0, &mut |_| 0, &single_cut, &empty_pins, &mut b),
                Err(Raised::Memory(msg)) if msg.contains("steps")
            ),
            "steps_left={short} must refuse before scanning {n_cells} special-root cells"
        );
    }
    let mut exact_single = DiagonalBudget {
        steps_left: 2 * n_cells + 1,
        ..DiagonalBudget::default()
    };
    let specials = collect_specials(
        &raw.mesh,
        0,
        &mut |_| 0,
        &single_cut,
        &empty_pins,
        &mut exact_single,
    )
    .expect("2*N + 1 covers grouping, 1-root sort, and N cell bound scans");
    assert_eq!(specials.len(), 1);
    assert_eq!(specials[0].cells.len(), n_cells);
    assert_eq!(exact_single.steps_left, 0);

    // With `N` singleton roots and exactly `2 * N` steps, the upfront debit
    // leaves zero work and `collect_specials` must refuse before allocating or
    // collecting the `N`-element `roots` vector.
    let mut b_zero_before_roots = DiagonalBudget {
        steps_left: 2 * n_cells,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        collect_specials(
            &raw.mesh,
            0,
            &mut |n| n,
            &empty_set,
            &empty_pins,
            &mut b_zero_before_roots,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));
    assert_eq!(b_zero_before_roots.steps_left, 0);
    let exact_singleton_steps =
        2 * n_cells + crate::mesh::strip_bvh::sort_step_cost(n_cells) + n_cells;
    let mut b_exact_singletons = DiagonalBudget {
        steps_left: exact_singleton_steps,
        ..DiagonalBudget::default()
    };
    let none_special = collect_specials(
        &raw.mesh,
        0,
        &mut |n| n,
        &empty_set,
        &empty_pins,
        &mut b_exact_singletons,
    )
    .expect("exact singleton budget");
    assert!(none_special.is_empty());
    assert_eq!(b_exact_singletons.steps_left, 0);
}

/// Poly diagonal boundary-end weights charge `faces_left` cleanly and fail
/// immediately when the remaining diagonal face budget only covers the metal
/// faces.
#[test]
fn poly_boundary_weights_charge_faces_left_before_allocating() {
    let poly_pair = [rect(-2, 0, 10000, 2), rect(0, 1, 10002, 4)];
    let mut poly_disc = DiagonalBudget::default();
    let poly_raw = meshed_raw_for_test(
        &poly_pair,
        MeshSize::int(2),
        3.0,
        &[],
        &[],
        &[],
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut poly_disc,
    )
    .expect("poly raw");
    let mut poly_nodes = Sets::default();
    for _ in 0..poly_raw.mesh.cells.len() {
        poly_nodes.add();
    }
    let empty_set = HashSet::new();
    let empty_pins = HashMap::new();
    let empty_clean = HashMap::new();
    let graph = super::RootGraph::build(
        &poly_raw.mesh,
        0,
        &mut |n| poly_nodes.find(n),
        &empty_set,
        &empty_pins,
        &empty_set,
    );
    let mut probe_budget = DiagonalBudget::default();
    let m1_probe = poly_raw
        .finalize_diagonals_with_graph(
            "m1",
            "a",
            &graph,
            &[],
            &[],
            false,
            &empty_clean,
            &empty_clean,
            LayerSections::KeepAllDiagonals,
            &mut probe_budget,
        )
        .expect("m1 probe");
    assert_eq!(m1_probe.len(), 1);
    let m1_faces = m1_probe[0].run.faces.len();

    let mut m1_budget = DiagonalBudget {
        faces_left: m1_faces,
        ..DiagonalBudget::default()
    };
    let (m1_res, m1_held) = peak_of(|| {
        poly_raw.finalize_diagonals_with_graph(
            "m1",
            "a",
            &graph,
            &[],
            &[],
            false,
            &empty_clean,
            &empty_clean,
            LayerSections::KeepAllDiagonals,
            &mut m1_budget,
        )
    });
    assert!(m1_res.is_ok(), "{:?}", m1_res.err());
    assert_eq!(m1_budget.faces_left, 0);

    let mut poly_budget = DiagonalBudget {
        faces_left: m1_faces,
        ..DiagonalBudget::default()
    };
    let (poly_res, poly_held) = peak_of(|| {
        poly_raw.finalize_diagonals_with_graph(
            "poly",
            "a",
            &graph,
            &[],
            &[],
            false,
            &empty_clean,
            &empty_clean,
            LayerSections::KeepAllDiagonals,
            &mut poly_budget,
        )
    });
    assert!(matches!(
        poly_res,
        Err(Raised::Memory(msg)) if msg.contains("face entries")
    ));
    assert!(
        poly_held <= m1_held + (512 << 10),
        "poly boundary weights allocated past depleted faces_left: poly={poly_held} vs m1={m1_held}"
    );
}

/// Poly diagonal boundary-weight finalization consumes an exact deterministic
/// number of steps across repeated runs regardless of `HashMap` seeds.
#[test]
fn poly_boundary_weight_finalization_budget_is_deterministic() {
    let corner = [rect(0, 0, 80, 80), rect(40, 40, 120, 120)];
    let empty_set = HashSet::new();
    let empty_pins = HashMap::new();
    let mut spent_poly = BTreeSet::new();
    for _ in 0..100 {
        let mut build_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &corner,
            MeshSize::int(2),
            3.0,
            &[],
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut build_budget,
        )
        .expect("poly corner raw");
        let mut fin_budget = DiagonalBudget::default();
        let built = raw
            .finalize_sections(
                "poly",
                "a",
                0,
                &mut |k| k,
                &empty_set,
                &empty_pins,
                &empty_set,
                LayerSections::KeepAllDiagonals,
                Some(2.0),
                &mut OrthoBudget::default(),
                &mut fin_budget,
            )
            .expect("poly finalize");
        // On `poly`, tied diagonal variants `{D_L, D_H}` are not collapsed
        // because narrow-poly checks inspect individual variant sections.
        assert_eq!(built.diagonals.len(), 2);
        spent_poly.insert(MOST_DIAGONAL_STEPS - fin_budget.steps_left);
    }
    assert_eq!(
        spent_poly.len(),
        1,
        "poly finalization steps varied across runs: {spent_poly:?}"
    );
    let exact_poly_steps = *spent_poly.iter().next().expect("exact step count");
    for _ in 0..50 {
        let mut build_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &corner,
            MeshSize::int(2),
            3.0,
            &[],
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut build_budget,
        )
        .expect("poly raw");
        let mut ok_budget = DiagonalBudget {
            steps_left: exact_poly_steps,
            ..DiagonalBudget::default()
        };
        assert!(
            raw.finalize_sections(
                "poly",
                "a",
                0,
                &mut |k| k,
                &empty_set,
                &empty_pins,
                &empty_set,
                LayerSections::KeepAllDiagonals,
                Some(2.0),
                &mut OrthoBudget::default(),
                &mut ok_budget,
            )
            .is_ok(),
            "exact budget {exact_poly_steps} must always succeed"
        );
        let mut fail_budget = DiagonalBudget {
            steps_left: exact_poly_steps - 1,
            ..DiagonalBudget::default()
        };
        let err = raw.finalize_sections(
            "poly",
            "a",
            0,
            &mut |k| k,
            &empty_set,
            &empty_pins,
            &empty_set,
            LayerSections::KeepAllDiagonals,
            Some(2.0),
            &mut OrthoBudget::default(),
            &mut fail_budget,
        );
        assert!(
            matches!(err, Err(Raised::Memory(_))),
            "budget {} must always fail, got {:?}",
            exact_poly_steps - 1,
            err.err()
        );
    }
}

/// Coboundary deformation with a cut straddling cells adjacent to a diagonal
/// consumes an exact deterministic number of steps across runs.
#[test]
fn flipped_cut_coboundary_finalization_budget_is_deterministic() {
    let corner = [rect(0, 0, 80, 80), rect(40, 40, 120, 120)];
    let cut = [rect(54, 54, 62, 62)];
    let empty_set = HashSet::new();
    let empty_pins = HashMap::new();
    let mut spent_flips = BTreeSet::new();
    for _ in 0..50 {
        let mut build_budget = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            &corner,
            MeshSize::int(4),
            3.0,
            &cut,
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut build_budget,
        )
        .expect("cut corner raw");
        let mut sets = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            sets.add();
        }
        let mut cut_cells = Vec::new();
        for (k, c) in raw.mesh.cells.iter().enumerate() {
            if c[0] >= 54.0 && c[2] <= 62.0 && c[1] >= 54.0 && c[3] <= 62.0 {
                cut_cells.push(k);
            }
        }
        assert!(cut_cells.len() >= 2, "cut should cover multiple cells");
        for &k in &cut_cells[1..] {
            sets.union(cut_cells[0], k);
        }
        let cut_roots: HashSet<usize> = [sets.find(cut_cells[0])].into_iter().collect();
        let mut fin_budget = DiagonalBudget::default();
        let built = raw
            .finalize_sections(
                "m1",
                "a",
                0,
                &mut |n| sets.find(n),
                &cut_roots,
                &empty_pins,
                &empty_set,
                LayerSections::KeepAllDiagonals,
                None,
                &mut OrthoBudget::default(),
                &mut fin_budget,
            )
            .expect("flipped finalize");
        assert_eq!(built.diagonals.len(), 1);
        spent_flips.insert(MOST_DIAGONAL_STEPS - fin_budget.steps_left);
    }
    assert_eq!(
        spent_flips.len(),
        1,
        "flipped-cut finalization steps varied across runs: {spent_flips:?}"
    );
}

/// `sort_budgeted_by` charges every element comparison to the step budget via
/// `DiagonalBudget::take_step` and stops immediately on budget exhaustion.
#[test]
fn sort_budgeted_charges_every_comparison() {
    let mut s = 4u64;
    let mut keys = Vec::with_capacity(16);
    for _ in 0..16 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        keys.push((s >> 32) as u32);
    }
    let mut expected = keys.clone();
    expected.sort();

    let mut actual = keys.clone();
    let mut budget = DiagonalBudget::default();
    let mut comparisons = 0usize;
    sort_budgeted_by(
        &mut actual,
        |a, b| {
            comparisons += 1;
            a.cmp(b)
        },
        || budget.take_step(),
    )
    .expect("sort succeeds with full budget");
    assert_eq!(actual, expected);
    assert_eq!(MOST_DIAGONAL_STEPS - budget.steps_left, comparisons);

    let mut tight = keys;
    let mut tight_budget = DiagonalBudget {
        steps_left: comparisons - 1,
        ..DiagonalBudget::default()
    };
    let mut tight_comparisons = 0usize;
    let res = sort_budgeted_by(
        &mut tight,
        |a, b| {
            tight_comparisons += 1;
            a.cmp(b)
        },
        || tight_budget.take_step(),
    );
    assert!(matches!(res, Err(Raised::Memory(_))), "{res:?}");
    assert_eq!(tight_comparisons, comparisons - 1);
    assert_eq!(tight_budget.steps_left, 0);

    let mut seed = 0xfeed_face_cafe_beefu64;
    let mut next_u32 = || -> u32 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as u32
    };
    let cases: Vec<Vec<(u32, usize)>> = vec![
        (0..256).map(|i| (i as u32, i)).collect(),
        (0..256)
            .rev()
            .enumerate()
            .map(|(i, k)| (k as u32, i))
            .collect(),
        (0..256).map(|i| ((i % 7) as u32, i)).collect(),
        (0..512).map(|i| (next_u32() % 64, i)).collect(),
        (0..512).map(|i| (next_u32(), i)).collect(),
    ];
    for (ci, input) in cases.iter().enumerate() {
        let mut expected = input.clone();
        expected.sort_by_key(|&(k, _)| k);
        let mut got = input.clone();
        let mut b = DiagonalBudget::default();
        let mut cmps = 0usize;
        sort_budgeted_by(
            &mut got,
            |a, b| {
                cmps += 1;
                a.0.cmp(&b.0)
            },
            || b.take_step(),
        )
        .unwrap_or_else(|e| panic!("case {ci} failed: {e:?}"));
        assert_eq!(got, expected, "case {ci} stability/order mismatch");
        assert_eq!(MOST_DIAGONAL_STEPS - b.steps_left, cmps, "case {ci}");
        if ci == 0 {
            assert_eq!(cmps, input.len() - 1, "sorted input must take n - 1 cmps");
        }
    }
}

/// Reflecting a `poly` diagonal whose left and right open X-ports have
/// different distinct root counts (e.g. 2 vs 1) must produce bit-for-bit
/// identical face-budget refusal messages and remaining step counts.
#[test]
fn poly_diagonal_face_budget_refusal_is_reflection_invariant() {
    // Staircase with a single rising diagonal `(4, 4) -> (8, 8)`:
    // - Left bar `[0, 4] × [4, 8]` has width 4, height 4 (2 cells along X@4
    //   at size 2 -> 2 distinct roots on the left open X-port).
    // - Right bar `[8, 12] × [4, 8]` has its two cells merged into 1 root via
    //   a shared cut, giving 1 distinct root on the right open X-port.
    let orig = [rect(0, 0, 8, 8), rect(4, 4, 12, 12)];
    let refl: Vec<Rect> = orig
        .iter()
        .map(|r| rect(12 - r.x1, r.y0, 12 - r.x0, r.y1))
        .collect();

    let run_case = |piece: &[Rect], cut_on_right: bool| -> (String, usize, usize) {
        let mut disc = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            piece,
            MeshSize::int(2),
            3.0,
            &[],
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut disc,
        )
        .expect("raw");
        assert_eq!(raw.diagonals.len(), 1);
        let mut nodes = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            nodes.add();
        }
        // Merge all cells on one side of the diagonal into a single root so
        // one X-port samples 1 root while the opposite X-port samples >= 2.
        let mut merged_root: Option<usize> = None;
        for (i, c) in raw.mesh.cells.iter().enumerate() {
            let cx = 0.5 * (c[0] + c[2]);
            let on_side = if cut_on_right { cx > 8.0 } else { cx < 4.0 };
            if on_side {
                match merged_root {
                    None => merged_root = Some(i),
                    Some(r) => nodes.union(r, i),
                }
            }
        }
        let empty_set = HashSet::new();
        let empty_pins = HashMap::new();
        let empty_clean = HashMap::new();
        let graph = super::RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &empty_pins,
            &empty_set,
        );
        // Probe m1 face count first, then set `faces_left = m1_faces + 1` so
        // `compute_poly_diagonal_ends` enters with `faces_left == 1`.
        let mut m1_probe_b = DiagonalBudget::default();
        let m1_out = raw
            .finalize_diagonals_with_graph(
                "m1",
                "a",
                &graph,
                &[],
                &[],
                false,
                &empty_clean,
                &empty_clean,
                LayerSections::KeepAllDiagonals,
                &mut m1_probe_b,
            )
            .expect("m1 probe");
        let m1_faces = m1_out[0].run.faces.len();

        let mut poly_b = DiagonalBudget {
            faces_left: m1_faces + 1,
            ..DiagonalBudget::default()
        };
        let msg = match raw.finalize_diagonals_with_graph(
            "poly",
            "a",
            &graph,
            &[],
            &[],
            false,
            &empty_clean,
            &empty_clean,
            LayerSections::KeepAllDiagonals,
            &mut poly_b,
        ) {
            Err(Raised::Memory(m)) => m,
            Err(other) => panic!("unexpected error: {other:?}"),
            Ok(_) => panic!("1 remaining face entry must refuse poly port weights"),
        };
        (msg, poly_b.faces_left, poly_b.steps_left)
    };

    let res_orig = run_case(&orig, true);
    let res_refl = run_case(&refl, false);
    assert_eq!(
        res_orig, res_refl,
        "reflected poly diagonal face-budget refusal must match bit-for-bit"
    );
}

/// Reflecting a piece with two disjoint diagonal candidates of unequal face
/// counts must produce identical refusal kind, message, and remaining budget
/// counters across both `diagonals_left`-tight and `faces_left`-tight caps on
/// metal and `poly` layers alike.
#[test]
fn disjoint_diagonal_candidates_budget_precedence_is_reflection_invariant() {
    // Two disjoint corners bridged by a wide horizontal trunk:
    // - Left corner at x in [0, 8]: narrow step yielding a shorter diagonal.
    // - Right corner at x in [20, 32]: wider step yielding a longer diagonal
    //   with strictly more cut faces.
    let orig = [rect(0, 0, 8, 4), rect(4, 2, 26, 6), rect(20, 4, 32, 10)];
    let refl: Vec<Rect> = orig
        .iter()
        .map(|r| rect(32 - r.x1, r.y0, 32 - r.x0, r.y1))
        .collect();

    let build_raw_and_graph = |piece: &[Rect]| {
        let mut disc = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            piece,
            MeshSize::int(2),
            3.0,
            &[],
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut disc,
        )
        .expect("raw");
        assert_eq!(raw.diagonals.len(), 2, "expected 2 disjoint candidates");
        let mut nodes = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            nodes.add();
        }
        let empty_set = HashSet::new();
        let empty_pins = HashMap::new();
        let graph = super::RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &empty_pins,
            &empty_set,
        );
        (raw, graph)
    };

    let (raw_orig, graph_orig) = build_raw_and_graph(&orig);
    let (raw_refl, graph_refl) = build_raw_and_graph(&refl);
    let empty_clean = HashMap::new();

    // Probe individual face counts on m1 to confirm unequal candidate face counts.
    let mut probe_b = DiagonalBudget::default();
    let probe = raw_orig
        .finalize_diagonals_with_graph(
            "m1",
            "a",
            &graph_orig,
            &[],
            &[],
            false,
            &empty_clean,
            &empty_clean,
            LayerSections::KeepAllDiagonals,
            &mut probe_b,
        )
        .expect("probe");
    assert_eq!(probe.len(), 2);
    let f0 = probe[0].run.faces.len();
    let f1 = probe[1].run.faces.len();
    let f_small = f0.min(f1);
    let f_large = f0.max(f1);
    assert!(
        f_small < f_large,
        "fixture must produce unequal candidate face counts, got {f0} vs {f1}"
    );
    let m1_total = f_small + f_large;

    let run = |raw: &crate::mesh::RawMesh,
               graph: &super::RootGraph,
               layer: &str,
               diags: usize,
               faces: usize| {
        let mut b = DiagonalBudget {
            diagonals_left: diags,
            faces_left: faces,
            ..DiagonalBudget::default()
        };
        let err = match raw.finalize_diagonals_with_graph(
            layer,
            "a",
            graph,
            &[],
            &[],
            false,
            &empty_clean,
            &empty_clean,
            LayerSections::KeepAllDiagonals,
            &mut b,
        ) {
            Err(e) => e,
            Ok(v) => panic!("must refuse, got {} diagonals", v.len()),
        };
        (format!("{err:?}"), b.diagonals_left, b.faces_left)
    };

    // 1. Both diagonal and face caps tight (`diags = 1, faces = f_small`):
    //    must refuse identically on diagonal count in both orientations.
    let d_orig = run(&raw_orig, &graph_orig, "m1", 1, f_small);
    let d_refl = run(&raw_refl, &graph_refl, "m1", 1, f_small);
    assert!(
        d_orig.0.contains("diagonal cross-sections"),
        "expected diagonal refusal, got {}",
        d_orig.0
    );
    assert_eq!(d_orig, d_refl);

    // 2. Diagonals fit (`diags = 2`), faces tight (`faces = f_small`):
    //    must refuse identically on combined face count in both orientations.
    let f_orig = run(&raw_orig, &graph_orig, "m1", 2, f_small);
    let f_refl = run(&raw_refl, &graph_refl, "m1", 2, f_small);
    assert!(
        f_orig.0.contains("face entries")
            && f_orig
                .0
                .contains(&format!("needed {m1_total}, {f_small} remaining")),
        "expected combined face refusal, got {}",
        f_orig.0
    );
    assert_eq!(f_orig, f_refl);

    // 3. On `poly`, combined open-port face refusal across both candidates
    //    must match identically across reflection, and a succeeding 1-variant
    //    poly diagonal retains exact-capacity end vectors with zero extra clones.
    let p_orig = run(&raw_orig, &graph_orig, "poly", 10, m1_total + 1);
    let p_refl = run(&raw_refl, &graph_refl, "poly", 10, m1_total + 1);
    assert!(p_orig.0.contains("face entries"), "{}", p_orig.0);
    assert_eq!(p_orig, p_refl);

    let mut ok_poly_b = DiagonalBudget::default();
    let ok_poly = raw_orig
        .finalize_diagonals_with_graph(
            "poly",
            "a",
            &graph_orig,
            &[],
            &[],
            false,
            &empty_clean,
            &empty_clean,
            LayerSections::KeepAllDiagonals,
            &mut ok_poly_b,
        )
        .expect("poly ok");
    for d in &ok_poly {
        assert_eq!(d.low_end.capacity(), d.low_end.len());
        assert_eq!(d.high_end.capacity(), d.high_end.len());
    }
}

/// Diagonal cut compaction must charge an order-independent worst-case
/// `sort_step_cost(n) + n` bound (invariant across face-ID permutations and
/// transposition) and shrink the retained vector to its surviving length so
/// cancelling scratch entries never accumulate across pending diagonals.
#[test]
fn diagonal_compaction_charge_is_order_independent_and_shrinks_capacity() {
    let run_compact = |mut entries: Vec<(usize, i8)>, cap: usize| {
        let mut b = DiagonalBudget {
            steps_left: cap,
            ..DiagonalBudget::default()
        };
        let res = super::compact_cut_entries(&mut entries, &mut b);
        (res, b.steps_left, entries.len(), entries.capacity())
    };
    let a = vec![(2usize, 1i8), (1, 1), (3, 1)];
    let b = vec![(6usize, 1i8), (5, 1), (0, 1)];
    let (ra, rem_a, len_a, cap_a) = run_compact(a.clone(), 100);
    let (rb, rem_b, len_b, cap_b) = run_compact(b.clone(), 100);
    assert!(ra.is_ok() && rb.is_ok());
    assert_eq!(rem_a, rem_b);
    assert_eq!(100 - rem_a, 9);
    assert_eq!((len_a, cap_a), (3, 3));
    assert_eq!((len_b, cap_b), (3, 3));
    // Budget of 8 refuses both permutations identically.
    assert!(matches!(run_compact(a, 8).0, Err(Raised::Memory(_))));
    assert!(matches!(run_compact(b, 8).0, Err(Raised::Memory(_))));

    // 31 cancelling pairs + 1 surviving face must shrink backing capacity to 1.
    let mut cancelling = Vec::with_capacity(63);
    for f in 0..31usize {
        cancelling.push((f, 1));
        cancelling.push((f, -1));
    }
    cancelling.push((99, 1));
    let mut full_b = DiagonalBudget::default();
    super::compact_cut_entries(&mut cancelling, &mut full_b).expect("compact");
    assert_eq!(cancelling, vec![(99, 1)]);
    assert_eq!(
        cancelling.capacity(),
        1,
        "retained diagonal faces must not keep cancelling scratch capacity"
    );

    // Transposing a 6-cell corner fixture spends identical finalization steps.
    let corner_orig = [rect(0, 0, 4, 8), rect(2, 2, 6, 10)];
    let corner_trans: Vec<Rect> = corner_orig
        .iter()
        .map(|r| rect(r.y0, r.x0, r.y1, r.x1))
        .collect();
    let measure = |piece: &[Rect]| -> usize {
        let mut disc = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            piece,
            MeshSize::int(2),
            3.0,
            &[],
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut disc,
        )
        .expect("raw");
        let mut nodes = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            nodes.add();
        }
        let empty_set = HashSet::new();
        let empty_pins = HashMap::new();
        let empty_clean = HashMap::new();
        let graph = super::RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &empty_pins,
            &empty_set,
        );
        let mut fb = DiagonalBudget::default();
        let start = fb.steps_left;
        let out = raw
            .finalize_diagonals_with_graph(
                "m1",
                "a",
                &graph,
                &[],
                &[],
                false,
                &empty_clean,
                &empty_clean,
                LayerSections::KeepAllDiagonals,
                &mut fb,
            )
            .expect("finalize");
        for d in &out {
            assert_eq!(d.run.faces.capacity(), d.run.faces.len());
        }
        start - fb.steps_left
    };
    assert_eq!(measure(&corner_orig), measure(&corner_trans));
}

/// With one invalid diagonal candidate (opposite-side pins merged into one
/// electrical node) and one valid disjoint candidate, X-reflection must report
/// the exact same error category (`Raised::Memory` below the combined step
/// cost, `Raised::Electromigration` at or above it).
#[test]
fn disjoint_invalid_and_valid_diagonals_preserve_error_category_under_reflection() {
    let orig = [rect(0, 0, 8, 4), rect(4, 2, 26, 6), rect(20, 4, 32, 10)];
    let refl: Vec<Rect> = orig
        .iter()
        .map(|r| rect(32 - r.x1, r.y0, 32 - r.x0, r.y1))
        .collect();

    let build_case = |piece: &[Rect], reflected: bool| {
        let mut disc = DiagonalBudget::default();
        let raw = meshed_raw_for_test(
            piece,
            MeshSize::int(2),
            3.0,
            &[],
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut disc,
        )
        .expect("raw");
        assert_eq!(raw.diagonals.len(), 2);
        let mut nodes = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            nodes.add();
        }
        // Pick the narrow candidate (left in orig, right in refl) and merge all
        // cells touching its diagonal box into one root carrying pins on both
        // opposite sides of the diagonal.
        let target_idx = if reflected { 1 } else { 0 };
        let d = &raw.diagonals[target_idx];
        let bx0 = d.x0 as f64;
        let bx1 = d.x1 as f64;
        let by0 = d.y0.min(d.y1) as f64;
        let by1 = d.y0.max(d.y1) as f64;
        let mut merged: Option<usize> = None;
        for (i, c) in raw.mesh.cells.iter().enumerate() {
            if c[2] > bx0 && c[0] < bx1 && c[3] > by0 && c[1] < by1 {
                match merged {
                    None => merged = Some(i),
                    Some(r) => nodes.union(r, i),
                }
            }
        }
        let root = nodes.find(merged.expect("cells in diagonal box"));
        let mut pins: HashMap<usize, Vec<(i128, i128)>> = HashMap::new();
        // Doubled integer coordinates strictly on opposite sides of the diagonal.
        let low_pt = (2 * i128::from(d.x0) - 2, 2 * i128::from(d.y0.max(d.y1)) + 2);
        let high_pt = (2 * i128::from(d.x1) + 2, 2 * i128::from(d.y0.min(d.y1)) - 2);
        let (p1, p2) = if d.rising {
            (low_pt, high_pt)
        } else {
            (
                (2 * i128::from(d.x0) - 2, 2 * i128::from(d.y0.min(d.y1)) - 2),
                (2 * i128::from(d.x1) + 2, 2 * i128::from(d.y0.max(d.y1)) + 2),
            )
        };
        pins.insert(root, vec![p1, p2]);
        let empty_set = HashSet::new();
        let graph = super::RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &pins,
            &empty_set,
        );
        let mut sb = DiagonalBudget::default();
        let specials = collect_specials(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &empty_set,
            &pins,
            &mut sb,
        )
        .expect("specials");
        (raw, graph, specials)
    };

    let (raw_o, graph_o, spec_o) = build_case(&orig, false);
    let (raw_r, graph_r, spec_r) = build_case(&refl, true);
    let empty_clean = HashMap::new();

    let run = |raw: &crate::mesh::RawMesh,
               graph: &super::RootGraph,
               specials: &[crate::mesh::SpecialNode],
               steps: usize|
     -> (&'static str, usize) {
        let mut b = DiagonalBudget {
            steps_left: steps,
            ..DiagonalBudget::default()
        };
        let err = match raw.finalize_diagonals_with_graph(
            "m1",
            "a",
            graph,
            specials,
            &[],
            false,
            &empty_clean,
            &empty_clean,
            LayerSections::KeepAllDiagonals,
            &mut b,
        ) {
            Err(e) => e,
            Ok(_) => panic!("expected error"),
        };
        let kind = match err {
            Raised::Memory(_) => "memory",
            Raised::Electromigration(_) => "electromigration",
            other => panic!("unexpected error: {other:?}"),
        };
        (kind, b.steps_left)
    };

    let (ko_full, rem_o) = run(&raw_o, &graph_o, &spec_o, MOST_DIAGONAL_STEPS);
    let (kr_full, rem_r) = run(&raw_r, &graph_r, &spec_r, MOST_DIAGONAL_STEPS);
    assert_eq!(ko_full, "electromigration");
    assert_eq!(kr_full, "electromigration");
    let exact_steps = MOST_DIAGONAL_STEPS - rem_o;
    assert_eq!(
        exact_steps,
        MOST_DIAGONAL_STEPS - rem_r,
        "full combined step count must match under X-reflection"
    );

    // Sweep caps around the exact combined step count: below `exact_steps`
    // both orientations must report `memory` with 0 steps remaining; at
    // `exact_steps` both must report `electromigration`.
    for cap in [0usize, exact_steps / 2, exact_steps - 1, exact_steps] {
        let o = run(&raw_o, &graph_o, &spec_o, cap);
        let r = run(&raw_r, &graph_r, &spec_r, cap);
        assert_eq!(o, r, "error category drifted under reflection at cap={cap}");
        if cap < exact_steps {
            assert_eq!(o, ("memory", 0), "cap={cap} < {exact_steps}");
        } else {
            assert_eq!(o, ("electromigration", 0), "cap={cap} == {exact_steps}");
        }
    }
}
