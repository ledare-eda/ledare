// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide::combinations` (`two_edge_components` and
//! `maximal_orbit_sets`).

use super::*;

#[test]
fn two_edge_components_separates_chains_and_groups_cycles_and_parallel_edges() {
    // Pure chain 0-1-2-3: every edge is a bridge, 4 separate components.
    let (comp, n_comp, bridges) = two_edge_components(4, &[(0, 1), (1, 2), (2, 3)]);
    assert_eq!(n_comp, 4);
    assert_eq!(bridges, vec![true, true, true]);
    assert_eq!(comp.iter().copied().collect::<BTreeSet<_>>().len(), 4);

    // Triangle (0-1-2-0) joined by bridge (2-3) to a parallel-edge pair (3=4),
    // plus an isolated vertex 5.
    let edges = vec![
        (0, 1), // 0: cycle
        (1, 2), // 1: cycle
        (2, 0), // 2: cycle
        (2, 3), // 3: bridge
        (3, 4), // 4: parallel
        (3, 4), // 5: parallel
    ];
    let (comp, n_comp, bridges) = two_edge_components(6, &edges);
    assert_eq!(n_comp, 3);
    assert_eq!(bridges, vec![false, false, false, true, false, false]);
    assert_eq!(comp[0], comp[1]);
    assert_eq!(comp[1], comp[2]);
    assert_eq!(comp[3], comp[4]);
    assert_ne!(comp[0], comp[3]);
    assert_ne!(comp[5], comp[0]);
    assert_ne!(comp[5], comp[3]);
}

#[test]
fn maximal_orbit_sets_drops_singletons_and_subsets_without_transitively_merging() {
    let s = |xs: &[usize]| -> BTreeSet<usize> { xs.iter().copied().collect() };
    let input = vec![
        s(&[0]),       // singleton: dropped
        s(&[0, 1]),    // subset of [0, 1, 2]: superseded
        s(&[1, 2]),    // subset of [0, 1, 2]: superseded
        s(&[0, 1, 2]), // kept
        s(&[2, 3]),    // overlaps [0, 1, 2] on 2, must NOT merge transitively
        s(&[0, 1]),    // duplicate subset: dropped
    ];
    assert_eq!(maximal_orbit_sets(input), vec![s(&[0, 1, 2]), s(&[2, 3])]);
}
