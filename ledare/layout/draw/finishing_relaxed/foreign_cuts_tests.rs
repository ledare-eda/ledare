// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The foreign cuts that the cell's metal reaches, with the readings and the
//! steps that finding them takes, and the cuts recorded in their order.

use super::*;
use crate::relaxed::tests::{counted, flat, r};

#[test]
fn a_cut_recorded_again_keeps_its_place_and_takes_the_last_value() {
    // As a dict of the Python's holds them, by layer, net and rectangle
    // (commit 3dfeab420, which indexed them).
    let cut = |net: &str, x0: i64, scope: &str| Flat {
        layer: "via1".into(),
        rect: Rect::new(x0, 0, x0 + 260, 260),
        net: net.into(),
        source: 0,
        relaxed_strip: false,
        scope: scope.into(),
    };
    let mut recorded = Recorded::default();
    recorded.put(&cut("a", 0, "first"));
    recorded.put(&cut("b", 0, ""));
    recorded.put(&cut("a", 500, ""));
    recorded.put(&cut("a", 0, "again"));
    assert!(recorded.holds(&cut("b", 0, "other")));
    assert!(!recorded.holds(&cut("b", 500, "")));
    let held: Vec<(&str, i64, &str)> = recorded
        .cuts
        .iter()
        .map(|c| (c.net.as_str(), c.rect.x0, c.scope.as_str()))
        .collect();
    assert_eq!(held, [("a", 0, "again"), ("b", 0, ""), ("a", 500, "")]);
}

#[test]
fn foreign_cut_index_includes_poly_contacts_and_is_linear_on_shared_net() {
    use pdk_rust_proto::ledare::{Cut, Layer, LayoutRules, Pdk, Rule};

    let layer = |name: &str| Layer {
        name: name.to_string(),
        ..Default::default()
    };
    let pdk = Pdk {
        name: "p".to_string(),
        grid_nm: 5,
        layout: LayoutRules {
            layers: vec![
                layer("poly"),
                layer("contact"),
                layer("m1"),
                layer("via1"),
                layer("m2"),
            ],
            // `poly` is intentionally absent from `metals`, matching GF180MCU D.
            metals: vec!["m1".into(), "m2".into()],
            cuts: vec![
                Cut {
                    name: "contact".into(),
                    below: vec!["poly".into()],
                    above: "m1".into(),
                    end_pad_layers: vec!["poly".into()],
                    size_nm: 220,
                    ..Default::default()
                },
                Cut {
                    name: "via1".into(),
                    below: vec!["m1".into()],
                    above: "m2".into(),
                    end_pad_layers: vec!["m1".into(), "m2".into()],
                    size_nm: 260,
                    ..Default::default()
                },
            ],
            rules: vec![Rule {
                layer: "m1".into(),
                other: "via1".into(),
                enclosure_nm: Some(0),
                end_enclosure_nm: Some(60),
                ..Default::default()
            }],
            relaxed_enclosure_percent: Some(10),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let tech = tech::Tech::new(pdk).expect("tech");
    let generated = Source::GENERATED as i32;

    // 1. A foreign contact on `poly` is indexed for `EndPads` even though
    // `poly` is not in `layout.metals`, and is discovered by an own `poly`
    // shape at its far station (500 nm away, not overlapping the contact).
    let contact = Flat {
        source: generated,
        scope: "X1".into(),
        ..flat("contact", r(-110, -110, 110, 110), "g")
    };
    let mut index = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        std::slice::from_ref(&contact),
        &Recorded::default(),
    )
    .expect("build EndPads index");
    let own_poly = flat("poly", r(-180, 200, 180, 1000), "g");
    let found = index.discover_all(&tech, &[own_poly]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].layer, "contact");
    assert_eq!(found[0].rect, contact.rect);

    // 2. Sparse shared-net array: 2,000 foreign via1 cuts on `vss` spaced 5 um
    // apart, queried by 200 own `m1` shapes spaced 50 um apart (400,000 pairs
    // naively). Spatial discovery returns the exact matches in O(own shapes).
    let foreign_cuts: Vec<Flat> = (0..2_000_i64)
        .map(|i| {
            let x = i * 5_000;
            Flat {
                source: generated,
                scope: format!("X{i}"),
                ..flat("via1", r(x - 130, -130, x + 130, 130), "vss")
            }
        })
        .collect();
    let own_shapes: Vec<Flat> = (0..200_i64)
        .map(|k| {
            let x = k * 50_000;
            flat("m1", r(x - 140, -140, x + 140, 140), "vss")
        })
        .collect();
    for reading in [
        relaxed_fill::Reading::Enclosures,
        relaxed_fill::Reading::EndPads,
    ] {
        let mut idx = ForeignCutIndex::build(&tech, reading, &foreign_cuts, &Recorded::default())
            .expect("build shared-net index");
        let (found, inspected) =
            counted(&FOREIGN_CUTS_READ, || idx.discover_all(&tech, &own_shapes));
        let expected: Vec<Rect> = (0..200_i64)
            .map(|k| {
                let x = k * 50_000;
                r(x - 130, -130, x + 130, 130)
            })
            .collect();
        let got: Vec<Rect> = found.iter().map(|c| c.rect).collect();
        assert_eq!(got, expected, "reading {reading:?}");
        assert!(
            inspected < 2_000,
            "expected O(own shapes) inspections for {reading:?}, got {inspected}"
        );
    }

    // 3. `affected` returns a foreign cut already enrolled via one conductor
    // (m2) when a later pad lands on its other conductor (m1).
    let shared_via = Flat {
        source: generated,
        scope: "X1".into(),
        ..flat("via1", r(-130, -130, 130, 130), "p")
    };
    let mut multi = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        std::slice::from_ref(&shared_via),
        &Recorded::default(),
    )
    .expect("build multi-conductor index");
    let first = multi.discover_all(&tech, &[flat("m2", r(-190, -190, 190, 190), "p")]);
    assert_eq!(first.len(), 1);
    let second = multi.affected("p", "m1", &r(-700, -140, -500, 140));
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].rect, shared_via.rect);

    // 4. Dense foreign metal on a shared net:
    //    (a) 2,000 coincident/overlapping foreign metal shapes + foreign cuts
    //        must build the bridge tracker without quadratic pair scans.
    let mut dense_coincident: Vec<Flat> = Vec::with_capacity(2_002);
    dense_coincident.push(Flat {
        source: generated,
        scope: "X0".into(),
        ..flat("via1", r(-130, -130, 130, 130), "vss")
    });
    for i in 0..2_000_i64 {
        dense_coincident.push(Flat {
            source: Source::BLOCK as i32,
            scope: format!("X{i}"),
            ..flat("m1", r(-200, -200, 200, 200), "vss")
        });
    }
    // One second distinct foreign piece so the tracker builds its index.
    dense_coincident.push(Flat {
        source: Source::BLOCK as i32,
        scope: "X_far".into(),
        ..flat("m1", r(10_000, -200, 10_400, 200), "vss")
    });
    let mut coincident_idx = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        &dense_coincident,
        &Recorded::default(),
    )
    .expect("build coincident bridge index");
    let (_, coincident_steps) = counted(&BRIDGE_STEPS, || {
        coincident_idx.discover_all(&tech, &[flat("m1", r(200, -140, 10_000, 140), "vss")])
    });
    assert!(
        coincident_steps < 100,
        "coincident foreign metal should deduplicate before component building, got {coincident_steps}"
    );

    //    (b) 2,000 disconnected foreign metal strips (each with a cut) touched
    //        by a single long own rail must deduplicate roots in O(N), not O(N^2).
    let n_strips = 2_000_i64;
    let mut dense_strips: Vec<Flat> = Vec::with_capacity((2 * n_strips) as usize);
    for i in 0..n_strips {
        let x = i * 2_000;
        dense_strips.push(Flat {
            source: generated,
            scope: format!("X{i}"),
            ..flat("via1", r(x - 130, 2_500 - 130, x + 130, 2_500 + 130), "vss")
        });
        dense_strips.push(Flat {
            source: Source::BLOCK as i32,
            scope: format!("X{i}"),
            ..flat("m1", r(x - 140, 0, x + 140, 2_700), "vss")
        });
    }
    let mut strips_idx = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        &dense_strips,
        &Recorded::default(),
    )
    .expect("build disconnected-strips bridge index");
    let (bridged_cuts, bridge_steps) = counted(&BRIDGE_STEPS, || {
        strips_idx.discover_all(
            &tech,
            &[flat("m1", r(-140, -280, n_strips * 2_000, 0), "vss")],
        )
    });
    assert_eq!(
        bridged_cuts.len(),
        n_strips as usize,
        "own rail bridging all 2,000 foreign strips must enroll all 2,000 cuts"
    );
    assert!(
        bridge_steps < 200_000,
        "expected O(N log N) bridge steps for 2,000 disconnected strips, got {bridge_steps}"
    );

    //    (c) Chain of N - 1 separate parent bridges joining N = 2,000 disjoint
    //        foreign strips one at a time must emit each cut once in O(N) total
    //        cut-list work rather than Θ(N^2) repeated sort/clone.
    let chain_bridges: Vec<Flat> = (0..(n_strips - 1))
        .map(|i| {
            let x0 = i * 2_000 + 140;
            let x1 = (i + 1) * 2_000 - 140;
            flat("m1", r(x0, 0, x1, 280), "vss")
        })
        .collect();
    let mut chain_idx = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        &dense_strips,
        &Recorded::default(),
    )
    .expect("build bridge-chain index");
    let (chain_cuts, chain_steps) = counted(&BRIDGE_STEPS, || {
        chain_idx.discover_all(&tech, &chain_bridges)
    });
    assert_eq!(
        chain_cuts.len(),
        n_strips as usize,
        "bridge chain joining 2,000 strips one by one must enroll all 2,000 cuts"
    );
    assert!(
        chain_steps < 200_000,
        "expected O(N log N) bridge + cut-list steps for 1,999-bridge chain, got {chain_steps}"
    );
}
