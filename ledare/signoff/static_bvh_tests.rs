// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use geometry::Rect;

use super::{
    LAZY_MIN_ITEMS, LazyRectBvh, StaticBvh, charge_budget, min_queries_for_tree, rect_bvh,
};

/// `n` rectangles from a fixed linear congruential sequence, some of them
/// repeated, so that leaves hold identical boxes together.
fn rects(n: usize) -> Vec<Rect> {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |m: i64| -> i64 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % m as u64) as i64
    };
    let mut out: Vec<Rect> = Vec::with_capacity(n);
    for i in 0..n {
        if i % 7 == 6 {
            out.push(out[i / 2]);
            continue;
        }
        let (x0, y0) = (next(10_000) - 5_000, next(10_000) - 5_000);
        out.push(Rect::new(x0, y0, x0 + 1 + next(800), y0 + 1 + next(800)));
    }
    out
}

fn indexed(rects: &[Rect]) -> Vec<(Rect, usize)> {
    rects
        .iter()
        .copied()
        .enumerate()
        .map(|(i, r)| (r, i))
        .collect()
}

/// The groups of items that share a leaf, each sorted, as a set.
fn leaves(tree: &StaticBvh<Rect, usize>) -> BTreeSet<Vec<usize>> {
    (tree.nodes().iter())
        .filter(|n| n.is_leaf)
        .map(|n| {
            let mut items = tree.leaf_items(n).to_vec();
            items.sort_unstable();
            items
        })
        .collect()
}

fn closed_overlap(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

#[test]
fn every_item_is_in_one_leaf_under_its_parents_boxes() {
    let rects = rects(500);
    let tree = rect_bvh(indexed(&rects));
    let mut seen = vec![0usize; rects.len()];
    for (at, node) in tree.nodes().iter().enumerate() {
        if node.is_leaf {
            for &i in tree.leaf_items(node) {
                seen[i] += 1;
                assert!(closed_overlap(&node.summary, &rects[i]));
                assert_eq!(node.summary.union(&rects[i]), node.summary);
            }
        } else {
            for &child in tree.children(node) {
                assert!(child > at, "a parent comes before its children");
                let inner = tree.node(child).summary;
                assert_eq!(node.summary.union(&inner), node.summary);
            }
        }
    }
    assert!(seen.iter().all(|&n| n == 1));
}

#[test]
fn a_query_finds_what_a_scan_finds() {
    let rects = rects(400);
    let tree = rect_bvh(indexed(&rects));
    for q in rects.iter().step_by(13) {
        let q = Rect::new(q.x0 - 300, q.y0 - 100, q.x1 + 100, q.y1 + 300);
        let mut found = Vec::new();
        let mut work = usize::MAX;
        assert!(tree.collect_dfs_budgeted(|b| closed_overlap(b, &q), &mut found, &mut work));
        found.sort_unstable();
        let scanned: Vec<usize> = (0..rects.len())
            .filter(|&i| closed_overlap(&rects[i], &q))
            .collect();
        assert_eq!(found, scanned);
    }
}

#[test]
fn the_tree_is_the_same_under_rotation_and_reflection() {
    let rects = rects(300);
    let expected = leaves(&rect_bvh(indexed(&rects)));
    let transforms: [fn(&Rect) -> Rect; 3] = [
        |r| Rect::new(-r.y1, r.x0, -r.y0, r.x1),
        |r| Rect::new(-r.x1, r.y0, -r.x0, r.y1),
        |r| Rect::new(r.y0, r.x0, r.y1, r.x1),
    ];
    for transform in transforms {
        let moved: Vec<Rect> = rects.iter().map(transform).collect();
        let tree = rect_bvh(indexed(&moved));
        assert_eq!(leaves(&tree), expected);
    }
}

#[test]
fn a_query_past_its_budget_stops() {
    let rects = rects(64);
    let tree = rect_bvh(indexed(&rects));
    let mut found = Vec::new();
    let mut work = 0usize;
    assert!(!tree.collect_dfs_budgeted(|_| true, &mut found, &mut work));
    assert!(found.is_empty());
    let mut left = 3usize;
    assert!(!charge_budget(&mut left, 4));
    assert_eq!(left, 0);
}

#[test]
fn an_empty_tree_has_no_nodes() {
    let tree = rect_bvh(Vec::new());
    assert!(tree.is_empty());
    let mut found = Vec::new();
    let mut work = 0usize;
    assert!(tree.collect_dfs_budgeted(|_| true, &mut found, &mut work));
}

#[test]
fn a_lazy_tree_is_built_at_the_query_that_pays_for_it() {
    assert_eq!(min_queries_for_tree(LAZY_MIN_ITEMS - 1), None);
    assert_eq!(min_queries_for_tree(LAZY_MIN_ITEMS), Some(20));
    assert_eq!(min_queries_for_tree(4096), Some(48));
    let rects = rects(4096);
    let lazy = LazyRectBvh::default();
    for query in 1..48 {
        assert!(
            lazy.amortized(rects.len(), || indexed(&rects)).is_none(),
            "{query}"
        );
    }
    let built = lazy
        .amortized(rects.len(), || indexed(&rects))
        .expect("built");
    assert_eq!(leaves(built), leaves(&rect_bvh(indexed(&rects))));
    assert!(lazy.clone().get().is_some());
    let few = LazyRectBvh::default();
    for _ in 0..1000 {
        assert!(
            few.amortized(LAZY_MIN_ITEMS - 1, || indexed(&rects))
                .is_none()
        );
    }
    assert!(few.get().is_none());
    assert!(!few.get_or_build(|| indexed(&rects[..3])).is_empty());
}
