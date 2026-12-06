// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The least area of the routing's conductors on both PDKs' rules: a row's
//! contact pad that nothing takes, under it, and joined to a strap, over
//! it; overlapping shapes counted once; a piece at the least passing; the
//! layers bottom up; a layer without a least; and the words.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use super::*;

fn descriptor(variable: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes")
}

fn gf180() -> Tech {
    Tech::new(descriptor("GF180MCUD")).expect("it has layout rules")
}

fn sky130() -> Tech {
    Tech::new(descriptor("SKY130A")).expect("it has layout rules")
}

fn s<'a>(layer: &'a str, x0: i64, y0: i64, x1: i64, y1: i64, net: &'a str) -> Shape<'a> {
    Shape {
        layer,
        rect: Rect::new(x0, y0, x1, y1),
        net,
    }
}

#[test]
fn a_contacts_pad_alone_is_under_the_least_and_a_strap_gives_it_its_area() {
    let tech = gf180();
    // gf180mcuD's pad over one contact of a 0.6 um finger, 0.26 by 0.36
    // um, against M1.3's 0.1444 um^2.
    let pad = s("m1", -130, 120, 130, 480, "x");
    let found = small(&[pad], &tech).unwrap();
    assert_eq!(
        found,
        vec![Small {
            layer: "m1",
            net: "x",
            shapes: vec![0],
            bounds: Rect::new(-130, 120, 130, 480),
            area: 93_600,
            least: 144_400,
        }]
    );
    // A strap that runs on from the pad, of its net, joins it.
    let strap = s("m1", -130, -400, 130, 120, "x");
    assert_eq!(small(&[pad, strap], &tech).unwrap(), vec![]);
}

#[test]
fn shapes_that_overlap_are_counted_once() {
    let tech = gf180();
    // Two pads of 0.0936 um^2 each, which add to more than the least, but
    // cover 0.26 by 0.52 um together, 0.1352 um^2.
    let shapes = [s("m1", 0, 0, 260, 360, "x"), s("m1", 0, 160, 260, 520, "x")];
    let found = small(&shapes, &tech).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].area, 135_200);
    assert_eq!(found[0].shapes, vec![0, 1]);
}

#[test]
fn a_piece_at_the_least_passes_and_one_a_grid_step_under_it_is_refused() {
    let tech = gf180();
    assert_eq!(
        small(&[s("m1", 0, 0, 380, 380, "x")], &tech).unwrap(),
        vec![]
    );
    let under = small(&[s("m1", 0, 0, 380, 375, "x")], &tech).unwrap();
    assert_eq!(under.len(), 1);
    assert_eq!(under[0].area, 142_500);
}

#[test]
fn shapes_meet_on_one_layer_alone_and_whatever_drew_them() {
    let tech = sky130();
    // An mcon's pad on m1, 0.23 by 0.29 um, under met1.6's 0.083 um^2, over
    // li that holds li.6's 0.0561 um^2; and an m2 pad over it, of m2's own.
    let shapes = [
        s("li", 0, 0, 170, 400, "x"),
        s("m1", 0, 55, 230, 345, "x"),
        s("m2", 0, 0, 300, 300, "x"),
        s("m1", 5000, 0, 5300, 300, "y"),
    ];
    let found = small(&shapes, &tech).unwrap();
    let layers: Vec<(&str, &str, i128)> = found.iter().map(|p| (p.layer, p.net, p.area)).collect();
    assert_eq!(layers, vec![("m1", "x", 66_700),]);
    // The li alone, a quarter shorter, is under li.6, and stands first,
    // as the layers are read bottom up.
    let shapes = [s("m1", 0, 55, 230, 345, "x"), s("li", 0, 0, 170, 300, "x")];
    let found = small(&shapes, &tech).unwrap();
    let layers: Vec<(&str, i128)> = found.iter().map(|p| (p.layer, p.area)).collect();
    assert_eq!(layers, vec![("li", 51_000), ("m1", 66_700)]);
}

#[test]
fn a_layer_whose_descriptor_gives_no_least_has_no_rule() {
    let mut pdk = descriptor("GF180MCUD");
    for layer in &mut pdk.layout.get_or_insert_default().layers {
        if layer.name == "m1" {
            layer.min_area_nm2 = 0;
        }
    }
    let tech = Tech::new(pdk).expect("it has layout rules");
    assert_eq!(
        small(&[s("m1", 0, 0, 100, 300, "x")], &tech).unwrap(),
        vec![]
    );
    assert_eq!(
        small(&[s("m2", 0, 0, 300, 300, "x")], &tech).unwrap().len(),
        1
    );
}

#[test]
fn the_words_of_a_piece_and_of_a_rows_contact() {
    let tech = gf180();
    let found = small(&[s("m1", -130, 120, 130, 480, "x")], &tech).unwrap();
    assert_eq!(
        words(&found[0], None),
        "a piece of net x's m1 within (-0.13, 0.12)-(0.13, 0.48) um, 1 shape, covers 0.0936 \
         um^2, under m1's least area, 0.1444 um^2, which DRC finds: draw it larger, or join it \
         to more of x's m1"
    );
    let contact = Contact {
        row: "nand.stk:9: row(\"MNA MNB\", sd=\"down\", name=\"nmos\")",
        name: "nmos",
        contact: "nmos.sd.1",
    };
    assert_eq!(
        words(&found[0], Some(contact)),
        "nand.stk:9: row(\"MNA MNB\", sd=\"down\", name=\"nmos\"): its contact nmos.sd.1 on x \
         is m1 at (-0.13, 0.12)-(0.13, 0.48) um of 0.0936 um^2, under m1's least area, 0.1444 \
         um^2, which DRC finds, as no wire, rail or strap takes it: take it by a wire, \
         `track(wire(\"x\", contacts(nmos, \"x\")))`, or join it to more of x's m1"
    );
}

#[test]
fn an_area_in_um2_is_exact() {
    assert_eq!(um2(144_400), "0.1444 um^2");
    assert_eq!(um2(2_000_000), "2 um^2");
    assert_eq!(um2(93_600), "0.0936 um^2");
    assert_eq!(um2(1), "0.000001 um^2");
}
