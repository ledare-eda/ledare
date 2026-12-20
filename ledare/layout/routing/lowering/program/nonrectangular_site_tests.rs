// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Comprehensive solver containment tests for nonrectangular checked child
//! access sites on both `gf180mcuD` and `sky130A`:
//!
//! - OTA inverted-U regions (GF180 3270×715 / 230 nm, Sky130 2700×705 / 140 nm):
//!   bare `via1` diagnosed with instance, port, site, layer, and required
//!   dimensions; same-layer routing and wider-arm vias land strictly inside the
//!   exact region and replay cleanly.
//! - Plus-shaped site constraining separate horizontal and vertical footprints
//!   at the same contact (never merging them into an infeasible bounding box).
//! - All 64 paired synthetic U-shape cases from
//!   `docs/proposals/physical_interface_checks.md`, verifying exact 23/64
//!   feasibility agreement plus `Constraints::settle` and `Constraints::check`
//!   replay.
//! - Variable-footprint via cut choices solved jointly with maximal-rectangle
//!   selection across arms without static pair enumeration.
//! - Mirrored nonrectangular U-shape choices and conflict extraction on
//!   contradictory placements.
//! - Heavily notched stress case and explicit cover-budget exhaustion
//!   diagnostics (never truncating, falling back to bounding box, or reporting
//!   geometric infeasibility).

use std::collections::HashMap;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape as ShapeMessage};
use circuit_rust_proto::ledare::{module, port};
use constraints::{Chooses, Constraints};
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_rust_proto::ledare::lowering;
use physical_interface::Region as ExactRegion;
use placed_rust_proto::ledare::rows as placed;
use placing::Wide;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as StatementKind;
use statements_rust_proto::ledare::two_cuts::Axis as CutsAxis;
use statements_rust_proto::ledare::{Statement, TwoCuts};
use traces::Untraced;

use super::*;
use crate::tests::request_testing;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

fn empty_request(pdk: &str) -> lowering::Request {
    let mut m = request_testing::first(pdk);
    m.pins.clear();
    m.objects = MessageField::none();
    m.stated.clear();
    let placed = m.placed.get_or_insert_default();
    placed.native_rows = MessageField::none();
    placed.shapes.clear();
    placed.extent = MessageField::none();
    placed.frozen = false;
    m.graph = MessageField::some(graph::Graph::default());
    m
}

fn ensure_net(m: &mut lowering::Request, name: &str) {
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    if !module.ports.iter().any(|p| p.name == name) {
        module.ports.push(circuit_rust_proto::ledare::Port {
            name: name.into(),
            direction: port::Direction::INPUT.into(),
            role: port::Role::SIGNAL.into(),
            ..Default::default()
        });
    }
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    if let Some(module::Body::Netlist(netlist)) = &mut module.body
        && !netlist.nets.iter().any(|n| n == name)
    {
        netlist.nets.push(name.into());
        netlist.nets.sort();
    }
}

fn shape_msg(layer: &str, net: &str, r: Rect) -> ShapeMessage {
    ShapeMessage {
        layer: layer.into(),
        rect: MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        net: net.into(),
        ..Default::default()
    }
}

fn add_drawn(m: &mut lowering::Request, layer: &str, net: &str, r: Rect) {
    ensure_net(m, net);
    m.placed
        .get_or_insert_default()
        .shapes
        .push(shape_msg(layer, net, r));
}

/// Adds a checked cell-row pin backed by exact `region` (and draws the region's
/// canonical rectangles into `placed.shapes` as native metal) so lowering's
/// `reading`, `windows`, `cuts`, and `draw` passes all see it end-to-end.
#[allow(clippy::too_many_arguments)]
fn add_checked_site_pin(
    m: &mut lowering::Request,
    row_name: &str,
    pin_name: &str,
    instance: &str,
    port_name: &str,
    site_key: &str,
    net_name: &str,
    layer: &str,
    region: &ExactRegion,
) {
    ensure_net(m, net_name);
    let bounds = region.bounds().expect("non-empty site region");
    let pin_shape = shape_msg(layer, net_name, bounds);

    // Register in `m.pins` and graph nodes.
    m.pins.push(placed::Pin {
        name: pin_name.into(),
        shape: MessageField::some(pin_shape.clone()),
        ..Default::default()
    });
    m.graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::pin(
            pin_name,
            pin_name,
            graph::pin::NativeArea::OFF,
        ));

    // Register in `placed.native_rows` with exact `checked_site` metadata.
    let nr = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    if nr.frames.is_empty() {
        let frame_rect = RectMessage {
            x0: bounds.x0 - 2000,
            y0: bounds.y0 - 2000,
            x1: bounds.x1 + 2000,
            y1: bounds.y1 + 2000,
            ..Default::default()
        };
        nr.frames.push(placed::Frame {
            name: "f0".into(),
            envelope: MessageField::some(frame_rect.clone()),
            extent: MessageField::some(frame_rect),
            ..Default::default()
        });
    }
    let row = if let Some(existing) = nr.rows.iter_mut().find(|r| r.name == row_name) {
        existing
    } else {
        nr.frames[0].rows.push(row_name.into());
        nr.rows.push(placed::Row {
            name: row_name.into(),
            frame: "f0".into(),
            envelope: MessageField::some(RectMessage {
                x0: bounds.x0,
                y0: bounds.y0,
                x1: bounds.x1,
                y1: bounds.y1,
                ..Default::default()
            }),
            ..Default::default()
        });
        nr.rows.last_mut().expect("pushed row")
    };
    if let Some(ext) = nr.frames[0].envelope.as_option_mut() {
        ext.x0 = ext.x0.min(bounds.x0 - 2000);
        ext.y0 = ext.y0.min(bounds.y0 - 2000);
        ext.x1 = ext.x1.max(bounds.x1 + 2000);
        ext.y1 = ext.y1.max(bounds.y1 + 2000);
    }
    if let Some(ext) = nr.frames[0].extent.as_option_mut() {
        ext.x0 = ext.x0.min(bounds.x0 - 2000);
        ext.y0 = ext.y0.min(bounds.y0 - 2000);
        ext.x1 = ext.x1.max(bounds.x1 + 2000);
        ext.y1 = ext.y1.max(bounds.y1 + 2000);
    }
    if let Some(ext) = row.envelope.as_option_mut() {
        ext.x0 = ext.x0.min(bounds.x0);
        ext.y0 = ext.y0.min(bounds.y0);
        ext.x1 = ext.x1.max(bounds.x1);
        ext.y1 = ext.y1.max(bounds.y1);
    }
    row.contacts.push(placed::Contact {
        name: pin_name.into(),
        shape: MessageField::some(pin_shape),
        region: MessageField::some(RectMessage {
            x0: bounds.x0,
            y0: bounds.y0,
            x1: bounds.x1,
            y1: bounds.y1,
            ..Default::default()
        }),
        kind: EnumValue::from(placed::contact::Kind::TERMINAL),
        device: instance.into(),
        terminal: port_name.into(),
        site_key: site_key.into(),
        checked_site: true,
        site_region: MessageField::some(region.to_proto()),
        ..Default::default()
    });
    nr.anchors.push(placed::Anchor {
        name: pin_name.into(),
        row: row_name.into(),
        ..Default::default()
    });

    // Draw the exact rectangles of the site as child metal in `placed.shapes`.
    for rect in region.rects() {
        add_drawn(m, layer, net_name, rect);
    }
}

/// Adds a plain rectangular pin (e.g. a remote routing anchor).
fn add_rect_pin(m: &mut lowering::Request, name: &str, net_name: &str, layer: &str, r: Rect) {
    ensure_net(m, net_name);
    let pin_shape = shape_msg(layer, net_name, r);
    m.pins.push(placed::Pin {
        name: name.into(),
        shape: MessageField::some(pin_shape),
        ..Default::default()
    });
    m.graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::pin(
            name,
            name,
            graph::pin::NativeArea::OFF,
        ));
    add_drawn(m, layer, net_name, r);
}

fn add_two_cuts(m: &mut lowering::Request, via: &str, axis: CutsAxis) {
    m.stated.push(Statement {
        kind: Some(StatementKind::TwoCuts(Box::new(TwoCuts {
            at: vec![via.into()],
            along: EnumValue::from(axis),
            ..Default::default()
        }))),
        ..Default::default()
    });
}

fn inverted_u(x0: i64, y0: i64, width: i64, height: i64, thickness: i64) -> ExactRegion {
    ExactRegion::from_rects([
        Rect::new(x0, y0, x0 + thickness, y0 + height),
        Rect::new(x0 + width - thickness, y0, x0 + width, y0 + height),
        Rect::new(x0, y0 + height - thickness, x0 + width, y0 + height),
    ])
    .expect("valid inverted U")
}

fn upright_u(x0: i64, y0: i64, width: i64, height: i64, thickness: i64) -> ExactRegion {
    ExactRegion::from_rects([
        Rect::new(x0, y0, x0 + thickness, y0 + height),
        Rect::new(x0 + width - thickness, y0, x0 + width, y0 + height),
        Rect::new(x0, y0, x0 + width, y0 + thickness),
    ])
    .expect("valid upright U")
}

fn point_xy(drawn: &Drawn, name: &str) -> (i64, i64) {
    let p = drawn
        .points
        .iter()
        .find(|p| p.0 == name)
        .unwrap_or_else(|| panic!("missing point {name} in drawn.points"));
    (p.1, p.2)
}

/// Runs `passes::first` and, when a `Decision` is returned, also verifies draw
/// replay via `passes::drawing` on the same request.
fn lower_and_replay(m: &lowering::Request) -> Result<Drawn, Stopped> {
    let req = request_testing::request(m);
    match first(&req, Limits::DEFAULT, &mut Untraced)? {
        Lowered::Drawn(drawn) => Ok(*drawn),
        Lowered::Decision(decision) => {
            let native_rows = req.placed.native_rows.clone().expect("native rows");
            let shapes = req.placed.shapes.clone();
            let extent = req.placed.extent;
            let draw_req = request::Drawing {
                first: req,
                decision: *decision,
                native_rows,
                shapes,
                extent,
            };
            match drawing(&draw_req, Limits::DEFAULT, &mut Untraced)? {
                Lowered::Drawn(drawn) => Ok(*drawn),
                other => panic!("expected Drawn from draw pass, got {other:?}"),
            }
        }
        other => panic!("expected Drawn or Decision, got {other:?}"),
    }
}

#[test]
fn ota_inverted_u_bare_via1_diagnosed_and_same_layer_routing_fits_both_pdks() {
    let specs = [
        ("gf180mcuD", 3270_i64, 715_i64, 230_i64, 520_i64),
        ("sky130A", 2700_i64, 705_i64, 140_i64, 420_i64),
    ];

    for (pdk, w, h, thin, wide_arm) in specs {
        // 1. Bare via1 on the real OTA inverted-U dimensions MUST fail cleanly
        //    even though the bounding box (3270×715 / 2700×705) is far larger
        //    than via1's pad, and the diagnostic MUST name instance, port,
        //    site, layer, and required dimensions.
        let thin_u = inverted_u(0, 0, w, h, thin);
        assert!(!thin_u.is_rectangle());
        let mut m_fail = empty_request(pdk);
        add_checked_site_pin(
            &mut m_fail,
            "ota_row",
            "ota_tail",
            "XOTA",
            "tail",
            "u_strap",
            "tail",
            "m1",
            &thin_u,
        );
        m_fail
            .graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via(
                "v1",
                "m1",
                "m2",
                Some("ota_tail"),
                None,
            ));
        let anchor_y = h + 1500;
        add_rect_pin(
            &mut m_fail,
            "dst",
            "tail",
            "m2",
            Rect::new(w / 2 - 300, anchor_y, w / 2 + 300, anchor_y + 600),
        );
        m_fail
            .graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::junction("j", "m2", false));
        m_fail
            .graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_up",
                "m2",
                "v1",
                "j",
                Direction::UP,
                0,
                false,
            ));
        m_fail
            .graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_dst",
                "m2",
                "j",
                "dst",
                Direction::RIGHT,
                0,
                false,
            ));

        let err =
            lower_and_replay(&m_fail).expect_err("bare via1 must not fit thin OTA inverted-U");
        let Stopped::Failed(failure) = err;
        let Failure::Refused { text, .. } = failure.as_ref() else {
            panic!("{pdk}: expected Refused diagnostic, got {failure:?}");
        };
        assert!(
            text.contains("XOTA")
                && text.contains("tail")
                && text.contains("u_strap")
                && text.contains("m1")
                && text.contains("nm"),
            "{pdk}: diagnostic must name instance, port, site, layer, and dimensions; got:\n{text}"
        );

        // 2. Same-layer m1 routing (width = `thin`) to the EXACT same OTA
        //    inverted-U SUCCEEDS and lands strictly inside the exact U-shape
        //    (never in the empty cavity `[thin, w - thin] × [0, h - thin]`).
        let mut m_same = empty_request(pdk);
        add_checked_site_pin(
            &mut m_same,
            "ota_row",
            "ota_tail",
            "XOTA",
            "tail",
            "u_strap",
            "tail",
            "m1",
            &thin_u,
        );
        add_rect_pin(
            &mut m_same,
            "top_dst",
            "tail",
            "m1",
            Rect::new(w / 2 - 400, h + 1500, w / 2 + 400, h + 2100),
        );
        m_same
            .graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_same",
                "m1",
                "ota_tail",
                "top_dst",
                Direction::UP,
                thin,
                false,
            ));
        let drawn_same = lower_and_replay(&m_same).unwrap_or_else(|e| {
            panic!("{pdk}: same-layer m1 routing on OTA inverted-U failed: {e:?}")
        });
        let (px, py) = point_xy(&drawn_same, "ota_tail");
        let cavity = Rect::new(thin, 0, w - thin, h - thin);
        assert!(
            thin_u.contains_point(px, py)
                && !(px > cavity.x0 && px < cavity.x1 && py > cavity.y0 && py < cavity.y1),
            "{pdk}: contact ({px}, {py}) must lie strictly inside exact inverted-U, never in cavity {cavity:?}"
        );

        // 3. Wider inverted-U where `via1` DOES fit succeeds through both decide
        //    and draw replay, with every `via1` cut and `m1` via pad strictly
        //    inside the exact inverted-U region.
        let wide_u = inverted_u(0, 0, w, 1500, wide_arm);
        let wide_cavity = Rect::new(wide_arm, 0, w - wide_arm, 1500 - wide_arm);
        let mut m_via = empty_request(pdk);
        add_checked_site_pin(
            &mut m_via, "ota_row", "ota_tail", "XOTA", "tail", "u_wide", "tail", "m1", &wide_u,
        );
        m_via
            .graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via(
                "v1",
                "m1",
                "m2",
                Some("ota_tail"),
                None,
            ));
        // Anchor directly beneath the empty cavity so the shortest wire would
        // love to drop `v1` in the cavity — proving the solver is forced into an
        // actual arm of the inverted-U!
        add_rect_pin(
            &mut m_via,
            "bot_dst",
            "tail",
            "m2",
            Rect::new(w / 2 - 200, -1500, w / 2 + 200, -900),
        );
        m_via
            .graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::junction("j", "m2", false));
        m_via
            .graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_dn",
                "m2",
                "v1",
                "j",
                Direction::DOWN,
                0,
                false,
            ));
        m_via
            .graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_to",
                "m2",
                "j",
                "bot_dst",
                Direction::RIGHT,
                0,
                false,
            ));
        let drawn_via = lower_and_replay(&m_via)
            .unwrap_or_else(|e| panic!("{pdk}: via1 on wide inverted-U failed: {e:?}"));
        let via_m1_shapes: Vec<Rect> = drawn_via
            .shapes
            .iter()
            .filter(|(_, s)| s.layer == "m1" || s.layer == "via1")
            .map(|(_, s)| s.rect)
            .collect();
        assert!(
            !via_m1_shapes.is_empty(),
            "{pdk}: expected drawn via1/m1 shapes"
        );
        for r in &via_m1_shapes {
            assert!(
                wide_u.contains_rect(r) && !r.overlaps(&wide_cavity),
                "{pdk}: drawn shape {r:?} exited wide inverted-U into cavity {wide_cavity:?}"
            );
        }
    }
}

#[test]
fn plus_shaped_site_constrains_separate_footprints_without_bounding_box() {
    for pdk in PDKS {
        // Plus-shaped m3 site:
        //   horizontal arm: [0, 2000] × [750, 1250] (width 2000, height 500)
        //   vertical arm:   [750, 1250] × [0, 2000] (width 500, height 2000)
        // Center intersection: [750, 1250] × [750, 1250].
        // A two-cut horizontal `via3` (two_x) needs ~900 × 280 on m3 (fits ONLY in
        // horizontal arm) and a two-cut vertical `via2` (two_y) needs ~280 × 900 on
        // m3 (fits ONLY in vertical arm). Their combined bounding box (~900 × 900)
        // does NOT fit in EITHER arm! Constraining each footprint separately MUST
        // succeed and place the contact inside the intersection `[750, 1250]^2`.
        let plus =
            ExactRegion::from_rects([Rect::new(0, 750, 2000, 1250), Rect::new(750, 0, 1250, 2000)])
                .expect("plus region");
        assert!(!plus.is_rectangle());
        assert_eq!(plus.maximal_rectangles().len(), 2);

        let mut m = empty_request(pdk);
        add_checked_site_pin(
            &mut m, "plus_row", "p_plus", "XPLUS", "mid", "cross", "mid", "m3", &plus,
        );
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via(
                "v_dn",
                "m2",
                "m3",
                Some("p_plus"),
                None,
            ));
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via(
                "v_up",
                "m3",
                "m4",
                Some("p_plus"),
                None,
            ));
        add_two_cuts(&mut m, "v_dn", CutsAxis::Y);
        add_two_cuts(&mut m, "v_up", CutsAxis::X);
        add_rect_pin(
            &mut m,
            "m2_dst",
            "mid",
            "m2",
            Rect::new(750, -1500, 1250, -1000),
        );
        add_rect_pin(
            &mut m,
            "m4_dst",
            "mid",
            "m4",
            Rect::new(2600, 750, 3100, 1250),
        );
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_dn",
                "m2",
                "v_dn",
                "m2_dst",
                Direction::DOWN,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_up",
                "m4",
                "v_up",
                "m4_dst",
                Direction::RIGHT,
                0,
                false,
            ));

        let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
            panic!(
                "{pdk}: separate horizontal+vertical pads on plus-shaped site must succeed: {e:?}"
            )
        });
        let (px, py) = point_xy(&drawn, "p_plus");
        assert!(
            (750..=1250).contains(&px) && (750..=1250).contains(&py),
            "{pdk}: contact ({px}, {py}) must sit in the plus intersection [750, 1250]^2"
        );
        for (_, s) in &drawn.shapes {
            if s.layer == "m3" {
                assert!(
                    plus.contains_rect(&s.rect),
                    "{pdk}: m3 pad {:?} exited exact plus region",
                    s.rect
                );
            }
        }
        // Double-check the combined bounding box of the two drawn m3 pads truly
        // overhangs the empty corners (proving bbox containment would have failed!).
        let m3_bbox = Rect::bounding(
            drawn
                .shapes
                .iter()
                .filter(|(_, s)| s.layer == "m3")
                .map(|(_, s)| s.rect),
        )
        .expect("m3 pads");
        assert!(
            !plus.contains_rect(&m3_bbox),
            "{pdk}: test sanity: combined bbox {m3_bbox:?} must NOT fit in plus"
        );
    }
}

#[test]
fn paired_synthetic_u_shape_sixty_four_cases_exact_parity_settle_and_replay() {
    // Exact reproduction of docs/proposals/physical_interface_checks.md:1459-1467:
    // GF180 (W=3270, H=715, 2a=230 => a=115) and Sky130 (W=2700, H=705, 2a=140 => a=70),
    // 8 shifts × 4 (x1, x2) combinations × 2 PDKs = 64 paired cases.
    // Expected feasible count: 11 (GF180) + 12 (Sky130) = 23 of 64.
    let grid: i64 = 5;
    let configs = [
        ("gf180mcuD", 3270_i64, 715_i64, 115_i64),
        ("sky130A", 2700_i64, 705_i64, 70_i64),
    ];

    let mut total_cases = 0usize;
    let mut total_feasible = 0usize;
    let mut per_pdk_feasible = Vec::new();

    for (pdk, w, h, a) in configs {
        let thick = 2 * a;
        let u1 = inverted_u(0, 0, w, h, thick);
        let rects1 = u1.maximal_rectangles();
        let shifts = [
            -5,
            0,
            a,
            2 * a,
            3 * a,
            h - 2 * a - 5,
            h - 2 * a,
            h - 2 * a + 5,
        ];
        let xs = [a, w / 2];
        let pads = [
            // (half_w, half_h) for 2a × 4a (vertical) and 4a × 2a (horizontal).
            (a, 2 * a),
            (2 * a, a),
        ];

        let mut pdk_feasible = 0usize;
        for &shift in &shifts {
            let u2 = upright_u(0, shift, w, h, thick);
            let rects2 = u2.maximal_rectangles();
            for &x1 in &xs {
                for &x2 in &xs {
                    total_cases += 1;

                    // Independent closed-form feasibility oracle from the proposal.
                    let (lo1, hi1) = if x1 == a {
                        (2 * a, h - 2 * a)
                    } else {
                        (h - a, h - a)
                    };
                    let (lo2, hi2) = if x2 == a {
                        (2 * a + shift, h - 2 * a + shift)
                    } else {
                        (a + shift, a + shift)
                    };
                    let expected = lo1.max(lo2) <= hi1.min(hi2);

                    let build_options = |var_x: &str,
                                         var_y: &str,
                                         x_val: i64,
                                         rects: &[Rect]|
                     -> Vec<Vec<Wide>> {
                        let mut opts = Vec::new();
                        for &(hw, hh) in &pads {
                            for r in rects {
                                let lx = i128::from(r.x0) + i128::from(hw);
                                let rx = i128::from(r.x1) - i128::from(hw);
                                let by = i128::from(r.y0) + i128::from(hh);
                                let ty = i128::from(r.y1) - i128::from(hh);
                                if lx <= i128::from(x_val) && i128::from(x_val) <= rx && by <= ty {
                                    opts.push(vec![
                                        Wide::new("$zero", var_x, lx, "lx", &[var_x]),
                                        Wide::new(var_x, "$zero", -rx, "rx", &[var_x]),
                                        Wide::new("$zero", var_y, by, "by", &[var_y]),
                                        Wide::new(var_y, "$zero", -ty, "ty", &[var_y]),
                                    ]);
                                }
                            }
                        }
                        opts
                    };

                    let opts1 = build_options("x1", "y1", x1, &rects1);
                    let opts2 = build_options("x2", "y2", x2, &rects2);
                    let solver_feasible = if opts1.is_empty() || opts2.is_empty() {
                        false
                    } else {
                        let mut cs =
                            Constraints::new(grid, &[("x1", x1), ("x2", x2)], metric::Native);
                        cs.equal(
                            "y1",
                            "y2",
                            "common track height",
                            &["y1".into(), "y2".into()],
                            "",
                        )
                        .expect("equal");
                        let big = i128::from(h.abs() + shift.abs() + w) * 2 + 200;
                        // Anchor y bounds so the solver's domain is finite.
                        let min_y = i128::from((-shift.abs() - h).min(-h));
                        let max_y = i128::from(shift.abs() + 2 * h);
                        for yv in ["y1", "y2"] {
                            cs.add("$zero", yv, min_y, "min_y", &[yv.into()], "")
                                .expect("min_y");
                            cs.add(yv, "$zero", -max_y, "max_y", &[yv.into()], "")
                                .expect("max_y");
                        }
                        cs.one_of(
                            "u1_site",
                            Chooses::SiteRect,
                            &opts1,
                            "u1 containment",
                            &["x1".into(), "y1".into()],
                            big,
                            None,
                        )
                        .expect("one_of u1");
                        cs.one_of(
                            "u2_site",
                            Chooses::SiteRect,
                            &opts2,
                            "u2 containment",
                            &["x2".into(), "y2".into()],
                            big,
                            None,
                        )
                        .expect("one_of u2");

                        match cs.solve() {
                            Ok(coords) => {
                                // Verify settle + re-solve + replay (`Constraints::check`).
                                let settled = cs.settle(&coords).expect("settle feasible U pair");
                                let map: HashMap<String, i128> = settled.into_iter().collect();
                                let y1 = *map.get("y1").expect("y1");
                                let y2 = *map.get("y2").expect("y2");
                                assert_eq!(
                                    y1, y2,
                                    "{pdk} shift={shift} x=({x1},{x2}): track height mismatch"
                                );
                                let y = i64::try_from(y1).expect("y i64");
                                let fits = |u: &ExactRegion, x: i64| {
                                    pads.iter().any(|&(hw, hh)| {
                                        u.contains_rect(&Rect::new(x - hw, y - hh, x + hw, y + hh))
                                    })
                                };
                                assert!(
                                    fits(&u1, x1) && fits(&u2, x2),
                                    "{pdk} shift={shift} x=({x1},{x2}) y={y}: pad outside exact U"
                                );

                                // Replay against a fresh Constraints instance using `check`.
                                let mut replay = Constraints::new(
                                    grid,
                                    &[("x1", x1), ("x2", x2)],
                                    metric::Native,
                                );
                                replay
                                    .equal(
                                        "y1",
                                        "y2",
                                        "common track height",
                                        &["y1".into(), "y2".into()],
                                        "",
                                    )
                                    .expect("equal");
                                for yv in ["y1", "y2"] {
                                    replay
                                        .add("$zero", yv, min_y, "min_y", &[yv.into()], "")
                                        .expect("min_y");
                                    replay
                                        .add(yv, "$zero", -max_y, "max_y", &[yv.into()], "")
                                        .expect("max_y");
                                }
                                replay
                                    .one_of(
                                        "u1_site",
                                        Chooses::SiteRect,
                                        &opts1,
                                        "u1 containment",
                                        &["x1".into(), "y1".into()],
                                        big,
                                        None,
                                    )
                                    .expect("replay one_of u1");
                                replay
                                    .one_of(
                                        "u2_site",
                                        Chooses::SiteRect,
                                        &opts2,
                                        "u2 containment",
                                        &["x2".into(), "y2".into()],
                                        big,
                                        None,
                                    )
                                    .expect("replay one_of u2");
                                let mut point = Ordered::new();
                                point.insert("y1".into(), y);
                                point.insert("y2".into(), y);
                                replay.check(&point).expect("replay check must pass");
                                true
                            }
                            Err(_) => false,
                        }
                    };

                    assert_eq!(
                        solver_feasible, expected,
                        "{pdk} shift={shift} x=({x1},{x2}): solver={solver_feasible} oracle={expected}"
                    );
                    if solver_feasible {
                        pdk_feasible += 1;
                        total_feasible += 1;
                    }
                }
            }
        }
        per_pdk_feasible.push((pdk, pdk_feasible));
    }

    assert_eq!(total_cases, 64);
    assert_eq!(per_pdk_feasible, vec![("gf180mcuD", 11), ("sky130A", 12)]);
    assert_eq!(total_feasible, 23);
}

#[test]
fn variable_footprint_via_choice_jointly_selects_cut_orientation_and_arm_both_pdks() {
    for pdk in PDKS {
        // L-shaped m3 site whose horizontal arm fits `TwoX` (wide in x, narrow in y)
        // and whose vertical arm fits `TwoY` (narrow in x, tall in y), where neither
        // arm fits the opposite two-cut orientation!
        //   horizontal arm: [0, 2200] × [0, 420]
        //   vertical arm:   [0, 420]  × [0, 2200]
        // Place an m4 wire destination high on the right at y in [1500, 1900]
        // with an m4 obstacle blocking the entire bottom arm `[0, 2200] × [-400, 900]`
        // so the solver MUST jointly choose `TwoY` AND place the via in the
        // upper vertical arm (strictly inside the exact L-shape, never in the
        // empty upper-right corner)!
        let l_site =
            ExactRegion::from_rects([Rect::new(0, 0, 2200, 420), Rect::new(0, 0, 420, 2200)])
                .expect("L-shape");
        let empty_corner = Rect::new(420, 420, 2200, 2200);

        let mut m = empty_request(pdk);
        add_checked_site_pin(
            &mut m, "l_row", "p_l", "XL", "out", "elbow", "sig", "m3", &l_site,
        );
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via(
                "v_elbow",
                "m3",
                "m4",
                Some("p_l"),
                None,
            ));
        add_rect_pin(
            &mut m,
            "dst",
            "sig",
            "m4",
            Rect::new(3000, 1300, 3600, 1900),
        );
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_out",
                "m4",
                "v_elbow",
                "dst",
                Direction::RIGHT,
                0,
                false,
            ));
        // Foreign m4 obstacle covering the lower horizontal arm so the via MUST
        // use the vertical arm and pick vertical two-cut orientation (`TwoY`).
        add_drawn(&mut m, "m4", "blocker", Rect::new(-200, -200, 2400, 700));

        let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
            panic!("{pdk}: joint cut-choice + nonrectangular L-shape solve failed: {e:?}")
        });
        let cuts: Vec<Rect> = drawn
            .shapes
            .iter()
            .filter(|(_, s)| s.layer == "via3")
            .map(|(_, s)| s.rect)
            .collect();
        assert!(
            cuts.len() >= 2,
            "{pdk}: expected two-cut via in vertical arm, got {cuts:?}"
        );
        for (_, s) in &drawn.shapes {
            if s.layer == "m3" || s.layer == "via3" {
                assert!(
                    l_site.contains_rect(&s.rect) && !s.rect.overlaps(&empty_corner),
                    "{pdk}: shape {s:?} exited L-shape into empty corner"
                );
            }
        }
    }
}

#[test]
fn mirrored_nonrectangular_u_shape_choices_and_conflict_extraction() {
    // Two mirrored inverted-U m3 sites at [-2000, -400] × [0, 1400] and
    // [400, 2000] × [0, 1400] (arm thickness 440, mirrored across x = 0).
    let u_left = inverted_u(-2000, 0, 1600, 1400, 440);
    let u_right = inverted_u(400, 0, 1600, 1400, 440);
    let cavity_left = Rect::new(-1560, 0, -840, 960);
    let cavity_right = Rect::new(840, 0, 1560, 960);

    let build_mirrored = |block_all_arms: bool| -> lowering::Request {
        let mut m = empty_request("gf180mcuD");
        add_checked_site_pin(
            &mut m, "u_row", "pl", "XL", "out", "u", "left_sig", "m3", &u_left,
        );
        add_checked_site_pin(
            &mut m,
            "u_row",
            "pr",
            "XR",
            "out",
            "u",
            "right_sig",
            "m3",
            &u_right,
        );
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("vl", "m3", "m4", Some("pl"), None));
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("vr", "m3", "m4", Some("pr"), None));
        add_rect_pin(
            &mut m,
            "dst_l",
            "left_sig",
            "m4",
            Rect::new(-2200, 2000, -1400, 2400),
        );
        add_rect_pin(
            &mut m,
            "dst_r",
            "right_sig",
            "m4",
            Rect::new(1400, 2000, 2200, 2400),
        );
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::junction("jl", "m4", false));
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::junction("jr", "m4", false));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "sl_up",
                "m4",
                "vl",
                "jl",
                Direction::UP,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "sl_dst",
                "m4",
                "jl",
                "dst_l",
                Direction::LEFT,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "sr_up",
                "m4",
                "vr",
                "jr",
                Direction::UP,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "sr_dst",
                "m4",
                "jr",
                "dst_r",
                Direction::RIGHT,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .correspondences
            .push(graph::Correspondence {
                name: "u_sym".into(),
                transform: EnumValue::from(Transform::MIRROR_X),
                about: MessageField::some(graph::Pair {
                    first: "pl".into(),
                    second: "pr".into(),
                    ..Default::default()
                }),
                pairs: vec![
                    graph::Pair {
                        first: "vl".into(),
                        second: "vr".into(),
                        ..Default::default()
                    },
                    graph::Pair {
                        first: "jl".into(),
                        second: "jr".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            });
        if block_all_arms {
            // Force `vl` strictly into the empty cavity `[-1560, -840] × [0, 960]`
            // via direct linear constraints (`Within` in X + `SpatialOrder` below
            // the crossbar in Y): comfortably inside `u_left`'s bounding box
            // `[-2000, -400] × [0, 1400]`, yet strictly outside all 3 maximal
            // rectangles of `u_left`. Exact containment MUST prove UNSAT and run
            // conflict extraction (never falling back to the bounding box).
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "cavity_x",
                    request_testing::rect(-1500, 0, -900, 1400),
                ));
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "bar_ceiling",
                    request_testing::rect(-2000, 960, -400, 1400),
                ));
            m.graph.get_or_insert_default().withins.push(graph::Within {
                name: "in_cavity_x".into(),
                item: "vl".into(),
                object: "cavity_x".into(),
                end: EnumValue::from(graph::within::End::NEITHER),
                points: true,
                ..Default::default()
            });
            m.graph
                .get_or_insert_default()
                .orders
                .push(graph::SpatialOrder {
                    name: "below_bar".into(),
                    direction: EnumValue::from(graph::spatial_order::Direction::BOTTOM_TO_TOP),
                    items: vec!["vl".into(), "bar_ceiling".into()],
                    layers: vec!["m4".into()],
                    ..Default::default()
                });
        }
        m
    };

    // 1. Feasible mirrored U-shapes solve symmetrically inside both exact regions.
    let drawn = lower_and_replay(&build_mirrored(false))
        .unwrap_or_else(|e| panic!("mirrored U-shapes must solve: {e:?}"));
    let (lx, ly) = point_xy(&drawn, "pl");
    let (rx, ry) = point_xy(&drawn, "pr");
    assert_eq!(lx + rx, 0, "mirrored x must sum to 0: ({lx}, {rx})");
    assert_eq!(ly, ry, "mirrored y must match: ({ly}, {ry})");
    assert!(u_left.contains_point(lx, ly));
    assert!(u_right.contains_point(rx, ry));
    for (_, s) in &drawn.shapes {
        if s.layer == "m3" && s.net == "left_sig" {
            assert!(u_left.contains_rect(&s.rect) && !s.rect.overlaps(&cavity_left));
        }
        if s.layer == "m3" && s.net == "right_sig" {
            assert!(u_right.contains_rect(&s.rect) && !s.rect.overlaps(&cavity_right));
        }
    }

    // 2. Forcing `vl` into the empty cavity (inside the bounding box, outside
    //    every maximal rectangle) MUST fail cleanly with a constraint conflict
    //    and non-empty conflict extraction (never falling back to bbox).
    let err = lower_and_replay(&build_mirrored(true))
        .expect_err("forcing via into U cavity must be infeasible");
    let Stopped::Failed(failure) = err;
    match failure.as_ref() {
        Failure::Constraint(cf) => {
            assert!(
                cf.conflict.is_some(),
                "expected extracted conflict on cavity infeasibility: {cf:?}"
            );
        }
        other => panic!("expected Constraint conflict extraction failure, got {other:?}"),
    }
}

#[test]
fn heavily_notched_site_solves_and_exceeding_cover_budget_reports_limit() {
    let build_comb = |teeth: usize| -> ExactRegion {
        // Horizontal spine [0, total_w] × [0, 440] with `teeth` vertical teeth
        // of width 440 separated by 200 nm notches (each tooth adds a maximal
        // rectangle, so `teeth` teeth produce `teeth + 1` maximal rectangles).
        let pitch = 640_i64;
        let total_w = (teeth as i64) * pitch;
        let mut rects = vec![Rect::new(0, 0, total_w, 440)];
        for i in 0..teeth {
            let x0 = (i as i64) * pitch;
            rects.push(Rect::new(x0, 0, x0 + 440, 1200));
        }
        ExactRegion::from_rects(rects).expect("valid comb")
    };

    // 1. Stress case: 20 teeth -> 21 maximal rectangles solves cleanly and lands
    //    strictly inside the exact comb region.
    let comb_20 = build_comb(20);
    assert_eq!(comb_20.maximal_rectangles().len(), 21);
    let mut m_ok = empty_request("gf180mcuD");
    add_checked_site_pin(
        &mut m_ok, "comb_row", "p_comb", "XCOMB", "bus", "teeth", "bus", "m3", &comb_20,
    );
    m_ok.graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::via(
            "v_comb",
            "m3",
            "m4",
            Some("p_comb"),
            None,
        ));
    add_rect_pin(
        &mut m_ok,
        "dst",
        "bus",
        "m4",
        Rect::new(6000, 1800, 6600, 2200),
    );
    m_ok.graph
        .get_or_insert_default()
        .segments
        .push(request_testing::segment(
            "s_up",
            "m4",
            "v_comb",
            "dst",
            Direction::UP,
            0,
            false,
        ));
    let drawn = lower_and_replay(&m_ok)
        .unwrap_or_else(|e| panic!("21-rectangle comb stress case must solve: {e:?}"));
    for (_, s) in &drawn.shapes {
        if s.layer == "m3" || s.layer == "via3" {
            assert!(
                comb_20.contains_rect(&s.rect),
                "comb shape {s:?} must lie strictly inside exact 20-tooth comb"
            );
        }
    }

    // 2. Budget exhaustion: 70 teeth -> 71 maximal rectangles (> 64 cover limit)
    //    MUST report an explicit budget error naming site, footprint, counts,
    //    and exhausted limit — NEVER truncating, falling back to bbox, or
    //    reporting geometric infeasibility.
    let comb_70 = build_comb(70);
    assert_eq!(comb_70.maximal_rectangles().len(), 71);
    let mut m_over = empty_request("gf180mcuD");
    add_checked_site_pin(
        &mut m_over,
        "comb_row",
        "p_comb",
        "XCOMB",
        "bus",
        "huge_comb",
        "bus",
        "m3",
        &comb_70,
    );
    m_over
        .graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::via(
            "v_comb",
            "m3",
            "m4",
            Some("p_comb"),
            None,
        ));
    add_rect_pin(
        &mut m_over,
        "dst",
        "bus",
        "m4",
        Rect::new(6000, 1800, 6600, 2200),
    );
    m_over
        .graph
        .get_or_insert_default()
        .segments
        .push(request_testing::segment(
            "s_up",
            "m4",
            "v_comb",
            "dst",
            Direction::UP,
            0,
            false,
        ));
    let err = lower_and_replay(&m_over)
        .expect_err("71-rectangle comb must report cover budget exhaustion");
    let Stopped::Failed(failure) = err;
    let Failure::Refused { kind, text } = failure.as_ref() else {
        panic!("expected Failure::Refused (never geometric infeasibility), got {failure:?}");
    };
    assert_eq!(
        *kind,
        RefusedKind::Request,
        "budget exhaustion must not be reported as geometric infeasibility: {text}"
    );
    assert!(
        text.contains("XCOMB")
            && text.contains("bus")
            && text.contains("huge_comb")
            && text.contains("71")
            && text.contains("64")
            && text.contains("nm"),
        "budget exhaustion diagnostic must name site, footprint, counts, and limit; got:\n{text}"
    );
}
