// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of `correspondence(...)` and `image(...)` between checked access
//! sites, whose exact shapes must be each other's images.

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::Rect as ProtoRect;
use child_cells::Children;
use physical_interface_rust_proto::ledare::{Axis, PhysicalInterface, Site};

use super::testing::{
    checked_child, checked_dac_inputs, connect_left_and_right, dac_bindings, drawn_bounds,
    err_text, named_sites_port, pins_by_net, region, site, unnamed_site_port, unnamed_site_ports,
};
use crate::run;
use crate::testing::{dac_inputs, program};

#[test]
fn procedural_correspondence_and_image_reject_unequal_checked_site_dimensions() {
    // `XP` and `XN` are identical mirrored DAC halves, while `XC` (comparator)
    // has distinct checked site geometry on the same layer: pairing `XC.vss`
    // with `XP.vss` under `half_turn` must be rejected by BOTH `correspondence`
    // and `image`, while pairing `XP.vss` with `XN.vss` succeeds.
    let bad_corr = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         a = route_point(\"ta\", source = placed.cell(part(\"XC\")).port(\"vss\").site())\n\
         b = route_point(\"tb\", source = placed.cell(part(\"XP\")).port(\"vss\").site())\n\
         correspondence(\"rot\", [(a, b)], kind = \"half_turn\", about = (a, b))\n",
    );
    let err = err_text(&bad_corr, &checked_dac_inputs(&bad_corr, false));
    assert!(
        err.contains("aren't each other's images"),
        "correspondence(half_turn) must reject unequal checked site dimensions:\n{err}"
    );

    let ok_corr = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         a = route_point(\"ta\", source = placed.cell(part(\"XP\")).port(\"vss\").site())\n\
         b = route_point(\"tb\", source = placed.cell(part(\"XN\")).port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         vb = via(\"vb\", bottom = \"m1\", top = \"m2\", at = b)\n\
         correspondence(\"rot\", [(a, b), (va, vb)], kind = \"half_turn\", about = (a, b))\n",
    );
    run(&checked_dac_inputs(&ok_corr, false)).unwrap_or_else(|e| {
        panic!("equal checked site dimensions must pass correspondence: {e:?}")
    });

    let bad_img = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         a = route_point(\"ta\", source = placed.cell(part(\"XC\")).port(\"vss\").site())\n\
         b = route_point(\"tb\", source = placed.cell(part(\"XP\")).port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         image(\"rot\", [a, va], kind = \"half_turn\", attach = {a: b}, about = (a, b))\n",
    );
    let err = err_text(&bad_img, &checked_dac_inputs(&bad_img, false));
    assert!(
        err.contains("aren't each other's images"),
        "image(half_turn) must reject unequal checked site dimensions:\n{err}"
    );

    let ok_img = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         a = route_point(\"ta\", source = placed.cell(part(\"XP\")).port(\"vss\").site())\n\
         b = route_point(\"tb\", source = placed.cell(part(\"XN\")).port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         image(\"rot\", [a, va], kind = \"half_turn\", attach = {a: b}, about = (a, b))\n",
    );
    run(&checked_dac_inputs(&ok_img, false))
        .unwrap_or_else(|e| panic!("equal checked site dimensions must pass image: {e:?}"));
}

/// The DAC's inputs of `src`, its comparator's `vdd` in two sites, each an
/// upside-down U: `right` in the slabs of `left`, or its crossbar in two
/// slabs, or without its far leg.
fn build_u_inputs(src: &str, right_missing_leg: bool, right_split_crossbar: bool) -> crate::Inputs {
    let base = dac_inputs(src);
    let latch_lib = base.cells()[0].clone();
    let half_lib = base.cells()[1].clone();
    let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());

    let u_sites = |layer: &str, r: &ProtoRect| {
        let mid_x = ((r.x0 + r.x1) / 2 / 10) * 10;
        let w = 300;
        let t = 50;
        let y_lo = r.y0;
        let y_hi = (r.y0 + 200).min(r.y1);
        let lx0 = mid_x - 400;
        let lx1 = lx0 + w;
        let rx0 = mid_x + 100;
        let rx1 = rx0 + w;
        let left_u = region(&[
            (lx0, y_lo, lx0 + t, y_hi),
            (lx0 + t, y_hi - t, lx1 - t, y_hi),
            (lx1 - t, y_lo, lx1, y_hi),
        ]);
        let right_reg = if right_missing_leg {
            region(&[(rx0, y_lo, rx0 + t, y_hi), (rx0 + t, y_hi - t, rx1, y_hi)])
        } else if right_split_crossbar {
            region(&[
                (rx0, y_lo, rx0 + t, y_hi),
                (rx0 + t, y_hi - t, rx0 + w / 2, y_hi),
                (rx0 + w / 2, y_hi - t, rx1 - t, y_hi),
                (rx1 - t, y_lo, rx1, y_hi),
            ])
        } else {
            left_u.clone()
        };
        let bent = |key: &str, region| Site {
            straight_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
            ..site(key, layer, region)
        };
        vec![bent("left", left_u), bent("right", right_reg)]
    };
    let latch_ports = pins_by_net(&latch_lib)
        .into_iter()
        .map(|(net, pins)| {
            let (layer, r) = &pins[0];
            if net == "vdd" {
                named_sites_port(net, u_sites(layer, r))
            } else {
                unnamed_site_port(net, layer, r)
            }
        })
        .collect();
    let latch = PhysicalInterface {
        outline: MessageField::some(drawn_bounds(&latch_lib)),
        ports: latch_ports,
        requirements: vec![connect_left_and_right("vdd")],
        ..Default::default()
    };
    let half = PhysicalInterface {
        outline: MessageField::some(drawn_bounds(&half_lib)),
        ports: unnamed_site_ports(&half_lib),
        ..Default::default()
    };
    base.with_bindings(dac_bindings("dac", "half_primary"))
        .with_children(Children::new([
            checked_child("comparator", "//pkg:latch", &latch_lib, &pdk_digest, latch),
            checked_child("half_primary", "//pkg:half", &half_lib, &pdk_digest, half),
        ]))
}

#[test]
fn nonrectangular_u_shape_symmetry_accepts_split_crossbar_and_rejects_missing_leg() {
    // 1. `correspondence(...)`: split-crossbar U-shape passes; missing-leg L-shape fails.
    let corr_src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         tl = route_point(\"tl\", source = placed.cell(part(\"XC\")).port(\"vdd\").site(\"left\"))\n\
         tr = route_point(\"tr\", source = placed.cell(part(\"XC\")).port(\"vdd\").site(\"right\"))\n\
         vl = via(\"vl\", bottom = \"m1\", top = \"m2\", at = tl)\n\
         vr = via(\"vr\", bottom = \"m1\", top = \"m2\", at = tr)\n\
         correspondence(\"u_sym\", [(tl, tr), (vl, vr)], kind = \"mirror_x\", about = (tl, tr))\n",
    );
    run(&build_u_inputs(&corr_src, false, true))
        .unwrap_or_else(|e| panic!("split-crossbar U symmetry must pass: {e:?}"));
    let corr_err = err_text(&corr_src, &build_u_inputs(&corr_src, true, false));
    assert!(
        corr_err.contains("aren't each other's images") || corr_err.contains("exact"),
        "missing-leg L-shape with identical bbox must be rejected by correspondence:\n{corr_err}"
    );

    // 2. `image(...)`: split-crossbar U-shape passes; missing-leg L-shape fails.
    let img_src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         tl = route_point(\"tl\", source = placed.cell(part(\"XC\")).port(\"vdd\").site(\"left\"))\n\
         tr = route_point(\"tr\", source = placed.cell(part(\"XC\")).port(\"vdd\").site(\"right\"))\n\
         vl = via(\"vl\", bottom = \"m1\", top = \"m2\", at = tl)\n\
         image(\"u_img\", [vl], kind = \"mirror_x\", attach = {tl: tr}, about = (tl, tr))\n",
    );
    run(&build_u_inputs(&img_src, false, true))
        .unwrap_or_else(|e| panic!("split-crossbar U image must pass: {e:?}"));
    let img_err = err_text(&img_src, &build_u_inputs(&img_src, true, false));
    assert!(
        img_err.contains("aren't each other's images") && img_err.contains("checked access sites"),
        "missing-leg L-shape with identical bbox must be rejected by image:\n{img_err}"
    );
}
