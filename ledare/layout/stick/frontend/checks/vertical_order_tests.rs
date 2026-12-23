// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of when the vertical order is built, and how its size grows.

use crate::tests::fixtures::{schema, schematic, unset};
use crate::*;

#[test]
fn vertical_order_is_lazy_on_single_frame_and_linear_at_1000_tracks() {
    // Re-review P3 (`bench/tracks-1000.stk`):
    // 1. On a 1,000-track single-frame diagram, `VerticalOrder` is never built
    //    (0 edges, 0 cached anchors).
    // 2. On a 1,000-track two-frame diagram with a foreign-only column,
    //    `VerticalOrder` stays linear in graph size (`O(T)` track-layer hub
    //    edges instead of `O(T^2)`), caches reachability only for the foreign
    //    column's anchor (`<= 2` anchors instead of 1,000+), and still proves
    //    exact separation for tracks above the `top_to_bottom` pivot while binding
    //    unresolved tracks below it.
    let facts = Facts {
        module: schematic(&["vss", "sig"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    const N: usize = 1000;

    let mut single =
        String::from("layout(\n    frames = [\n        frame(\n            columns = [\n");
    for i in 0..N {
        single.push_str(&format!(
            "                c{i:04} := column(net(\"vss\")),\n"
        ));
    }
    single.push_str("                left_end(ground),\n                right_end(ground),\n            ],\n            rows = [\n");
    for i in 0..N {
        single.push_str(&format!(
            "                t{i:04} := track(wire(net(\"vss\"), c{i:04}, to = \"right\")),\n"
        ));
    }
    single.push_str(
        "                ground := rail(net(\"vss\")),\n            ],\n        ),\n    ],\n)\n",
    );

    let doc_single = read(&single, &schema()).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let vals_single = evaluate(&doc_single, &unset(), pdk.clone()).unwrap();
    let sw_single = switches(&doc_single, &unset(), pdk.clone());
    let var_single = resolve(&doc_single, &sw_single, &vals_single, &facts).unwrap();
    let ix_single = crate::checks::Index::new(&var_single, &facts);
    assert!(!ix_single.vertical_built());
    assert_eq!(ix_single.vertical_edge_count(), 0);
    assert_eq!(ix_single.vertical_cached_anchors(), 0);

    // Two-frame 1,000-track diagram with one foreign-only column separated
    // below `t0500` via `top_to_bottom(v0500, v_f, layers = ["m3"])`.
    let mut multi = String::from(
        "layout(\n    frames = [\n        frame(\n            columns = [\n                f_col := column(net(\"sig\")),\n",
    );
    for i in 0..N {
        multi.push_str(&format!(
            "                c{i:04} := column(net(\"vss\")),\n"
        ));
    }
    multi.push_str("                left_end(ground),\n                right_end(ground),\n            ],\n            rows = [\n");
    for i in 0..N {
        if i == 500 {
            multi.push_str(
                "                t0500 := track(wire(net(\"vss\"), v0500 := via(c0500), to = \"right\")),\n",
            );
        } else {
            multi.push_str(&format!(
                "                t{i:04} := track(wire(net(\"vss\"), c{i:04}, to = \"right\")),\n"
            ));
        }
    }
    multi.push_str("                ground := rail(net(\"vss\")),\n            ],\n        ),\n");
    multi.push_str(
        "        frame(\n\
             columns = [left_end(r2), right_end(r2)],\n\
             rows = [\n\
                 r2 := rail(net(\"vss\")),\n\
                 t_f := track(wire(net(\"sig\"), v_f := via(f_col), to = \"right\")),\n\
             ],\n\
         ),\n\
     ],\n\
     align = \"top\",\n\
     statements = [\n\
         top_to_bottom(v0500, v_f, layers = [\"m3\"]),\n\
     ],\n\
 )\n",
    );

    let doc_multi = read(&multi, &schema()).unwrap();
    let vals_multi = evaluate(&doc_multi, &unset(), pdk.clone()).unwrap();
    let sw_multi = switches(&doc_multi, &unset(), pdk);
    let var_multi = resolve(&doc_multi, &sw_multi, &vals_multi, &facts).unwrap();
    let ix_multi = crate::checks::Index::new(&var_multi, &facts);
    assert!(ix_multi.vertical_built());
    // Linear O(N) edges (hub chain + wire/via/band edges ~ 8*N), nowhere near
    // quadratic O(N^2) (~500,000).
    assert!(
        ix_multi.vertical_edge_count() < 15_000,
        "expected linear vertical edge count at N={N}, got {}",
        ix_multi.vertical_edge_count()
    );
    // Reachability cached only at `f_col`'s single foreign station anchor.
    assert!(
        ix_multi.vertical_cached_anchors() <= 2,
        "expected O(1) cached BFS anchors at N={N}, got {}",
        ix_multi.vertical_cached_anchors()
    );
    // Exact semantic split: `c0000..=c0500` are strictly above `v_f` (no
    // `Bound::Columns`), while `c0501..c1000` remain unresolved (bound).
    let f_id = variant::Id(
        var_multi
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("f_col"))
            .unwrap() as u32,
    );
    let bound_against_f: usize = ix_multi
        .column_pairs
        .iter()
        .filter(|(l, _, _)| *l == f_id)
        .count();
    assert_eq!(bound_against_f, N - 501);
}
