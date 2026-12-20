// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide::joins` (`straight_run_pairs`,
//! `CondJoinTokens`, and `canonicalize_merged_runs`).

use super::*;
use graph_rust_proto::ledare::routing::segment::Direction;
use results::{Band, Clusters, Crossing, DecidedBounds, DecidedLevels, Found, SideTaken};
use statements::Relation;
use work::Pass;

fn seg(name: &str, layer: &str, start: &str, end: &str, dir: Direction) -> Segment {
    Segment {
        name: name.into(),
        layer: layer.into(),
        start: start.into(),
        end: end.into(),
        direction: dir.into(),
        ..Default::default()
    }
}

#[test]
fn straight_run_pairs_ignores_single_segments_and_pairs_all_run_members() {
    let single = vec![seg("s_alone", "m3", "a", "b", Direction::RIGHT)];
    let multi = vec![
        seg("s0", "m4", "v0", "v1", Direction::RIGHT),
        seg("s1", "m4", "v1", "v2", Direction::RIGHT),
    ];
    let pairs = straight_run_pairs(&[single, multi]);
    // 5 distinct members {s0, s1, v0, v1, v2} -> C(5, 2) = 10 pairs on m4.
    assert_eq!(pairs.len(), 10);
    assert!(pairs.contains(&(graph_rows::pair("s0", "v2"), "m4".into())));
    assert!(pairs.contains(&(graph_rows::pair("s1", "v0"), "m4".into())));
    assert!(!pairs.iter().any(|(_, l)| l == "m3"));
}

#[test]
fn cond_join_tokens_inject_remove_and_restore_only_conditional_tokens() {
    use crate::tests::request_testing::{request, rich};
    let mut m = rich("sky130A");
    m.graph.get_or_insert_default().orders.clear();
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("tech");
    let mut read =
        reading::read(&req, &req.graph, &req.pins, req.objects.as_ref(), &tech).expect("read");
    let held_rows =
        reading::rows_held(&req, &read.graph, &req.pins, &read.objects, true).expect("rows");
    let mut found = crate::assembled(
        &mut read,
        &held_rows,
        &req.pins,
        &[],
        None,
        true,
        false,
        true,
        None,
        metric::Native,
    )
    .expect("assembled");
    let read = found.read;
    let owners: Vec<(String, String)> = found
        .footprints
        .iter()
        .map(|f| (f.owner.clone(), f.layer.clone()))
        .collect();
    let (owner_a, layer) = owners[0].clone();
    let owner_b = owners
        .iter()
        .find(|(o, l)| o != &owner_a && l == &layer)
        .map(|(o, _)| o.clone())
        .unwrap_or_else(|| owner_a.clone());

    let p_always = graph_rows::pair(&owner_a, &owner_b);
    let mut always_joined = Ordered::new();
    always_joined.insert(p_always.clone(), BTreeSet::from([layer.clone()]));
    let mut cond_joined = Ordered::new();
    cond_joined.insert(
        (p_always.clone(), layer.clone()),
        CondJoin {
            join_alts: BTreeSet::from([0usize]),
            orbit_not_joined: Ordered::new(),
            g_disjoint: "$g_disjoint".into(),
            site: "s0".into(),
        },
    );
    let joins = SiteJoins {
        always_joined,
        cond_joined,
    };

    let tokens = CondJoinTokens::inject(read, &mut found, &joins);
    assert!(
        tokens
            .joined_all
            .get(&p_always)
            .is_some_and(|ls| ls.contains(&layer))
    );
    assert!(found.footprints.iter().any(|f| {
        f.owner == owner_a && f.layer == layer && f.joins.contains("$site_joined.always.0")
    }));
    assert!(found.footprints.iter().any(|f| {
        f.owner == owner_a && f.layer == layer && f.joins.contains("$site_joined.cond.0")
    }));

    tokens.remove(&mut found);
    assert!(found.footprints.iter().any(|f| {
        f.owner == owner_a && f.layer == layer && f.joins.contains("$site_joined.always.0")
    }));
    assert!(
        !found
            .footprints
            .iter()
            .any(|f| f.joins.contains("$site_joined.cond.0"))
    );

    tokens.restore(&mut found);
    assert!(found.footprints.iter().any(|f| {
        f.owner == owner_a && f.layer == layer && f.joins.contains("$site_joined.cond.0")
    }));
}

#[test]
fn canonicalize_merged_runs_rewrites_trailing_segments_and_deduplicates_sides() {
    use crate::tests::request_testing::{pin, request, rich, segment, via};
    let mut m = rich("sky130A");
    let g = m.graph.get_or_insert_default();
    g.orders.clear();
    g.segments.clear();
    g.nodes.clear();
    let first_pin = m.pins[0].name.clone();
    g.nodes.push(pin(
        "p0",
        &first_pin,
        graph_rust_proto::ledare::routing::pin::NativeArea::OFF,
    ));
    g.nodes.push(via("v0", "m1", "m2", Some("p0"), None));
    g.nodes.push(via("v1", "m1", "m2", None, None));
    g.nodes.push(via("v2", "m1", "m2", None, None));
    g.segments
        .push(segment("h0", "m2", "v0", "v1", Direction::RIGHT, 0, false));
    g.segments
        .push(segment("h1", "m2", "v1", "v2", Direction::RIGHT, 0, false));

    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("tech");
    let mut decided = Decided {
        chosen: Ordered::new(),
        row_offsets: Ordered::new(),
        frame_offsets: Ordered::new(),
        gaps: None,
        orders: Vec::new(),
        apart: Vec::new(),
        levels: DecidedLevels::default(),
        bounds: DecidedBounds::default(),
        clusters: Clusters::default(),
        crossings: BTreeSet::from([Crossing {
            owner: "h1".into(),
            layer: "m2".into(),
            band: Band {
                statement: "s".into(),
                row: "r".into(),
                y0: 0,
                y1: 100,
                frame: String::new(),
            },
        }]),
        found: Found::of(Pass::Decide),
        sides: vec![
            SideDecided {
                side: SideTaken {
                    via: "vx".into(),
                    layer: "m2".into(),
                    other: "h0".into(),
                    relation: Relation::Above,
                    shape: None,
                },
                open: true,
            },
            SideDecided {
                side: SideTaken {
                    via: "vx".into(),
                    layer: "m2".into(),
                    other: "h1".into(),
                    relation: Relation::Above,
                    shape: None,
                },
                open: true,
            },
        ],
        point: Ordered::new(),
    };

    canonicalize_merged_runs(&req, &req.graph, &tech, &mut decided);
    assert_eq!(decided.sides.len(), 1);
    assert_eq!(decided.sides[0].side.other, "h0");
    assert_eq!(decided.crossings.len(), 1);
    assert_eq!(decided.crossings.iter().next().unwrap().owner, "h0");
}
