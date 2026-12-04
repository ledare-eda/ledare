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
        steps_left: raw.mesh.cells.len() * 2 + 16,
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
