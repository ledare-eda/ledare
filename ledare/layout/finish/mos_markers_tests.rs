// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `mos_markers::problems`: every finished-cell marker geometry
//! check (enclosure shortfall, diff/poly crossing, nwell crossing, outside
//! space, incompatible markers over empty space, invalid gate marker set,
//! connected nwell mixed PMOS gates, and substrate tap exemption).

use buffa::Message;
use pdk_rust_proto::ledare::{
    GdsLayer, Layer, MarkerLayer, MarkerSpace, MosClassLayout, MosMarker, Pdk, Rule,
};

use super::*;

fn base_gf180() -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("GF180MCUD rlocation");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} not in runfiles"));
    Pdk::decode_from_slice(&std::fs::read(file).expect("descriptor bytes")).expect("decodes")
}

/// gf180mcuD fixture with Dualgate (`thick_oxide`) plus multi-marker classes
/// (`class_a`: [mark_a], `class_ab`: [mark_a, mark_b], `class_c`: [mark_c]).
fn fixture_tech() -> Tech {
    let mut pdk = base_gf180();
    let template = pdk
        .device_classes
        .iter()
        .find(|d| d.name == "thick_oxide")
        .expect("thick_oxide class")
        .clone();
    for extra in ["class_a", "class_ab", "class_c"] {
        let mut dev = template.clone();
        dev.name = extra.to_string();
        pdk.device_classes.push(dev);
    }
    let layout = pdk.layout.get_or_insert_default();
    // The fixture states Dualgate's figures of its own, in place of the
    // shipped descriptor's.
    layout.layers.retain(|l| l.name != "dualgate");
    layout.mos_markers.clear();
    let add_layer = |layers: &mut Vec<Layer>, name: &str, gds: i32, space: i64| {
        layers.push(Layer {
            name: name.to_string(),
            gds: buffa::MessageField::some(GdsLayer {
                layer: gds,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: 440,
            min_space_nm: space,
            ..Default::default()
        });
    };
    add_layer(&mut layout.layers, "dualgate", 55, 440);
    add_layer(&mut layout.layers, "mark_a", 201, 400);
    add_layer(&mut layout.layers, "mark_b", 202, 500);
    add_layer(&mut layout.layers, "mark_c", 203, 600);

    layout.mos_markers.push(MosMarker {
        layer: "dualgate".to_string(),
        diffusion_enclosure_nm: 320,
        poly_enclosure_nm: 220,
        own_wells: true,
        layers: vec![
            MarkerLayer {
                name: "nwell".to_string(),
                min_space_nm: 1700,
                ..Default::default()
            },
            MarkerLayer {
                name: "diff".to_string(),
                min_width_nm: 300,
                min_space_nm: 360,
                ..Default::default()
            },
        ],
        rules: vec![Rule {
            layer: "poly".to_string(),
            other: "diff".to_string(),
            space_nm: Some(300),
            ..Default::default()
        }],
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 240,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 240,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 240,
                ..Default::default()
            },
        ],
        uncontacted_nm: 400,
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_a".to_string(),
        diffusion_enclosure_nm: 350,
        poly_enclosure_nm: 150,
        own_wells: true,
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 250,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 250,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 250,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_b".to_string(),
        diffusion_enclosure_nm: 200,
        poly_enclosure_nm: 300,
        own_wells: false,
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 220,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 220,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 220,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_c".to_string(),
        diffusion_enclosure_nm: 260,
        poly_enclosure_nm: 200,
        own_wells: true,
        outside: vec![
            MarkerSpace {
                layer: "diff".to_string(),
                space_nm: 200,
                ..Default::default()
            },
            MarkerSpace {
                layer: "poly".to_string(),
                space_nm: 200,
                ..Default::default()
            },
            MarkerSpace {
                layer: "nwell".to_string(),
                space_nm: 200,
                ..Default::default()
            },
        ],
        ..Default::default()
    });

    layout.mos_classes = vec![
        MosClassLayout {
            device_class: "core".to_string(),
            markers: vec![],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "thick_oxide".to_string(),
            markers: vec!["dualgate".to_string()],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "class_a".to_string(),
            markers: vec!["mark_a".to_string()],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "class_ab".to_string(),
            markers: vec!["mark_a".to_string(), "mark_b".to_string()],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "class_c".to_string(),
            markers: vec!["mark_c".to_string()],
            ..Default::default()
        },
    ];
    Tech::new(pdk).expect("valid fixture tech")
}

fn s<'a>(layer: &'a str, x0: i64, y0: i64, x1: i64, y1: i64, net: &'a str) -> Shape<'a> {
    Shape {
        layer,
        rect: Rect::new(x0, y0, x1, y1),
        net,
    }
}

#[test]
fn valid_marked_pmos_with_flush_nwell_passes() {
    let tech = fixture_tech();
    // Dualgate band flush with nwell edge (0..2000 x 0..2000); diff enclosed
    // by 400 >= 320; poly enclosed by 250 >= 220.
    let shapes = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("nwell", 0, 0, 2000, 2000, "vdd"),
        s("diff", 400, 500, 1600, 1500, "d"),
        s("poly", 800, 250, 1200, 1750, "g"),
    ];
    assert_eq!(problems(&tech, &shapes).unwrap(), Vec::<String>::new());
}

#[test]
fn enclosure_shortfall_names_shape_and_exact_shortfall() {
    let tech = fixture_tech();
    // Diff inside dualgate with left margin 300 < 320 (shortfall 20 nm);
    // poly inside with bottom margin 200 < 220 (shortfall 20 nm).
    let shapes = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("diff", 300, 500, 1600, 1500, "d"),
        s("poly", 800, 200, 1200, 1750, "g"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    assert_eq!(found.len(), 2, "got: {found:?}");
    assert!(
        found[0].contains("diff") && found[0].contains("by 20 nm"),
        "{}",
        found[0]
    );
    assert!(
        found[1].contains("poly") && found[1].contains("by 20 nm"),
        "{}",
        found[1]
    );
}

#[test]
fn diff_poly_and_nwell_crossing_band_edge_are_reported() {
    let tech = fixture_tech();
    let shapes = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("nwell", -100, 0, 2000, 2000, "vdd"),
        s("diff", 400, 500, 2100, 1500, "d"),
        s("poly", 800, -50, 1200, 1750, "g"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    assert!(
        found
            .iter()
            .any(|m| m.contains("diffusion") && m.contains("crosses")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|m| m.contains("poly") && m.contains("crosses")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|m| m.contains("nwell") && m.contains("crosses")),
        "{found:?}"
    );
}

#[test]
fn outside_shape_nearer_than_marker_space_is_reported() {
    let tech = fixture_tech();
    // Outside diff 235 nm from dualgate (< 240 nm); outside poly 240 nm (>= 240 nm).
    let shapes = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("diff", 2235, 500, 2600, 1500, "d"),
        s("poly", 2240, 250, 2600, 1750, "g"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    assert_eq!(found.len(), 1, "got: {found:?}");
    assert!(
        found[0].contains("diff") && found[0].contains("235 nm") && found[0].contains("240 nm"),
        "{}",
        found[0]
    );
}

#[test]
fn incompatible_markers_overlapping_over_empty_space_are_reported() {
    let tech = fixture_tech();
    // mark_a and mark_c are incompatible (max min_space = 600 nm), overlapping over empty space.
    let overlapping = vec![
        s("mark_a", 0, 0, 1000, 1000, ""),
        s("mark_c", 500, 0, 1500, 1000, ""),
    ];
    let found = problems(&tech, &overlapping).unwrap();
    assert_eq!(found.len(), 1, "got: {found:?}");
    assert!(
        found[0].contains("incompatible")
            && found[0].contains("mark_a")
            && found[0].contains("mark_c")
            && found[0].contains("600 nm"),
        "{}",
        found[0]
    );

    // 595 nm apart (< 600 nm) fails; 600 nm apart passes.
    let too_close = vec![
        s("mark_a", 0, 0, 1000, 1000, ""),
        s("mark_c", 1595, 0, 2595, 1000, ""),
    ];
    assert_eq!(problems(&tech, &too_close).unwrap().len(), 1);

    let at_space = vec![
        s("mark_a", 0, 0, 1000, 1000, ""),
        s("mark_c", 1600, 0, 2600, 1000, ""),
    ];
    assert_eq!(problems(&tech, &at_space).unwrap(), Vec::<String>::new());

    // Compatible markers mark_a and mark_b may overlap.
    let compatible = vec![
        s("mark_a", 0, 0, 1000, 1000, ""),
        s("mark_b", 0, 0, 1000, 1000, ""),
    ];
    assert_eq!(problems(&tech, &compatible).unwrap(), Vec::<String>::new());
}

#[test]
fn gate_under_invalid_marker_combination_is_reported() {
    let tech = fixture_tech();
    // Gate under mark_b alone (no mos_classes entry has {mark_b}).
    let shapes = vec![
        s("mark_b", 0, 0, 2000, 2000, ""),
        s("diff", 400, 500, 1600, 1500, "d"),
        s("poly", 800, 350, 1200, 1650, "g"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    assert_eq!(found.len(), 1, "got: {found:?}");
    assert!(
        found[0].contains("gate")
            && found[0].contains("mark_b")
            && found[0].contains("no MOSFET class"),
        "{}",
        found[0]
    );
}

#[test]
fn connected_nwell_with_mixed_pmos_gates_breaks_own_wells() {
    let tech = fixture_tech();
    // One connected nwell holding a dualgate PMOS gate and an outside PMOS gate.
    let shapes = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("nwell", 0, 0, 5000, 2000, "vdd"),
        s("diff", 400, 500, 1600, 1500, "d1"),
        s("poly", 800, 250, 1200, 1750, "g1"),
        s("diff", 3000, 500, 4200, 1500, "d2"),
        s("poly", 3400, 250, 3800, 1750, "g2"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    assert!(
        found.iter().any(|m| m.contains("connected nwell")
            && m.contains("PMOS gates")
            && m.contains("dualgate")),
        "{found:?}"
    );
}

#[test]
fn substrate_tap_is_excepted_from_enclosure_and_crossing_but_not_outside_space() {
    let tech = fixture_tech();
    // Substrate tap (tap outside nwell) inside with 0 margin AND crossing edge -> passes.
    let exempted = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("tap", 0, 100, 400, 500, "vss"),
        s("tap", 1800, 100, 2200, 500, "vss"),
    ];
    assert_eq!(problems(&tech, &exempted).unwrap(), Vec::<String>::new());

    // Well tap (tap inside nwell) crossing edge -> refused!
    let well_tap = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("nwell", 0, 0, 2000, 2000, "vdd"),
        s("tap", 100, 100, 500, 500, "vdd"),
    ];
    let found = problems(&tech, &well_tap).unwrap();
    assert_eq!(found.len(), 1, "well tap must obey enclosure: {found:?}");
    assert!(found[0].contains("tap") && found[0].contains("by 220 nm"));

    // Substrate tap wholly outside dualgate at 200 nm (< 240 nm) -> refused!
    let outside_ptap = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("tap", 2200, 100, 2600, 500, "vss"),
    ];
    let found = problems(&tech, &outside_ptap).unwrap();
    assert_eq!(
        found.len(),
        1,
        "outside substrate tap must keep outside space: {found:?}"
    );
    assert!(found[0].contains("tap") && found[0].contains("200 nm"));
}

#[test]
fn poly_gds_alias_resistor_is_checked_for_crossing_enclosure_and_outside_space() {
    let tech = fixture_tech();
    assert!(
        spacing::one_gds(&tech, "resistor", "poly"),
        "gf180mcuD fixture resistor must share poly's GDS layer (30/0)"
    );

    // 1. Resistor straddling a Dualgate band edge is caught as crossing.
    let crossing = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("resistor", 800, -100, 1200, 1000, "r"),
    ];
    let found = problems(&tech, &crossing).unwrap();
    assert_eq!(
        found.len(),
        1,
        "crossing resistor must be caught: {found:?}"
    );
    assert!(
        found[0].contains("resistor")
            && found[0].contains("crosses")
            && found[0].contains("dualgate"),
        "{}",
        found[0]
    );

    // 2. Resistor wholly inside Dualgate but short of poly_enclosure_nm (200 < 220 -> 20 nm short).
    let under_enclosed = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("resistor", 800, 200, 1200, 1500, "r"),
    ];
    let found = problems(&tech, &under_enclosed).unwrap();
    assert_eq!(
        found.len(),
        1,
        "under-enclosed resistor must be caught: {found:?}"
    );
    assert!(
        found[0].contains("resistor")
            && found[0].contains("by 20 nm")
            && found[0].contains("dualgate"),
        "{}",
        found[0]
    );

    // 3. Resistor outside Dualgate nearer than poly outside space (200 < 240).
    let too_close_outside = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("resistor", 2200, 500, 2600, 1500, "r"),
    ];
    let found = problems(&tech, &too_close_outside).unwrap();
    assert_eq!(
        found.len(),
        1,
        "outside resistor within poly outside space must be caught: {found:?}"
    );
    assert!(
        found[0].contains("resistor") && found[0].contains("200 nm"),
        "{}",
        found[0]
    );

    // 4. Resistor wholly inside Dualgate with full poly_enclosure_nm (220 nm) passes.
    let enclosed = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("resistor", 800, 220, 1200, 1780, "r"),
    ];
    assert_eq!(problems(&tech, &enclosed).unwrap(), Vec::<String>::new());
}

#[test]
fn disjoint_bands_on_same_marker_enforce_outside_space_against_neighboring_band() {
    let mut pdk = base_gf180();
    let layout = pdk.layout.get_or_insert_default();
    // The fixture states Dualgate's figures of its own, in place of the
    // shipped descriptor's.
    layout.layers.retain(|l| l.name != "dualgate");
    layout.mos_markers.clear();
    layout.layers.push(Layer {
        name: "dualgate".into(),
        gds: buffa::MessageField::some(GdsLayer {
            layer: 55,
            datatype: 0,
            ..Default::default()
        }),
        min_width_nm: 440,
        min_space_nm: 440,
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "dualgate".into(),
        diffusion_enclosure_nm: 150,
        poly_enclosure_nm: 150,
        outside: ["diff", "poly", "nwell"]
            .into_iter()
            .map(|l| MarkerSpace {
                layer: l.into(),
                space_nm: 500,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    layout.mos_classes = vec![
        MosClassLayout {
            device_class: "core".into(),
            markers: vec![],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "thick_oxide".into(),
            markers: vec!["dualgate".into()],
            ..Default::default()
        },
    ];
    let tech = Tech::new(pdk).expect("valid disjoint-band tech");

    // Poly sits wholly inside Band 1 with >= 150 nm enclosure (Checks 1–2 pass),
    // yet stands 400 nm from disjoint Band 2 (< 500 nm outside space) -> Check 4 catches it.
    let poly_too_close = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("dualgate", 2250, 0, 4250, 2000, ""),
        s("poly", 1650, 500, 1850, 1500, "g"),
    ];
    let found = problems(&tech, &poly_too_close).unwrap();
    assert_eq!(found.len(), 1, "expected outside-space finding: {found:?}");
    assert!(
        found[0].contains("poly") && found[0].contains("400 nm") && found[0].contains("dualgate"),
        "{}",
        found[0]
    );

    // Moving Band 2 out to x0 = 2350 (500 nm away) clears Check 4.
    let poly_clear = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("dualgate", 2350, 0, 4350, 2000, ""),
        s("poly", 1650, 500, 1850, 1500, "g"),
    ];
    assert_eq!(problems(&tech, &poly_clear).unwrap(), Vec::<String>::new());

    // Non-substrate-tap diffusion inside Band 1 is also checked against disjoint Band 2.
    let diff_too_close = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("dualgate", 2250, 0, 4250, 2000, ""),
        s("nplus", 1500, 300, 1950, 1700, ""),
        s("diff", 1650, 500, 1850, 1500, "s"),
    ];
    let found = problems(&tech, &diff_too_close).unwrap();
    assert_eq!(
        found.len(),
        1,
        "expected diff outside-space finding: {found:?}"
    );
    assert!(
        found[0].contains("diff") && found[0].contains("400 nm") && found[0].contains("dualgate"),
        "{}",
        found[0]
    );
    let diff_clear = vec![
        s("dualgate", 0, 0, 2000, 2000, ""),
        s("dualgate", 2350, 0, 4350, 2000, ""),
        s("nplus", 1500, 300, 1950, 1700, ""),
        s("diff", 1650, 500, 1850, 1500, "s"),
    ];
    assert_eq!(problems(&tech, &diff_clear).unwrap(), Vec::<String>::new());
}

#[test]
fn a_well_across_bands_of_a_marker_without_own_wells_is_decided_band_by_band() {
    let tech = fixture_tech();
    // mark_b keeps no wells of its own and gives a space to n-wells. One
    // well holds the diffusion under the first band and runs on across the
    // second, holding nothing under it: refused at the second band alone.
    let shapes = vec![
        s("mark_b", 0, 0, 2000, 2000, ""),
        s("mark_b", 4000, 0, 6000, 2000, ""),
        s("nwell", -1000, 300, 5000, 1700, "vdd"),
        s("diff", 400, 500, 1600, 1500, "d"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    let crossing: Vec<_> = found
        .iter()
        .filter(|m| m.contains("crosses MOSFET marker mark_b"))
        .collect();
    assert_eq!(crossing.len(), 1, "{found:?}");
    assert!(
        crossing[0].contains("holds none of the diffusion under it")
            && crossing[0].contains("at (4, 0)-(6, 2) um"),
        "{found:?}"
    );

    // The same well held to the first band alone: it crosses that band,
    // covering the diffusion under it, and passes.
    let shapes = vec![
        s("mark_b", 0, 0, 2000, 2000, ""),
        s("nwell", -1000, 300, 1800, 1700, "vdd"),
        s("diff", 400, 500, 1600, 1500, "d"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    assert!(
        !found
            .iter()
            .any(|m| m.contains("nwell") && m.contains("mark_b")),
        "{found:?}"
    );

    // A well of rows outside the band's run clipping it, holding nothing
    // under it: refused.
    let shapes = vec![
        s("mark_b", 0, 0, 2000, 2000, ""),
        s("nwell", 1800, 300, 4000, 1700, "vdd"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    assert!(
        found
            .iter()
            .any(|m| m.contains("crosses MOSFET marker mark_b")
                && m.contains("holds none of the diffusion under it")),
        "{found:?}"
    );
}

#[test]
fn a_well_that_clips_a_bands_diffusion_holds_none_of_it() {
    let tech = fixture_tech();
    // mark_b's band covers a row's diffusion, which an unrelated well clips
    // by a sliver as it runs on across the band's edge: it covers none of
    // the diffusion under the band, and is refused.
    let shapes = vec![
        s("mark_b", 0, 0, 2000, 2000, ""),
        s("diff", 400, 500, 1600, 1500, "d"),
        s("nwell", 1500, 300, 4000, 1700, "vdd"),
    ];
    let found = problems(&tech, &shapes).unwrap();
    assert!(
        found
            .iter()
            .any(|m| m.contains("crosses MOSFET marker mark_b")
                && m.contains("holds none of the diffusion under it")),
        "{found:?}"
    );
}
