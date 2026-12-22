// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rules read from the two real PDKs' descriptors, and same-layer joins and
//! cut enclosures at exact coordinates.

use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;

use crate::rules::{WiringRules, rect_enclosed_in_region, same_layer_join_witness};
use crate::testing::reg;

fn load_pdk(env_var: &str) -> Pdk {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let rel = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env {env_var}"));
    let path = rf.rlocation(&rel).expect("rlocation");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    build_decode::decode(&bytes).expect("decode Pdk")
}

#[test]
fn wiring_rules_loads_gf180_and_sky130_min_widths_and_asymmetric_cut_enclosures() {
    let gf = WiringRules::from_pdk(&load_pdk("GF180MCUD"));
    assert_eq!(gf.min_width_nm("m1"), 230);
    assert_eq!(gf.min_width_nm("m2"), 280);
    assert_eq!(gf.min_width_nm("m3"), 280);
    assert!(gf.is_cut("via2"));
    assert!(gf.is_conductor("m2"));
    assert!(gf.is_conductor("diff"));
    let (gf_sides, gf_ends) = gf.cut_enclosure("m3", "via3");
    assert!(
        gf_sides >= 10 && gf_ends > gf_sides,
        "gf180 m3/via3 ({gf_sides}, {gf_ends})"
    );

    let sky = WiringRules::from_pdk(&load_pdk("SKY130A"));
    assert_eq!(sky.min_width_nm("m1"), 140);
    assert_eq!(sky.min_width_nm("m2"), 140);
    assert_eq!(sky.min_width_nm("m3"), 300);
    assert!(sky.is_cut("via2"));
    assert!(sky.is_conductor("li"));
    let (sky_sides, sky_ends) = sky.cut_enclosure("m3", "via3");
    assert!(
        sky_sides >= 60 && sky_ends > sky_sides,
        "sky130 m3/via3 ({sky_sides}, {sky_ends})"
    );
}

#[test]
fn same_layer_join_exact_cross_section_cases() {
    // Full-width vertical abutting seam (len = 200 >= 200).
    let a = reg(&[(0, 0, 100, 200)]);
    let b = reg(&[(100, 0, 200, 200)]);
    let w = same_layer_join_witness(&a, &b, 200).expect("abutting vertical seam passes");
    assert_eq!(w.length_nm, 200);
    assert_eq!((w.x0, w.x1, w.y0, w.y1), (100, 100, 0, 200));

    // Full-width horizontal abutting seam.
    let ah = reg(&[(0, 0, 200, 100)]);
    let bh = reg(&[(0, 100, 200, 200)]);
    let wh = same_layer_join_witness(&ah, &bh, 200).expect("abutting horizontal seam passes");
    assert_eq!(wh.length_nm, 200);
    assert_eq!((wh.x0, wh.x1, wh.y0, wh.y1), (0, 200, 100, 100));

    // Shallow full-width T join (10 nm overlap depth x 200 nm width).
    let t_stem = reg(&[(0, 0, 110, 200)]);
    let t_bar = reg(&[(100, -100, 300, 300)]);
    let wt = same_layer_join_witness(&t_stem, &t_bar, 200).expect("shallow full-width T passes");
    assert_eq!(wt.length_nm, 200);

    // Subdivided abutting wire (two 100 nm halves forming one 200 nm seam).
    let sub_a = reg(&[(0, 0, 100, 100), (0, 100, 100, 200)]);
    assert!(same_layer_join_witness(&sub_a, &b, 200).is_some());

    // Corner touch (len = 0) rejected.
    let c1 = reg(&[(0, 0, 100, 100)]);
    let c2 = reg(&[(100, 100, 200, 200)]);
    assert!(same_layer_join_witness(&c1, &c2, 200).is_none());
    assert!(same_layer_join_witness(&c1, &c2, 1).is_none());

    // Narrow corner clip (50 nm x 50 nm < 200 nm) rejected.
    let clip1 = reg(&[(0, 0, 150, 150)]);
    let clip2 = reg(&[(100, 100, 300, 300)]);
    assert!(same_layer_join_witness(&clip1, &clip2, 200).is_none());

    // Two disconnected spans (120 nm + 120 nm = 240 nm >= 200 nm, gap 20 nm) MUST NOT sum.
    let split = reg(&[(0, 0, 100, 120), (0, 140, 100, 260)]);
    let solid = reg(&[(100, 0, 200, 260)]);
    assert!(same_layer_join_witness(&split, &solid, 200).is_none());

    // Checkerboard corner-touching stairs must NOT sum across a 0-width point.
    let stair = reg(&[(0, 0, 100, 120), (100, 120, 200, 240)]);
    let plate = reg(&[(0, 0, 200, 240)]);
    assert!(same_layer_join_witness(&stair, &plate, 200).is_none());
}

#[test]
fn cut_enclosure_accepts_both_asymmetric_orientations_and_rejects_notch() {
    // Cut 100x100 at [100, 200]x[100, 200], sides=20, ends=50:
    // horizontal needs [50, 250]x[80, 220]; vertical needs [80, 220]x[50, 250].
    let cut = Rect::new(100, 100, 200, 200);
    assert!(rect_enclosed_in_region(
        &reg(&[(50, 80, 250, 220)]),
        &cut,
        20,
        50
    ));
    assert!(rect_enclosed_in_region(
        &reg(&[(80, 50, 220, 250)]),
        &cut,
        20,
        50
    ));
    assert!(!rect_enclosed_in_region(
        &reg(&[(80, 80, 220, 220)]),
        &cut,
        20,
        50
    ));

    // L-shaped region with a notch removing [150, 250]x[150, 250] rejects cut enclosure.
    let l_shape = reg(&[(50, 80, 250, 150), (50, 150, 150, 220)]);
    assert!(!rect_enclosed_in_region(&l_shape, &cut, 20, 50));
}
