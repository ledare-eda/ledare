// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide::project` (`clusters_with` and
//! `project_orders`).

use super::*;
use crate::site_orders::Taken;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use results::Before;

fn order(dir: Direction, items: &[&str], layers: &[&str]) -> SpatialOrder {
    SpatialOrder {
        direction: dir.into(),
        items: items.iter().map(|s| (*s).to_string()).collect(),
        layers: layers.iter().map(|s| (*s).to_string()).collect(),
        own: true,
        ..Default::default()
    }
}

#[test]
fn clusters_with_merges_pairs_gaps_tight_and_before_crowded_flags() {
    let mut dst = Clusters::default();
    dst.gaps.insert("via3".into(), (360, 405));
    dst.before.insert(
        ("v0".into(), "via3".into()),
        Before {
            holders: BTreeSet::from(["obj_a".into()]),
            crowded: false,
        },
    );

    let mut more = Clusters::default();
    more.pairs.insert((
        "via3".into(),
        BTreeSet::from(["v0".to_string(), "v1".to_string()]),
    ));
    more.gaps.insert("via3".into(), (999, 999)); // dst's existing gap wins
    more.gaps.insert("via4".into(), (440, 505));
    more.tight.insert(("v1".into(), "via3".into()));
    more.before.insert(
        ("v0".into(), "via3".into()),
        Before {
            holders: BTreeSet::from(["obj_b".into()]),
            crowded: true,
        },
    );

    clusters_with(&mut dst, &more);
    assert_eq!(dst.gaps.get("via3"), Some(&(360, 405)));
    assert_eq!(dst.gaps.get("via4"), Some(&(440, 505)));
    assert!(dst.pairs.contains(&(
        "via3".into(),
        BTreeSet::from(["v0".to_string(), "v1".to_string()])
    )));
    assert!(dst.tight.contains(&("v1".into(), "via3".into())));
    let before = dst.before.get(&("v0".into(), "via3".into())).unwrap();
    assert_eq!(
        before.holders,
        BTreeSet::from(["obj_a".to_string(), "obj_b".to_string()])
    );
    assert!(before.crowded);
}

#[test]
fn project_orders_filters_by_guards_deduplicates_and_drops_layer_subsets() {
    let base_narrow = order(Direction::BOTTOM_TO_TOP, &["v1", "v2"], &["m4", "m5"]);
    let base_all = order(Direction::LEFT_TO_RIGHT, &["v0", "v1"], &[]);
    let widened = order(
        Direction::BOTTOM_TO_TOP,
        &["v1", "v2"],
        &["m4", "m5", "via3", "via4"],
    );
    let inactive = order(Direction::LEFT_TO_RIGHT, &["v2", "v3"], &["m4"]);

    let ordering = Ordering {
        taken: vec![
            Taken {
                guards: vec!["$site.s0.0".into(), "$binary.order.0.1".into()],
                order: widened.clone(),
            },
            // Exact duplicate of `widened` must not appear twice.
            Taken {
                guards: vec!["$site.s0.0".into()],
                order: widened.clone(),
            },
            // Inactive guard must be excluded.
            Taken {
                guards: vec!["$site.s0.1".into()],
                order: inactive,
            },
        ],
        ..Ordering::default()
    };
    let point = HashMap::from([
        ("$site.s0.0".to_string(), 1i128),
        ("$site.s0.1".to_string(), 0i128),
        ("$binary.order.0.1".to_string(), 1i128),
    ]);

    let projected = project_orders(&[base_narrow, base_all.clone()], &ordering, &point);
    assert_eq!(projected, vec![base_all, widened]);
}
