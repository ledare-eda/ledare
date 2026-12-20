// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide::guards` (`GuardCache`, `cartesian_product`,
//! edge-variable parsing, and `guarded_edge`).

use super::*;

#[test]
fn guard_cache_or_disjoint_and_and_lits_deduplicate_and_reuse_literals() {
    let mut constraints = Constraints::new(5, &[], metric::Native);
    let mut boths: Ordered<(String, String), String> = Ordered::new();
    let mut cache = GuardCache::default();
    let names = vec!["s0".to_string()];

    // Single literal passes through without adding any rows.
    let single_or = cache
        .or_disjoint(&mut constraints, &["g0".into()], "single", &names)
        .unwrap();
    assert_eq!(single_or, "g0");
    assert!(constraints.sums().is_empty());

    // Multi-literal disjoint OR emits one equality row and caches by key.
    let or_a = cache
        .or_disjoint(
            &mut constraints,
            &["g0".into(), "g1".into()],
            "disjoint or",
            &names,
        )
        .unwrap();
    let rows_after_or = constraints.sums().len();
    assert_eq!(rows_after_or, 1);
    let or_b = cache
        .or_disjoint(
            &mut constraints,
            &["g0".into(), "g1".into()],
            "disjoint or",
            &names,
        )
        .unwrap();
    assert_eq!(or_a, or_b);
    assert_eq!(constraints.sums().len(), rows_after_or);

    // Duplicate literals collapse before deciding arity.
    let dup_and = cache
        .and_lits(
            &mut constraints,
            &mut boths,
            &["g0".into(), "g0".into()],
            "dup",
            &names,
        )
        .unwrap();
    assert_eq!(dup_and, "g0");
    assert_eq!(constraints.sums().len(), rows_after_or);

    // Pairwise AND delegates to `boths` and caches there.
    let pair_a = cache
        .and_lits(
            &mut constraints,
            &mut boths,
            &["g0".into(), "g1".into()],
            "pair",
            &names,
        )
        .unwrap();
    let rows_after_pair = constraints.sums().len();
    let pair_b = cache
        .and_lits(
            &mut constraints,
            &mut boths,
            &["g0".into(), "g1".into()],
            "pair",
            &names,
        )
        .unwrap();
    assert_eq!(pair_a, pair_b);
    assert_eq!(constraints.sums().len(), rows_after_pair);

    // 3-literal AND emits 3 upper-bound rows + 1 lower-bound row and caches.
    let tri_a = cache
        .and_lits(
            &mut constraints,
            &mut boths,
            &["g0".into(), "g1".into(), "g2".into(), "g1".into()],
            "triple",
            &names,
        )
        .unwrap();
    let rows_after_tri = constraints.sums().len();
    assert_eq!(rows_after_tri - rows_after_pair, 4);
    let tri_b = cache
        .and_lits(
            &mut constraints,
            &mut boths,
            &["g0".into(), "g1".into(), "g2".into()],
            "triple",
            &names,
        )
        .unwrap();
    assert_eq!(tri_a, tri_b);
    assert_eq!(constraints.sums().len(), rows_after_tri);
}

#[test]
fn cartesian_product_enumerates_combinations_and_enforces_limit() {
    let groups = vec![vec![1, 2], vec![10, 20, 30]];
    let exact = cartesian_product(&groups, 6).expect("at limit");
    assert_eq!(
        exact,
        vec![
            vec![1, 10],
            vec![1, 20],
            vec![1, 30],
            vec![2, 10],
            vec![2, 20],
            vec![2, 30],
        ]
    );
    assert_eq!(cartesian_product(&groups, 5), Err(6));
    assert_eq!(cartesian_product::<i32>(&[], 1), Ok(vec![vec![]]));
    // Overflow saturates to `usize::MAX` and returns Err rather than panicking.
    let huge = vec![vec![0u8; 1000]; 10];
    assert_eq!(cartesian_product(&huge, 512), Err(usize::MAX));
}

#[test]
fn edge_var_and_via_layer_parse_room_and_pad_names() {
    let on_before = Wide::new("$room.v0.m4.x0", "v0.x", 100, "r", &[]);
    let on_after = Wide::new("v1.y", "$pad.sub.v1.m3.y1", 100, "p", &[]);
    let plain = Wide::new("v0.x", "v1.x", 100, "x", &[]);

    assert_eq!(edge_var_of(&on_before), Some("$room.v0.m4.x0"));
    assert_eq!(edge_var_of(&on_after), Some("$pad.sub.v1.m3.y1"));
    assert_eq!(edge_var_of(&plain), None);

    assert_eq!(
        via_layer_of("$room.v0.m4.x0"),
        Some(("v0".into(), "m4".into()))
    );
    assert_eq!(
        via_layer_of("$pad.sub.v1.m3.y1"),
        Some(("sub.v1".into(), "m3".into()))
    );
    assert_eq!(via_layer_of("$room.bad"), None);
    assert_eq!(via_layer_of("v0.x"), None);
}

#[test]
fn guarded_edge_skips_redundant_base_edge_and_enforces_non_private_edges() {
    let mut constraints = Constraints::new(5, &[], metric::Native);
    let mut frozen = Constraints::new(5, &[], metric::Native);
    frozen.add("a", "b", 500, "base gap", &[], "").unwrap();
    let uncond = Uncond {
        variables: BTreeSet::from(["a".into(), "b".into(), "c".into()]),
        ..Uncond::default()
    };
    let private = BTreeSet::from(["p1".to_string(), "p2".to_string()]);
    let mk = |before: &str, after: &str, distance: i64, reason: &str| Edge {
        before: before.into(),
        after: after.into(),
        distance,
        reason: reason.into(),
        names: vec!["s0".into()],
        source: String::new(),
    };

    // Already implied by `frozen` (500 >= 400): emits no row.
    let redundant = mk("a", "b", 400, "redundant");
    guarded_edge(
        &mut constraints,
        &mut frozen,
        &uncond,
        "g0",
        &private,
        &redundant,
    )
    .unwrap();
    assert!(constraints.sums().is_empty());

    // Private-to-private edge emits an LP-visible row `p2 - p1 - units*g0 >= 0`.
    let priv_edge = mk("p1", "p2", 300, "private");
    guarded_edge(
        &mut constraints,
        &mut frozen,
        &uncond,
        "g0",
        &private,
        &priv_edge,
    )
    .unwrap();
    assert_eq!(constraints.sums().len(), 1);
    assert!(constraints.sums()[0].enforcement.is_none());

    // Non-private edge tighter than `frozen` (700 > 500) falls back to `g0` enforcement.
    let tighter = mk("a", "b", 700, "tighter");
    guarded_edge(
        &mut constraints,
        &mut frozen,
        &uncond,
        "g0",
        &private,
        &tighter,
    )
    .unwrap();
    assert_eq!(constraints.sums().len(), 2);
    assert_eq!(
        constraints.sums()[1].enforcement,
        Some(("g0".to_string(), false))
    );
}
