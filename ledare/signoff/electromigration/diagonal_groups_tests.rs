// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn run_groups(segs: &[(i64, i64, i64, i64)], budget: usize) -> Result<Vec<Vec<usize>>, Raised> {
    let mut sets = Sets::default();
    let mut diags = Vec::with_capacity(segs.len());
    for (i, &(x0, y0, x1, y1)) in segs.iter().enumerate() {
        sets.add();
        let ((x0, y0), (x1, y1)) = if (x0, y0) <= (x1, y1) {
            ((x0, y0), (x1, y1))
        } else {
            ((x1, y1), (x0, y0))
        };
        diags.push(DiagSeg {
            idx: i,
            x0,
            y0,
            x1,
            y1,
        });
    }
    let mut steps_left = budget;
    group_diagonals_with_budget(diags, &mut sets, &mut steps_left)?;
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..segs.len() {
        by_root.entry(sets.find(i)).or_default().push(i);
    }
    let mut groups: Vec<Vec<usize>> = by_root.into_values().collect();
    for g in &mut groups {
        g.sort_unstable();
    }
    groups.sort_unstable();
    Ok(groups)
}

/// 4,096 parallel disjoint segments with distinct endpoints and mutually
/// overlapping bounding boxes stay `O(D log D)` and remain distinct.
#[test]
fn parallel_disjoint_segments_group_in_o_n_log_n() {
    let parallel: Vec<(i64, i64, i64, i64)> =
        (0..4096i64).map(|k| (k, 0, k + 10_000, 10_000)).collect();
    let mut steps_left = MOST_GROUPING_STEPS;
    let mut sets = Sets::default();
    let parallel_diags: Vec<DiagSeg> = parallel
        .iter()
        .enumerate()
        .map(|(i, &(x0, y0, x1, y1))| {
            sets.add();
            DiagSeg {
                idx: i,
                x0,
                y0,
                x1,
                y1,
            }
        })
        .collect();
    group_diagonals_with_budget(parallel_diags, &mut sets, &mut steps_left).expect("parallel");
    let used = MOST_GROUPING_STEPS - steps_left;
    assert!(
        used < 1_000_000,
        "4,096 parallel disjoint segments should take O(D log D) steps, used {used}"
    );
    let unique_roots: HashSet<usize> = (0..4096).map(|i| sets.find(i)).collect();
    assert_eq!(unique_roots.len(), 4096);

    // Tight step budget returns Raised::Memory.
    let err = run_groups(&parallel[..64], 10);
    assert!(
        matches!(err, Err(Raised::Memory(ref msg)) if msg.contains("grouping steps")),
        "{err:?}"
    );
}

/// Three segments meeting at a single non-integer rational point `(1/3, 2/3)`
/// with distinct denominators, plus collinear overlap, T-junction, and vertical
/// crossing cases.
#[test]
fn rational_three_way_crossing_and_degenerate_overlaps() {
    let rational = [(0, 0, 1, 2), (0, 1, 1, 0), (-1, 0, 3, 2), (10, 0, 11, 2)];
    let groups = run_groups(&rational, MOST_GROUPING_STEPS).expect("rational");
    assert_eq!(groups, vec![vec![0, 1, 2], vec![3]]);

    let degenerate = [
        (0, 0, 4, 4),
        (2, 2, 6, 6),
        (5, 5, 8, 2),
        (7, 0, 7, 10),
        (20, 0, 25, 5),
    ];
    let groups = run_groups(&degenerate, MOST_GROUPING_STEPS).expect("degenerate");
    assert_eq!(groups, vec![vec![0, 1, 2, 3], vec![4]]);
}

/// Full 64-bit dynamic range coordinates exercise `U384`/`S384` without
/// overflow.
#[test]
fn extreme_i64_coordinates_group_without_overflow() {
    let hi = i64::MAX - 10;
    let lo = i64::MIN + 10;
    let extreme = [(lo, lo, hi, hi), (lo, hi, hi, lo), (lo, lo + 5, hi - 5, hi)];
    let groups = run_groups(&extreme, MOST_GROUPING_STEPS).expect("extreme");
    assert_eq!(groups, vec![vec![0, 1, 2]]);
}

/// Randomized cross-check against exact brute-force `segments_meet`.
#[test]
fn randomized_segments_match_brute_force_oracle() {
    let mut seed: u64 = 0x5eed_cafe_1234_5678;
    let mut next_u64 = || -> u64 {
        seed = splitmix64(seed);
        seed
    };
    for _ in 0..40 {
        let n = 24usize;
        let mut segs = Vec::with_capacity(n);
        for _ in 0..n {
            let x0 = (next_u64() % 13) as i64 - 6;
            let y0 = (next_u64() % 13) as i64 - 6;
            let dx = (next_u64() % 7) as i64;
            let dy = (next_u64() % 13) as i64 - 6;
            segs.push((x0, y0, x0 + dx, y0 + dy));
        }
        let got = run_groups(&segs, MOST_GROUPING_STEPS).expect("random");
        let mut oracle = Sets::default();
        for _ in 0..n {
            oracle.add();
        }
        for i in 0..n {
            for j in i + 1..n {
                if segments_meet(
                    (segs[i].0, segs[i].1),
                    (segs[i].2, segs[i].3),
                    (segs[j].0, segs[j].1),
                    (segs[j].2, segs[j].3),
                ) {
                    oracle.union(i, j);
                }
            }
        }
        let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in 0..n {
            by_root.entry(oracle.find(i)).or_default().push(i);
        }
        let mut expected: Vec<Vec<usize>> = by_root.into_values().collect();
        for g in &mut expected {
            g.sort_unstable();
        }
        expected.sort_unstable();
        assert_eq!(got, expected, "mismatch on {segs:?}");
    }
}

/// A 128 x 128 crossing grid collapses to 1 wire, while a dense 2,048 x 2,048
/// distinct-endpoint crossing grid (4,194,304 crossings) is cleanly refused by
/// `MOST_GROUPING_STEPS` rather than running unbounded.
#[test]
fn crossing_grid_collapses_and_dense_grid_hits_step_budget() {
    let mut small_grid = Vec::with_capacity(256);
    for k in 0..128i64 {
        small_grid.push((0, k * 2, 10_000, k * 2 + 10_000));
        small_grid.push((0, k * 2 + 10_000, 10_000, k * 2));
    }
    let groups = run_groups(&small_grid, MOST_GROUPING_STEPS).expect("128x128 grid");
    assert_eq!(groups.len(), 1);

    let mut dense_grid = Vec::with_capacity(4096);
    for k in 0..2048i64 {
        dense_grid.push((0, k * 2, 10_000, k * 2 + 10_000));
        dense_grid.push((0, k * 2 + 10_000, 10_000, k * 2));
    }
    assert!(matches!(
        run_groups(&dense_grid, MOST_GROUPING_STEPS),
        Err(Raised::Memory(ref msg)) if msg.contains("grouping steps")
    ));
}

/// Many duplicate verticals in one slab must remove in `O(1)` per segment
/// without quadratic scans, and still union cleanly with crossing segments.
#[test]
fn many_duplicate_verticals_remove_in_o_1_and_union_with_crossing() {
    let mut dup_verticals = Vec::with_capacity(16_385);
    for _ in 0..16_384 {
        dup_verticals.push((0, 0, 0, 1));
    }
    dup_verticals.push((-1, 0, 0, 2));
    let groups = run_groups(&dup_verticals, 1_500_000).expect("16384 verticals within 1.5M steps");
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].len(), 16_384);
    assert_eq!(groups[1], vec![16_384]);

    // Replace the disjoint segment with one crossing `(0, 0)-(0, 1)` at `(0, 1/2)`:
    // all 16,385 must collapse into one component in O(N log N) steps.
    dup_verticals[16_384] = (-1, 0, 1, 1);
    let crossed = run_groups(&dup_verticals, 1_500_000).expect("16384 verticals crossing");
    assert_eq!(crossed.len(), 1);
    assert_eq!(crossed[0].len(), 16_385);
}

/// Round-9 Finding 4B regression: `group_diagonals_with_budget` must charge
/// its sorting passes to `steps_left` so exhausting the budget during endpoint
/// hashing refuses before sorting rather than running an uncharged `O(n log n)`
/// sort with zero remaining budget.
#[test]
fn group_diagonals_charges_sorting_to_budget() {
    let n = 65_536usize;
    let make_diags = || -> Vec<DiagSeg> {
        (0..n)
            .map(|i| {
                let j = ((40_503 * i) % n) as i64;
                DiagSeg {
                    idx: i,
                    x0: 3 * j,
                    y0: 0,
                    x1: 3 * j + 1,
                    y1: 1,
                }
            })
            .collect()
    };

    let mut sets = Sets::default();
    for _ in 0..n {
        sets.add();
    }
    let mut tight = n;
    let err = group_diagonals_with_budget(make_diags(), &mut sets, &mut tight);
    assert!(
        matches!(&err, Err(Raised::Memory(msg)) if msg.contains("grouping steps")),
        "expected grouping step budget error once hashing exhausted budget, got {err:?}"
    );
    assert_eq!(tight, 0);

    let mut full_sets = Sets::default();
    for _ in 0..n {
        full_sets.add();
    }
    let mut full = MOST_GROUPING_STEPS;
    group_diagonals_with_budget(make_diags(), &mut full_sets, &mut full)
        .expect("65536 disjoint segments within full grouping budget");
    let spent = MOST_GROUPING_STEPS - full;
    assert!(
        spent > n * 10,
        "expected O(n log n) sort comparisons to be charged, only spent {spent}"
    );
    let roots: HashSet<usize> = (0..n).map(|i| full_sets.find(i)).collect();
    assert_eq!(roots.len(), n);
}

/// Round-10 Finding 4B regression: `sweep_slab` must charge `O(log |events|)`
/// per `BTreeMap` endpoint insertion and pop rather than a flat 1 step per
/// segment, refusing cleanly before inserting thousands of events on a tight
/// budget.
#[test]
fn sweep_slab_charges_btree_event_operations() {
    // 2,048 disjoint parallel diagonals stacked inside one overlapping (x, y)
    // slab so every segment enters `sweep_slab` and inserts 2 distinct events
    // into `events: BTreeMap<ExactPoint, SweepEvent>`.
    let n = 2_048usize;
    let make_slab = || -> Vec<DiagSeg> {
        (0..n)
            .map(|i| {
                let k = i as i64;
                DiagSeg {
                    idx: i,
                    x0: k,
                    y0: 10_000 - k,
                    x1: k + 10_000,
                    y1: 20_000 - k,
                }
            })
            .collect()
    };

    // Run once on full budget to measure exact spend.
    let mut full_sets = Sets::default();
    for _ in 0..n {
        full_sets.add();
    }
    let mut full = MOST_GROUPING_STEPS;
    group_diagonals_with_budget(make_slab(), &mut full_sets, &mut full)
        .expect("2048 parallel segments within full budget");
    let spent = MOST_GROUPING_STEPS - full;
    // Endpoint hashing + x/y sorts + slab scans take ~5*n steps on already-sorted
    // parallel segments; charging `2 * binary_search_steps(|events|)` per segment
    // insertion plus `binary_search_steps(|events|)` per pop adds > 25*n steps.
    assert!(
        spent > n * 30,
        "expected O(n log n) BTreeMap event cost (> {}), only spent {spent}",
        n * 30
    );

    // A tight budget of `spent - 1` must refuse with a grouping-steps MemoryError.
    let mut tight_sets = Sets::default();
    for _ in 0..n {
        tight_sets.add();
    }
    let mut tight = spent - 1;
    let err = group_diagonals_with_budget(make_slab(), &mut tight_sets, &mut tight);
    assert!(
        matches!(&err, Err(Raised::Memory(msg)) if msg.contains("grouping steps")),
        "expected grouping step budget error at spent - 1, got {err:?}"
    );
}
