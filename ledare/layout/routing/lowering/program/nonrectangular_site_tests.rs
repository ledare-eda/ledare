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
//!   `docs/proposals/done/physical_interface_checks.md`, verifying exact 23/64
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
use graph_rust_proto::ledare::routing::correspondence::{Axis as CorrAxis, Transform};
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::within::End as WithinEnd;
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

fn add_single_cuts(m: &mut lowering::Request, net: &str, via: &str) {
    m.stated.push(Statement {
        kind: Some(StatementKind::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec![net.into()],
                at: vec![via.into()],
                why: Some("test single cut".into()),
                ..Default::default()
            },
        ))),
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
    // Exact reproduction of docs/proposals/done/physical_interface_checks.md:1459-1467:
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

#[test]
fn l_shaped_site_retains_rotated_pad_orientation_when_default_fits_wider_leg() {
    // L-shaped m3 site on gf180mcuD:
    //   vertical leg:   [0, 820]  × [0, 1200] (accepts default 800 × 380 two_x pad
    //                                          and default 280 × 380 single-cut pad)
    //   horizontal arm: [0, 2200] × [0, 300]  (rejects 380 nm tall default pads,
    //                                          accepts rotated 900 × 280 two_x pad
    //                                          and rotated 380 × 280 single-cut pad)
    // Foreign m3 metal sits in the empty upper-right corner [1100, 2200] × [580, 1200].
    let l_site = ExactRegion::from_rects([Rect::new(0, 0, 820, 1200), Rect::new(0, 0, 2200, 300)])
        .expect("L-shape");
    let arm_rect = Rect::new(0, 0, 2200, 300);
    let empty_corner = Rect::new(820, 300, 2200, 1200);

    let build_case = |cuts: Option<Option<CutsAxis>>, end: WithinEnd, points: bool| {
        let mut m = empty_request("gf180mcuD");
        add_checked_site_pin(
            &mut m, "l_row", "p_l", "XL", "out", "elbow", "sig", "m3", &l_site,
        );
        // Foreign m3 metal inside the empty upper-right corner, clear of both arms.
        add_drawn(&mut m, "m3", "other", Rect::new(1200, 620, 2200, 1200));
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("v_arm", "m3", "m4", Some("p_l"), None));
        match cuts {
            Some(Some(axis)) => add_two_cuts(&mut m, "v_arm", axis),
            Some(None) => add_single_cuts(&mut m, "sig", "v_arm"),
            None => {}
        }
        add_rect_pin(&mut m, "dst", "sig", "m4", Rect::new(2800, 0, 3400, 400));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_out",
                "m4",
                "v_arm",
                "dst",
                Direction::RIGHT,
                0,
                false,
            ));
        // Constrain `v_arm` into the horizontal arm's right end [1200, 2200].
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "arm_right",
                request_testing::rect(1200, 0, 2200, 300),
            ));
        m.graph.get_or_insert_default().withins.push(graph::Within {
            name: "in_arm_right".into(),
            item: "v_arm".into(),
            object: "arm_right".into(),
            end: EnumValue::from(end),
            points,
            ..Default::default()
        });
        m
    };

    // Stated two_x constrained to arm's right end must retain and choose the
    // rotated 900 × 280 nm m3 pad instead of prematurely pruning it in favor of
    // the default 800 × 380 nm pad that fits only the wider vertical leg.
    for (label, cuts, end, points, expected_cuts, expected_w, expected_h, flush_right) in [
        (
            "stated two_x",
            Some(Some(CutsAxis::X)),
            WithinEnd::NEITHER,
            true,
            2usize,
            900_i64,
            280_i64,
            false,
        ),
        (
            "free cut choice",
            None,
            WithinEnd::NEITHER,
            true,
            2usize,
            900_i64,
            280_i64,
            false,
        ),
        (
            "stated two_x flush right",
            Some(Some(CutsAxis::X)),
            WithinEnd::RIGHT,
            false,
            2usize,
            900_i64,
            280_i64,
            true,
        ),
        (
            "stated single cut",
            Some(None),
            WithinEnd::NEITHER,
            true,
            1usize,
            380_i64,
            280_i64,
            false,
        ),
    ] {
        let drawn = lower_and_replay(&build_case(cuts, end, points))
            .unwrap_or_else(|e| panic!("{label}: rotated pad on L-shape arm must solve: {e:?}"));
        let cuts_drawn: Vec<Rect> = drawn
            .shapes
            .iter()
            .filter(|(_, s)| s.layer == "via3")
            .map(|(_, s)| s.rect)
            .collect();
        assert_eq!(
            cuts_drawn.len(),
            expected_cuts,
            "{label}: expected {expected_cuts} via3 cuts, got {cuts_drawn:?}"
        );
        let m3_pads: Vec<Rect> = drawn
            .shapes
            .iter()
            .filter(|(_, s)| s.layer == "m3")
            .map(|(_, s)| s.rect)
            .collect();
        assert!(!m3_pads.is_empty(), "{label}: expected drawn m3 pad on arm");
        for r in &m3_pads {
            assert!(
                arm_rect.contains(r) && l_site.contains_rect(r) && !r.overlaps(&empty_corner),
                "{label}: m3 pad {r:?} must lie strictly inside horizontal arm {arm_rect:?}"
            );
            assert_eq!(
                (r.x1 - r.x0, r.y1 - r.y0),
                (expected_w, expected_h),
                "{label}: expected rotated {expected_w}×{expected_h} nm m3 pad, got {r:?}"
            );
            if flush_right {
                assert_eq!(
                    r.x1, 2200,
                    "{label}: flush-right rotated pad must align x1=2200, got {r:?}"
                );
            }
        }
        for r in &cuts_drawn {
            assert!(
                arm_rect.contains(r) && l_site.contains_rect(r),
                "{label}: via3 cut {r:?} exited horizontal arm"
            );
        }
    }
}

#[test]
fn exact_region_symmetry_free_axis_cannot_certify_shifted_axis() {
    // Two mirrored inverted-U m3 sites at [-5700, -2820] and [2820, 5700] nm
    // (width 2880, height 1400, arm thickness 440): exact reflection requires
    // axis x = 0 nm. Constraining both vias to their respective left legs
    // (midpoint near -1300 nm) MUST NOT succeed under mirror_x(free = ["x"]).
    let u_left = inverted_u(-5700, 0, 2880, 1400, 440);
    let u_right = inverted_u(2820, 0, 2880, 1400, 440);

    let build_mirror_x = |right_band: (i64, i64)| -> lowering::Request {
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
            Rect::new(-6000, 2200, -2600, 2600),
        );
        add_rect_pin(
            &mut m,
            "dst_r",
            "right_sig",
            "m4",
            Rect::new(2600, 2200, 6000, 2600),
        );
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "sl_up",
                "m4",
                "vl",
                "dst_l",
                Direction::UP,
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
                "dst_r",
                Direction::UP,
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
                free: vec![EnumValue::from(CorrAxis::X)],
                pairs: vec![graph::Pair {
                    first: "vl".into(),
                    second: "vr".into(),
                    ..Default::default()
                }],
                ..Default::default()
            });
        // Constrain `vl` to `u_left`'s left leg [-5700, -5200].
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "left_leg_l",
                request_testing::rect(-5700, 0, -5200, 1400),
            ));
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "target_r",
                request_testing::rect(right_band.0, 0, right_band.1, 1400),
            ));
        m.graph.get_or_insert_default().withins.push(graph::Within {
            name: "vl_on_left".into(),
            item: "vl".into(),
            object: "left_leg_l".into(),
            end: EnumValue::from(WithinEnd::NEITHER),
            points: true,
            ..Default::default()
        });
        m.graph.get_or_insert_default().withins.push(graph::Within {
            name: "vr_in_band".into(),
            item: "vr".into(),
            object: "target_r".into(),
            end: EnumValue::from(WithinEnd::NEITHER),
            points: true,
            ..Default::default()
        });
        m
    };

    // Both vias constrained to their respective left ends: would yield a bogus
    // reflection axis around -1200..-1300 nm even though the paired regions
    // reflect only about x = 0 nm. Must be rejected!
    let err = lower_and_replay(&build_mirror_x((2820, 3320)))
        .expect_err("mirror_x(free=[\"x\"]) must reject shifted axis off exact site symmetry");
    let Stopped::Failed(failure) = err;
    assert!(
        matches!(
            failure.as_ref(),
            Failure::Constraint(_) | Failure::Refused { .. }
        ),
        "expected Constraint/Refused failure on shifted free axis, got {failure:?}"
    );

    // Mirrored legs (left leg of left U, right leg of right U): reflects cleanly
    // about x = 0 nm.
    let drawn = lower_and_replay(&build_mirror_x((5200, 5700)))
        .unwrap_or_else(|e| panic!("mirrored legs about x = 0 must succeed: {e:?}"));
    let (lx, ly) = point_xy(&drawn, "pl");
    let (rx, ry) = point_xy(&drawn, "pr");
    assert_eq!(lx + rx, 0, "free mirror_x axis must be x = 0: ({lx}, {rx})");
    assert_eq!(ly, ry, "mirror_x y coordinates must match: ({ly}, {ry})");

    // Vertical mirror_y(free = ["y"]) on vertically mirrored U sites at
    // y in [-5700, -2820] and y in [2820, 5700] (requiring y = 0 nm):
    // constraining both vias near their respective bottom ends must fail, while
    // mirrored bottom/top ends must succeed with ly + ry == 0.
    let u_bot = upright_u(0, -5700, 1600, 2880, 440);
    let u_top = inverted_u(0, 2820, 1600, 2880, 440);
    let build_mirror_y = |top_y_band: (i64, i64)| -> lowering::Request {
        let mut m = empty_request("gf180mcuD");
        add_checked_site_pin(
            &mut m, "u_row", "pb", "XB", "out", "u", "bot_sig", "m3", &u_bot,
        );
        add_checked_site_pin(
            &mut m, "u_row", "pt", "XT", "out", "u", "top_sig", "m3", &u_top,
        );
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("vb", "m3", "m4", Some("pb"), None));
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("vt", "m3", "m4", Some("pt"), None));
        add_rect_pin(
            &mut m,
            "dst_b",
            "bot_sig",
            "m4",
            Rect::new(2400, -5700, 3000, -2820),
        );
        add_rect_pin(
            &mut m,
            "dst_t",
            "top_sig",
            "m4",
            Rect::new(2400, 2820, 3000, 5700),
        );
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "sb_r",
                "m4",
                "vb",
                "dst_b",
                Direction::RIGHT,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "st_r",
                "m4",
                "vt",
                "dst_t",
                Direction::RIGHT,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .correspondences
            .push(graph::Correspondence {
                name: "uy_sym".into(),
                transform: EnumValue::from(Transform::MIRROR_Y),
                about: MessageField::some(graph::Pair {
                    first: "pb".into(),
                    second: "pt".into(),
                    ..Default::default()
                }),
                free: vec![EnumValue::from(CorrAxis::Y)],
                pairs: vec![graph::Pair {
                    first: "vb".into(),
                    second: "vt".into(),
                    ..Default::default()
                }],
                ..Default::default()
            });
        // Hold `vb` in [-5700, -5200] (bottom bar of `u_bot`) via an object ceiling
        // above y = -5200, and hold `vt` in `top_y_band`.
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "bot_ceil",
                request_testing::rect(0, -4900, 1600, -4500),
            ));
        m.graph
            .get_or_insert_default()
            .orders
            .push(graph::SpatialOrder {
                name: "vb_below_ceil".into(),
                direction: EnumValue::from(graph::spatial_order::Direction::BOTTOM_TO_TOP),
                items: vec!["vb".into(), "bot_ceil".into()],
                layers: vec!["m4".into()],
                ..Default::default()
            });
        if top_y_band.1 < 4000 {
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "top_ceil",
                    request_testing::rect(0, top_y_band.1 + 300, 1600, top_y_band.1 + 700),
                ));
            m.graph
                .get_or_insert_default()
                .orders
                .push(graph::SpatialOrder {
                    name: "vt_below_ceil".into(),
                    direction: EnumValue::from(graph::spatial_order::Direction::BOTTOM_TO_TOP),
                    items: vec!["vt".into(), "top_ceil".into()],
                    layers: vec!["m4".into()],
                    ..Default::default()
                });
        } else {
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "top_floor",
                    request_testing::rect(0, top_y_band.0 - 700, 1600, top_y_band.0 - 300),
                ));
            m.graph
                .get_or_insert_default()
                .orders
                .push(graph::SpatialOrder {
                    name: "vt_above_floor".into(),
                    direction: EnumValue::from(graph::spatial_order::Direction::BOTTOM_TO_TOP),
                    items: vec!["top_floor".into(), "vt".into()],
                    layers: vec!["m4".into()],
                    ..Default::default()
                });
        }
        m
    };

    assert!(
        lower_and_replay(&build_mirror_y((2820, 3400))).is_err(),
        "mirror_y(free=[\"y\"]) must reject shifted y axis off exact site symmetry"
    );
    let drawn_y = lower_and_replay(&build_mirror_y((5200, 5700)))
        .unwrap_or_else(|e| panic!("mirrored y bars about y = 0 must succeed: {e:?}"));
    let (bx, by) = point_xy(&drawn_y, "pb");
    let (tx, ty) = point_xy(&drawn_y, "pt");
    assert_eq!(bx, tx, "mirror_y x coordinates must match: ({bx}, {tx})");
    assert_eq!(by + ty, 0, "free mirror_y axis must be y = 0: ({by}, {ty})");
}

#[test]
fn nonrectangular_access_landing_supports_l_and_u_sites_both_pdks() {
    for pdk in PDKS {
        // 1. Downward access() on an L-shaped m3 site with foreign m3 metal
        //    sitting inside the upper-right cavity (above the horizontal arm,
        //    right of the vertical leg).
        let l_site =
            ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                .expect("L-shape");
        let cavity_metal = Rect::new(900, 900, 1400, 2200);

        for (label, dst_rect) in [
            (
                "L-shape downward access to lower destination",
                Rect::new(2800, -1400, 3400, -800),
            ),
            (
                "L-shape downward access forced onto upper vertical leg",
                Rect::new(2800, 1000, 3400, 1600),
            ),
        ] {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "l_row", "p_l", "XL", "y", "l_site", "sig", "m3", &l_site,
            );
            add_drawn(&mut m, "m3", "other", cavity_metal);
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("acc_v", "m3", "m4", None, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p_l",
                    "acc_v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_l".into(),
                    pin: "p_l".into(),
                    landing: "acc_v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            add_rect_pin(&mut m, "dst", "sig", "m4", dst_rect);
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "acc_v",
                    "dst",
                    Direction::RIGHT,
                    0,
                    false,
                ));

            let drawn = lower_and_replay(&m)
                .unwrap_or_else(|e| panic!("{pdk}/{label}: access() must succeed: {e:?}"));
            let (px, py) = point_xy(&drawn, "p_l");
            assert!(
                l_site.contains_point(px, py),
                "{pdk}/{label}: access pin ({px}, {py}) exited exact L-shape"
            );
            assert!(
                drawn.shapes.iter().any(|(_, s)| s.layer == "via3"),
                "{pdk}/{label}: expected via3 cuts at access landing"
            );
            for (owner, s) in &drawn.shapes {
                if s.layer == "m3" {
                    assert!(
                        !s.rect.overlaps(&cavity_metal),
                        "{pdk}/{label}: drawn m3 {s:?} overlapped cavity foreign metal"
                    );
                    if owner == "acc_v" {
                        let inside = l_site.contains_rect(&s.rect);
                        let disjoint = !l_site.overlaps_interior_rect(&s.rect);
                        assert!(
                            inside || disjoint,
                            "{pdk}/{label}: access landing m3 pad {s:?} partially overhung \
                             checked L-shape site"
                        );
                    }
                }
            }
        }

        // 2. Upward access() on an inverted-U m3 site with foreign m3 metal in
        //    the lower cavity.
        let u_site = inverted_u(0, 0, 2200, 1600, 440);
        let u_cavity_metal = Rect::new(800, 0, 1400, 700);
        let mut m_u = empty_request(pdk);
        add_checked_site_pin(
            &mut m_u, "u_row", "p_u", "XU", "a", "u_site", "sig", "m3", &u_site,
        );
        add_drawn(&mut m_u, "m3", "other", u_cavity_metal);
        m_u.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("acc_vu", "m3", "m4", None, None));
        m_u.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "acc_escu",
                "m3",
                "p_u",
                "acc_vu",
                Direction::UP,
                0,
                false,
            ));
        m_u.graph
            .get_or_insert_default()
            .accesses
            .push(graph::NativeAccess {
                name: "acc_u".into(),
                pin: "p_u".into(),
                landing: "acc_vu".into(),
                side: EnumValue::from(AccessSide::UP),
                ..Default::default()
            });
        add_rect_pin(
            &mut m_u,
            "dst_u",
            "sig",
            "m4",
            Rect::new(2800, 2200, 3400, 2800),
        );
        m_u.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_u",
                "m4",
                "acc_vu",
                "dst_u",
                Direction::RIGHT,
                0,
                false,
            ));
        let drawn_u = lower_and_replay(&m_u)
            .unwrap_or_else(|e| panic!("{pdk}: upward access() on inverted-U must succeed: {e:?}"));
        let (ux, uy) = point_xy(&drawn_u, "p_u");
        assert!(
            u_site.contains_point(ux, uy),
            "{pdk}: upward access pin ({ux}, {uy}) exited exact inverted-U"
        );

        // 3. Removing one arm's backing metal must still refuse the access as
        //    uncovered by existing same-net metal.
        let mut m_missing = empty_request(pdk);
        add_checked_site_pin(
            &mut m_missing,
            "l_row",
            "p_l",
            "XL",
            "y",
            "l_site",
            "sig",
            "m3",
            &l_site,
        );
        // Drop the last drawn rectangle of the L-shape so union coverage fails.
        m_missing.placed.get_or_insert_default().shapes.pop();
        m_missing
            .graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("acc_v", "m3", "m4", None, None));
        m_missing
            .graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "acc_esc",
                "m3",
                "p_l",
                "acc_v",
                Direction::DOWN,
                0,
                false,
            ));
        m_missing
            .graph
            .get_or_insert_default()
            .accesses
            .push(graph::NativeAccess {
                name: "acc_l".into(),
                pin: "p_l".into(),
                landing: "acc_v".into(),
                side: EnumValue::from(AccessSide::DOWN),
                ..Default::default()
            });
        add_rect_pin(
            &mut m_missing,
            "dst",
            "sig",
            "m4",
            Rect::new(2800, -1400, 3400, -800),
        );
        m_missing
            .graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_out",
                "m4",
                "acc_v",
                "dst",
                Direction::RIGHT,
                0,
                false,
            ));
        let err = lower_and_replay(&m_missing)
            .expect_err("incomplete metal coverage under nonrectangular site must be refused");
        let Stopped::Failed(failure) = err;
        let Failure::Refused { text, .. } = failure.as_ref() else {
            panic!("{pdk}: expected Failure::Refused for uncovered site, got {failure:?}");
        };
        assert!(
            text.contains("native access window is not covered by existing same-net metal"),
            "{pdk}: unexpected refusal text: {text}"
        );
    }
}

#[test]
fn dotted_names_generate_distinct_nonrectangular_site_choice_binaries() {
    for pdk in PDKS {
        // Two independent nonrectangular U-shaped sites and two distinct landings
        // `(p, a.v)` and `(p.a, v)` whose naive `.`-concatenation would both be
        // `site_pad.p.a.v`. Constrain `(p, a.v)` to its left leg and `(p.a, v)`
        // to its rightmost leg so aliasing their site-choice binaries would force
        // the two landings onto the same rectangle index and fail.
        let u1 = inverted_u(0, 0, 2200, 1600, 440);
        let u2 = inverted_u(3200, 0, 2200, 1600, 440);

        let mut m = empty_request(pdk);
        add_checked_site_pin(&mut m, "u_row", "p", "X1", "out", "u1", "sig1", "m3", &u1);
        add_checked_site_pin(&mut m, "u_row", "p.a", "X2", "out", "u2", "sig2", "m3", &u2);
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("a.v", "m3", "m4", Some("p"), None));
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("v", "m3", "m4", Some("p.a"), None));
        add_rect_pin(
            &mut m,
            "dst1",
            "sig1",
            "m4",
            Rect::new(-1200, 200, -600, 800),
        );
        add_rect_pin(
            &mut m,
            "dst2",
            "sig2",
            "m4",
            Rect::new(6000, 200, 6600, 800),
        );
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s1",
                "m4",
                "a.v",
                "dst1",
                Direction::LEFT,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s2",
                "m4",
                "v",
                "dst2",
                Direction::RIGHT,
                0,
                false,
            ));
        // Pin `(p, a.v)` into `u1`'s left leg [0, 440] and `(p.a, v)` into
        // `u2`'s rightmost leg [4960, 5400].
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "u1_left",
                request_testing::rect(0, 0, 440, 1000),
            ));
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "u2_right",
                request_testing::rect(4960, 0, 5400, 1000),
            ));
        m.graph.get_or_insert_default().withins.push(graph::Within {
            name: "w_left".into(),
            item: "a.v".into(),
            object: "u1_left".into(),
            end: EnumValue::from(WithinEnd::NEITHER),
            points: true,
            ..Default::default()
        });
        m.graph.get_or_insert_default().withins.push(graph::Within {
            name: "w_right".into(),
            item: "v".into(),
            object: "u2_right".into(),
            end: EnumValue::from(WithinEnd::NEITHER),
            points: true,
            ..Default::default()
        });

        let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
            panic!("{pdk}: dotted names (p, a.v) and (p.a, v) must solve independently: {e:?}")
        });
        let (x1, y1) = point_xy(&drawn, "p");
        let (x2, y2) = point_xy(&drawn, "p.a");
        assert!(
            (0..=440).contains(&x1) && u1.contains_point(x1, y1),
            "{pdk}: (p, a.v) at ({x1}, {y1}) must sit in u1's left leg"
        );
        assert!(
            (4960..=5400).contains(&x2) && u2.contains_point(x2, y2),
            "{pdk}: (p.a, v) at ({x2}, {y2}) must sit in u2's rightmost leg"
        );
    }
}

#[test]
fn inverted_u_downward_access_escapes_around_cavity_obstacle_and_rejects_all_arms_blocked() {
    for pdk in PDKS {
        // Inverted-U m3 site (left leg [0, 440], right leg [1760, 2200], top
        // crossbar [0, 2200] × [1160, 1600]) with a tall foreign m3 obstacle
        // inside the cavity extending below both legs: downward access() must
        // solve via an unobstructed leg without needing any external pin-arm
        // constraint, and must fail cleanly when all arms are blocked.
        let u_site = inverted_u(0, 0, 2200, 1600, 440);
        let cavity_metal = Rect::new(820, -600, 1380, 860);
        let build_case = |extra_obstacles: &[Rect]| -> lowering::Request {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "u_row", "p_u", "XU", "a", "u_site", "sig", "m3", &u_site,
            );
            add_drawn(&mut m, "m3", "other", cavity_metal);
            for (i, &obs) in extra_obstacles.iter().enumerate() {
                add_drawn(&mut m, "m3", &format!("blk_{i}"), obs);
            }
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("acc_v", "m3", "m4", None, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p_u",
                    "acc_v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_u".into(),
                    pin: "p_u".into(),
                    landing: "acc_v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            add_rect_pin(
                &mut m,
                "dst",
                "sig",
                "m4",
                Rect::new(2800, -1600, 3400, -1000),
            );
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "acc_v",
                    "dst",
                    Direction::RIGHT,
                    0,
                    false,
                ));
            m
        };

        // 1. Cavity obstacle alone: unobstructed legs allow downward escape
        //    through both decide and draw replay.
        let drawn = lower_and_replay(&build_case(&[])).unwrap_or_else(|e| {
            panic!("{pdk}: downward access() on inverted-U with cavity obstacle failed: {e:?}")
        });
        let (px, py) = point_xy(&drawn, "p_u");
        let (lx, ly) = point_xy(&drawn, "acc_v");
        assert!(
            u_site.contains_point(px, py),
            "{pdk}: pin ({px}, {py}) exited exact inverted-U"
        );
        assert_eq!(px, lx, "{pdk}: downward escape must stay vertical");
        assert!(
            ly <= py,
            "{pdk}: landing y={ly} must be at or below pin y={py}"
        );
        assert!(
            (0..=440).contains(&px) || (1760..=2200).contains(&px),
            "{pdk}: downward escape x={px} must use one of the unobstructed legs"
        );
        for (_, s) in &drawn.shapes {
            if s.layer == "m3" {
                assert!(
                    !s.rect.overlaps(&cavity_metal),
                    "{pdk}: drawn m3 {s:?} overlapped cavity obstacle {cavity_metal:?}"
                );
            }
        }

        // 2. Blocking only the right leg vertically below still leaves the
        //    left leg unobstructed and forces escape down the left leg.
        let right_blocker = Rect::new(1600, -600, 2360, -240);
        let drawn_left = lower_and_replay(&build_case(&[right_blocker])).unwrap_or_else(|e| {
            panic!("{pdk}: downward access() with one leg blocked must escape via left leg: {e:?}")
        });
        let (lpx, lpy) = point_xy(&drawn_left, "p_u");
        assert!(
            (0..=440).contains(&lpx) && u_site.contains_point(lpx, lpy),
            "{pdk}: expected escape via left leg [0, 440], got ({lpx}, {lpy})"
        );

        // 3. Blocking BOTH legs vertically below while destination sits below
        //    all obstacles must fail cleanly.
        let left_blocker = Rect::new(-160, -600, 600, -240);
        assert!(
            lower_and_replay(&build_case(&[left_blocker, right_blocker])).is_err(),
            "{pdk}: downward access() must fail when cavity and both legs are blocked below"
        );

        // 4. Obstructing all three maximal rectangles alongside their windows
        //    must fail cleanly.
        let side_blockers = [
            Rect::new(-200, 0, 640, 1600),
            Rect::new(1560, 0, 2400, 1600),
            Rect::new(0, 1160, 2200, 1600),
        ];
        assert!(
            lower_and_replay(&build_case(&side_blockers)).is_err(),
            "{pdk}: downward access() must fail when every arm is obstructed alongside"
        );
    }
}

#[test]
fn shared_terminal_orthogonal_two_cut_vias_and_access_on_l_shaped_site() {
    for pdk in PDKS {
        // L-shaped m3 site with 700 nm arms:
        // vertical stem [0, 700] × [0, 2400], horizontal arm [0, 2400] × [0, 700],
        // empty upper-right corner [700, 2400] × [700, 2400].
        // Sharing ONE terminal `p_l` across `extra_x` (m3-m4, two_x),
        // `extra_y` (m2-m3, two_y), and downward `access()` (m4, down) must
        // validate each footprint independently against the maximal rectangles
        // and solve + replay cleanly on both PDKs.
        let l_site =
            ExactRegion::from_rects([Rect::new(0, 0, 700, 2400), Rect::new(0, 0, 2400, 700)])
                .expect("L-shape");
        let empty_corner = Rect::new(700, 700, 2400, 2400);

        let mut m = empty_request(pdk);
        add_checked_site_pin(
            &mut m, "l_row", "p_l", "XL", "y", "l_site", "sig", "m3", &l_site,
        );
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via(
                "extra_x",
                "m3",
                "m4",
                Some("p_l"),
                None,
            ));
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via(
                "extra_y",
                "m2",
                "m3",
                Some("p_l"),
                None,
            ));
        add_two_cuts(&mut m, "extra_x", CutsAxis::X);
        add_two_cuts(&mut m, "extra_y", CutsAxis::Y);

        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("acc_v", "m3", "m4", None, None));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "acc_esc",
                "m3",
                "p_l",
                "acc_v",
                Direction::DOWN,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .accesses
            .push(graph::NativeAccess {
                name: "acc_l".into(),
                pin: "p_l".into(),
                landing: "acc_v".into(),
                side: EnumValue::from(AccessSide::DOWN),
                ..Default::default()
            });
        m.graph
            .get_or_insert_default()
            .orders
            .push(graph::SpatialOrder {
                name: "drop".into(),
                direction: EnumValue::from(graph::spatial_order::Direction::TOP_TO_BOTTOM),
                items: vec!["extra_x".into(), "acc_v".into()],
                layers: vec!["m4".into()],
                ..Default::default()
            });
        add_rect_pin(
            &mut m,
            "dst",
            "sig",
            "m4",
            Rect::new(2800, -1600, 3400, -1000),
        );
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_out",
                "m4",
                "acc_v",
                "dst",
                Direction::RIGHT,
                0,
                false,
            ));

        let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
            panic!("{pdk}: shared-terminal two_x + two_y + access() on L-shape failed: {e:?}")
        });
        let (px, py) = point_xy(&drawn, "p_l");
        assert!(
            (0..=700).contains(&px) && (0..=700).contains(&py) && l_site.contains_point(px, py),
            "{pdk}: shared contact ({px}, {py}) must lie in the L-shape corner [0, 700]^2"
        );
        let shared_m3_pads: Vec<Rect> = drawn
            .shapes
            .iter()
            .filter(|(owner, s)| s.layer == "m3" && (owner == "extra_x" || owner == "extra_y"))
            .map(|(_, s)| s.rect)
            .collect();
        assert_eq!(
            shared_m3_pads.len(),
            2,
            "{pdk}: expected m3 pads for both extra_x and extra_y, got {shared_m3_pads:?}"
        );
        for r in &shared_m3_pads {
            assert!(
                l_site.contains_rect(r) && !r.overlaps(&empty_corner),
                "{pdk}: shared-terminal m3 pad {r:?} exited exact L-shape"
            );
        }
        // Confirm the combined bounding box of the two orthogonal pads truly
        // does not fit the L-shape, proving per-footprint checking was needed.
        let combined_bbox = Rect::bounding(shared_m3_pads.iter().copied()).expect("combined bbox");
        assert!(
            !l_site.contains_rect(&combined_bbox),
            "{pdk}: test sanity: combined bbox {combined_bbox:?} must overflow L-shape empty corner"
        );
        for (owner, s) in &drawn.shapes {
            if (owner == "extra_x" && s.layer == "via3")
                || (owner == "extra_y" && s.layer == "via2")
            {
                assert!(
                    l_site.contains_rect(&s.rect),
                    "{pdk}: cut {s:?} of {owner} exited exact L-shape"
                );
            }
        }
        assert!(
            drawn
                .shapes
                .iter()
                .any(|(owner, s)| owner == "acc_v" && s.layer == "via3"),
            "{pdk}: expected via3 cuts at downward access landing"
        );
    }
}

#[test]
fn nonrectangular_access_cut_filling_stays_within_exact_site_both_pdks() {
    for pdk in PDKS {
        for with_junction in [false, true] {
            // L-shaped m3 site ending at x = 2200 nm, with same-net backing m3
            // metal extending past the exported site to x = 3600 nm and a wide
            // 400 nm m4 collector. Cut filling on the access landing (whether
            // bare or aliased at a junction) must clip every added cut and its
            // enclosure to the exact L-shaped site so no cut escapes past
            // x = 2200 nm.
            let l_site =
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                    .expect("L-shape");
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "l_row", "p_l", "XL", "y", "l_site", "sig", "m3", &l_site,
            );
            // Extended unexported same-net backing metal past the site boundary.
            add_drawn(&mut m, "m3", "sig", Rect::new(2200, 0, 3600, 440));
            let via_at = if with_junction {
                m.graph
                    .get_or_insert_default()
                    .nodes
                    .push(request_testing::junction("landing_j", "m3", false));
                Some("landing_j")
            } else {
                None
            };
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("acc_v", "m3", "m4", via_at, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p_l",
                    "acc_v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_l".into(),
                    pin: "p_l".into(),
                    landing: "acc_v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            add_rect_pin(&mut m, "dst", "sig", "m4", Rect::new(3000, 0, 3600, 440));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "acc_v",
                    "dst",
                    Direction::RIGHT,
                    400,
                    false,
                ));

            let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
                panic!(
                    "{pdk} (junction={with_junction}): access() cut-filling clipping test failed: \
                     {e:?}"
                )
            });
            let cuts: Vec<Rect> = drawn
                .shapes
                .iter()
                .filter(|(owner, s)| owner == "acc_v" && s.layer == "via3")
                .map(|(_, s)| s.rect)
                .collect();
            assert!(
                cuts.len() >= 2,
                "{pdk} (junction={with_junction}): expected multiple filled via3 cuts on wide \
                 400 nm collector, got {cuts:?}"
            );
            for cut in &cuts {
                assert!(
                    cut.x1 <= 2200 && l_site.contains_rect(cut),
                    "{pdk} (junction={with_junction}): filled via3 cut {cut:?} escaped exact \
                     L-shaped site (x <= 2200)"
                );
            }
            for (owner, s) in &drawn.shapes {
                if owner == "acc_v" && s.layer == "m3" {
                    assert!(
                        l_site.contains_rect(&s.rect),
                        "{pdk} (junction={with_junction}): acc_v m3 pad {s:?} overhung exact \
                         L-shaped site"
                    );
                }
            }
        }
    }
}

#[test]
fn nonrectangular_access_landing_retains_rotated_pad_orientation_both_pdks() {
    for pdk in PDKS {
        let expected_h = match pdk {
            "gf180mcuD" => 280,
            "sky130A" => 320,
            other => panic!("unexpected pdk {other}"),
        };
        // Both L-shaped sites (440 nm horizontal arm and 320 nm horizontal arm)
        // plus a shallow 320 nm rectangular checked site with a horizontal m4
        // destination spanning y = 0..320 nm require the rotated m3 pad height
        // (280 nm on gf180mcuD, 320 nm on sky130A) because the default 380 nm
        // tall pad cannot fit inside y = 0..320 nm. Test both stated single-cut
        // (fixed multi-orientation via) and free cut choice (choice
        // multi-orientation via, which upgrades to rotated two_x).
        let cases: Vec<(&str, ExactRegion, bool, bool, bool)> = vec![
            (
                "L-shape 440 nm arm with y=0..320 destination (single cut)",
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                    .expect("L-shape 440"),
                false,
                true,
                false,
            ),
            (
                "L-shape 440 nm arm with y=0..320 destination (free cut choice)",
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                    .expect("L-shape 440 free"),
                false,
                false,
                false,
            ),
            (
                "L-shape 320 nm arm with y=0..320 destination (single cut)",
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 320)])
                    .expect("L-shape 320"),
                false,
                true,
                false,
            ),
            (
                "shallow 320 nm rectangular checked site with y=0..320 destination (single cut)",
                ExactRegion::from_rects([Rect::new(0, 0, 2200, 320)]).expect("shallow rect"),
                false,
                true,
                false,
            ),
            (
                "L-shape rotated access landing with end-aligned within (single cut)",
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 320)])
                    .expect("L-shape within"),
                true,
                true,
                false,
            ),
            (
                "L-shape 320 nm arm with junction-aliased access landing (single cut)",
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 320)])
                    .expect("L-shape junction single"),
                false,
                true,
                true,
            ),
            (
                "L-shape 440 nm arm with junction-aliased access landing (free cut choice)",
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                    .expect("L-shape junction free"),
                false,
                false,
                true,
            ),
        ];

        for (label, site, add_end_within, force_single_cut, with_junction) in cases {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "l_row", "p_l", "XL", "y", "l_site", "sig", "m3", &site,
            );
            if site.is_rectangle()
                && let Some(graph::Node {
                    kind: Some(graph::node::Kind::Pin(pin)),
                    ..
                }) = m.graph.get_or_insert_default().nodes.last_mut()
            {
                // A real checked child pin's metal already covers min-area.
                pin.native_area = EnumValue::from(graph::pin::NativeArea::AUTO);
            }
            if force_single_cut {
                add_single_cuts(&mut m, "sig", "acc_v");
            }
            let via_at = if with_junction {
                m.graph
                    .get_or_insert_default()
                    .nodes
                    .push(request_testing::junction("landing_j", "m3", false));
                Some("landing_j")
            } else {
                None
            };
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("acc_v", "m3", "m4", via_at, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p_l",
                    "acc_v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_l".into(),
                    pin: "p_l".into(),
                    landing: "acc_v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            if add_end_within {
                m.objects
                    .get_or_insert_default()
                    .objects
                    .push(request_testing::object(
                        "band",
                        request_testing::rect(0, 0, 2200, 2200),
                    ));
                m.graph.get_or_insert_default().withins.push(graph::Within {
                    name: "align_left".into(),
                    item: "acc_v".into(),
                    object: "band".into(),
                    end: EnumValue::from(WithinEnd::LEFT),
                    ..Default::default()
                });
            }
            add_rect_pin(&mut m, "dst", "sig", "m4", Rect::new(2800, 0, 3400, 320));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "acc_v",
                    "dst",
                    Direction::RIGHT,
                    0,
                    false,
                ));

            let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
                panic!("{pdk}/{label}: rotated access landing must succeed: {e:?}")
            });
            let pads: Vec<Rect> = drawn
                .shapes
                .iter()
                .filter(|(owner, s)| owner == "acc_v" && s.layer == "m3")
                .map(|(_, s)| s.rect)
                .collect();
            assert_eq!(
                pads.len(),
                1,
                "{pdk}/{label}: expected single acc_v m3 pad, got {pads:?}"
            );
            let pad = pads[0];
            assert_eq!(
                pad.y1 - pad.y0,
                expected_h,
                "{pdk}/{label}: expected rotated {expected_h} nm m3 pad height, got {pad:?}"
            );
            if force_single_cut {
                assert_eq!(
                    pad.x1 - pad.x0,
                    380,
                    "{pdk}/{label}: expected rotated single-cut 380 x {expected_h} m3 pad, got {pad:?}"
                );
            } else {
                assert!(
                    pad.x1 - pad.x0 >= 380,
                    "{pdk}/{label}: expected rotated horizontal m3 pad width >= 380, got {pad:?}"
                );
            }
            assert!(
                site.contains_rect(&pad),
                "{pdk}/{label}: rotated acc_v m3 pad {pad:?} exited exact site"
            );
            let cuts: Vec<Rect> = drawn
                .shapes
                .iter()
                .filter(|(owner, s)| owner == "acc_v" && s.layer == "via3")
                .map(|(_, s)| s.rect)
                .collect();
            assert!(
                !cuts.is_empty(),
                "{pdk}/{label}: expected via3 cuts at rotated access landing"
            );
            for cut in &cuts {
                assert!(
                    site.contains_rect(cut),
                    "{pdk}/{label}: via3 cut {cut:?} exited exact site"
                );
            }
        }
    }
}

#[test]
fn junction_aliased_access_landing_enforces_exact_site_symmetry_both_pdks() {
    for pdk in PDKS {
        let l_site =
            ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                .expect("asymmetric L-shape");
        for pair_target in ["acc_v", "landing_j"] {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "l_row", "p_l", "XL", "y", "l_site", "sig", "m3", &l_site,
            );
            add_rect_pin(&mut m, "ref_l", "r1", "m1", Rect::new(-1000, 0, -600, 400));
            add_rect_pin(&mut m, "ref_r", "r2", "m1", Rect::new(600, 0, 1000, 400));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via(
                    "v_ref_l",
                    "m1",
                    "m2",
                    Some("ref_l"),
                    None,
                ));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via(
                    "v_ref_r",
                    "m1",
                    "m2",
                    Some("ref_r"),
                    None,
                ));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::junction("landing_j", "m3", false));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via(
                    "acc_v",
                    "m3",
                    "m4",
                    Some("landing_j"),
                    None,
                ));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p_l",
                    "acc_v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_l".into(),
                    pin: "p_l".into(),
                    landing: "acc_v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            m.graph
                .get_or_insert_default()
                .correspondences
                .push(graph::Correspondence {
                    name: "self_mirror_l".into(),
                    transform: EnumValue::from(Transform::MIRROR_X),
                    about: MessageField::some(graph::Pair {
                        first: "ref_l".into(),
                        second: "ref_r".into(),
                        ..Default::default()
                    }),
                    free: vec![EnumValue::from(CorrAxis::X)],
                    pairs: vec![graph::Pair {
                        first: pair_target.into(),
                        second: pair_target.into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                });

            let err = lower_and_replay(&m).expect_err(&format!(
                "{pdk} ({pair_target}): self-mirroring a junction-aliased access landing on an \
                 asymmetric L-shaped site must be rejected"
            ));
            let Stopped::Failed(failure) = err;
            let text = format!("{failure:?}");
            assert!(
                text.contains("exact site regions"),
                "{pdk} ({pair_target}): expected exact site symmetry refusal, got {text}"
            );
        }
    }
}

#[test]
fn two_layer_landing_preserves_lower_site_cut_clipping_and_orientation_both_pdks() {
    for pdk in PDKS {
        // 1. Cut filling on a via directly at checked m4 site `q` AND serving as
        //    an `access()` landing from checked nonrectangular m3 site `p` must
        //    still clip via3 cuts to `p`'s exact boundary (x <= 2200), never
        //    leaking onto same-net backing m3 extending to x = 3600.
        {
            let p_site =
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                    .expect("L-shape m3");
            let q_rect = Rect::new(0, 0, 3600, 440);
            let q_site = ExactRegion::from_rects([q_rect]).expect("rect m4");

            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_pq", "p", "XL", "y", "sole", "sig", "m3", &p_site,
            );
            if let Some(graph::Node {
                kind: Some(graph::node::Kind::Pin(pin)),
                ..
            }) = m.graph.get_or_insert_default().nodes.last_mut()
            {
                pin.native_area = EnumValue::from(graph::pin::NativeArea::AUTO);
            }
            add_drawn(&mut m, "m3", "sig", Rect::new(0, 0, 3600, 440));
            add_checked_site_pin(
                &mut m, "row_pq", "q", "XU", "y", "sole", "sig", "m4", &q_site,
            );
            add_single_cuts(&mut m, "sig", "v");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("v", "m3", "m4", Some("q"), None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p",
                    "v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_p".into(),
                    pin: "p".into(),
                    landing: "v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "xband",
                    request_testing::rect(1000, 0, 2000, 440),
                ));
            m.graph.get_or_insert_default().withins.push(graph::Within {
                name: "hold_x".into(),
                item: "v".into(),
                object: "xband".into(),
                end: EnumValue::from(WithinEnd::NEITHER),
                ..Default::default()
            });

            let drawn = lower_and_replay(&m)
                .unwrap_or_else(|e| panic!("{pdk}: two-layer landing must lower: {e:?}"));
            let cuts: Vec<Rect> = drawn
                .shapes
                .iter()
                .filter(|(owner, s)| owner == "v" && s.layer == "via3")
                .map(|(_, s)| s.rect)
                .collect();
            assert!(
                !cuts.is_empty(),
                "{pdk}: expected via3 cuts on two-layer landing"
            );
            for cut in &cuts {
                assert!(
                    cut.x1 <= 2200 && p_site.contains_rect(cut) && q_rect.contains(cut),
                    "{pdk}: via3 cut {cut:?} exited lower m3 site (x <= 2200) or upper m4 site"
                );
            }
        }

        // 2. Reducing `p`'s horizontal arm to 340 nm requires the rotated m3
        //    pad while keeping the default m4 pad inside `q`.
        {
            let p_narrow =
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 340)])
                    .expect("narrow-arm L-shape m3");
            let q_rect = Rect::new(0, 0, 3600, 440);
            let q_site = ExactRegion::from_rects([q_rect]).expect("rect m4");

            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_pq", "p", "XL", "y", "sole", "sig", "m3", &p_narrow,
            );
            if let Some(graph::Node {
                kind: Some(graph::node::Kind::Pin(pin)),
                ..
            }) = m.graph.get_or_insert_default().nodes.last_mut()
            {
                pin.native_area = EnumValue::from(graph::pin::NativeArea::AUTO);
            }
            add_checked_site_pin(
                &mut m, "row_pq", "q", "XU", "y", "sole", "sig", "m4", &q_site,
            );
            add_single_cuts(&mut m, "sig", "v");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("v", "m3", "m4", Some("q"), None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p",
                    "v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_p".into(),
                    pin: "p".into(),
                    landing: "v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "xband",
                    request_testing::rect(1000, 0, 2000, 440),
                ));
            m.graph.get_or_insert_default().withins.push(graph::Within {
                name: "hold_x".into(),
                item: "v".into(),
                object: "xband".into(),
                end: EnumValue::from(WithinEnd::NEITHER),
                ..Default::default()
            });

            let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
                panic!("{pdk}: narrow-arm two-layer landing must pick rotated m3 pad: {e:?}")
            });
            let m3_pads: Vec<Rect> = drawn
                .shapes
                .iter()
                .filter(|(owner, s)| owner == "v" && s.layer == "m3")
                .map(|(_, s)| s.rect)
                .collect();
            assert_eq!(m3_pads.len(), 1, "{pdk}: expected one v m3 pad");
            assert!(
                p_narrow.contains_rect(&m3_pads[0]),
                "{pdk}: rotated m3 pad {:?} exited narrow L-shape arm",
                m3_pads[0]
            );
            let m4_pads: Vec<Rect> = drawn
                .shapes
                .iter()
                .filter(|(owner, s)| owner == "v" && s.layer == "m4")
                .map(|(_, s)| s.rect)
                .collect();
            assert_eq!(m4_pads.len(), 1, "{pdk}: expected one v m4 pad");
            assert!(
                q_rect.contains(&m4_pads[0]),
                "{pdk}: m4 pad {:?} exited upper checked site q",
                m4_pads[0]
            );
        }
    }
}

#[test]
fn two_layer_landing_enforces_exact_site_symmetry_on_both_layers_both_pdks() {
    for pdk in PDKS {
        let p_site =
            ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                .expect("asymmetric L-shape m3");
        let q_site = ExactRegion::from_rects([Rect::new(0, 0, 3600, 440)]).expect("rect m4");

        let mut m = empty_request(pdk);
        add_checked_site_pin(
            &mut m, "row_pq", "p", "XL", "y", "sole", "sig", "m3", &p_site,
        );
        add_checked_site_pin(
            &mut m, "row_pq", "q", "XU", "y", "sole", "sig", "m4", &q_site,
        );
        add_single_cuts(&mut m, "sig", "v");
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("v", "m3", "m4", Some("q"), None));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "acc_esc",
                "m3",
                "p",
                "v",
                Direction::DOWN,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .accesses
            .push(graph::NativeAccess {
                name: "acc_p".into(),
                pin: "p".into(),
                landing: "v".into(),
                side: EnumValue::from(AccessSide::DOWN),
                ..Default::default()
            });
        m.graph
            .get_or_insert_default()
            .correspondences
            .push(graph::Correspondence {
                name: "self_mirror_two_layer".into(),
                transform: EnumValue::from(Transform::MIRROR_X),
                about: MessageField::some(graph::Pair {
                    first: "q".into(),
                    second: "q".into(),
                    ..Default::default()
                }),
                pairs: vec![graph::Pair {
                    first: "v".into(),
                    second: "v".into(),
                    ..Default::default()
                }],
                ..Default::default()
            });

        let err = lower_and_replay(&m).expect_err(&format!(
            "{pdk}: self-mirroring a two-layer landing with an asymmetric lower L-shape must fail"
        ));
        let Stopped::Failed(failure) = err;
        let text = format!("{failure:?}");
        assert!(
            text.contains("exact site regions"),
            "{pdk}: expected exact site symmetry refusal, got {text}"
        );
    }
}

#[test]
fn c_shaped_site_allows_downward_escape_into_interior_cavity_both_pdks() {
    for pdk in PDKS {
        let c_site = ExactRegion::from_rects([
            Rect::new(0, 0, 440, 3000),
            Rect::new(0, 2560, 3000, 3000),
            Rect::new(0, 0, 3000, 440),
        ])
        .expect("C-shape m3");

        let mut m = empty_request(pdk);
        add_checked_site_pin(
            &mut m, "row_c", "p", "XC", "y", "sole", "sig", "m3", &c_site,
        );
        add_rect_pin(
            &mut m,
            "dst",
            "sig",
            "m4",
            Rect::new(3600, 1000, 4200, 1600),
        );
        add_single_cuts(&mut m, "sig", "v");
        m.graph
            .get_or_insert_default()
            .nodes
            .push(request_testing::via("v", "m3", "m4", None, None));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "acc_esc",
                "m3",
                "p",
                "v",
                Direction::DOWN,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "s_out",
                "m4",
                "v",
                "dst",
                Direction::RIGHT,
                0,
                false,
            ));
        m.graph
            .get_or_insert_default()
            .accesses
            .push(graph::NativeAccess {
                name: "acc_c".into(),
                pin: "p".into(),
                landing: "v".into(),
                side: EnumValue::from(AccessSide::DOWN),
                ..Default::default()
            });
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "xband",
                request_testing::rect(1200, 0, 2400, 3000),
            ));
        m.graph.get_or_insert_default().withins.push(graph::Within {
            name: "hold_x".into(),
            item: "v".into(),
            object: "xband".into(),
            end: EnumValue::from(WithinEnd::NEITHER),
            ..Default::default()
        });

        let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
            panic!("{pdk}: C-shape downward escape into interior cavity must succeed: {e:?}")
        });
        let pads: Vec<Rect> = drawn
            .shapes
            .iter()
            .filter(|(owner, s)| owner == "v" && s.layer == "m3")
            .map(|(_, s)| s.rect)
            .collect();
        assert_eq!(pads.len(), 1, "{pdk}: expected single v m3 pad");
        let pad = pads[0];
        assert!(
            !c_site.overlaps_interior_rect(&pad)
                && pad.x0 >= 440
                && pad.y0 >= 440
                && pad.y1 <= 2560,
            "{pdk}: expected v m3 pad strictly inside C-shape cavity, got {pad:?}"
        );
    }
}

#[test]
fn rectangular_checked_site_access_is_invariant_to_native_metal_subdivision_both_pdks() {
    for pdk in PDKS {
        let rect_site = ExactRegion::from_rects([Rect::new(0, 0, 2200, 440)]).expect("rect m3");
        for split in [false, true] {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_r", "p", "XR", "y", "sole", "sig", "m3", &rect_site,
            );
            if split {
                // Replace the single m3 backing rectangle with two overlapping
                // rectangles whose union is identical.
                let shapes = &mut m.placed.get_or_insert_default().shapes;
                shapes.retain(|s| s.layer != "m3");
                add_drawn(&mut m, "m3", "sig", Rect::new(0, 0, 1200, 440));
                add_drawn(&mut m, "m3", "sig", Rect::new(1000, 0, 2200, 440));
            }
            if let Some(graph::Node {
                kind: Some(graph::node::Kind::Pin(pin)),
                ..
            }) = m.graph.get_or_insert_default().nodes.last_mut()
            {
                pin.native_area = EnumValue::from(graph::pin::NativeArea::REQUIRED);
            }
            add_rect_pin(
                &mut m,
                "dst",
                "sig",
                "m4",
                Rect::new(2800, -1000, 3400, -600),
            );
            add_single_cuts(&mut m, "sig", "v");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("v", "m3", "m4", None, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p",
                    "v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "v",
                    "dst",
                    Direction::RIGHT,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_r".into(),
                    pin: "p".into(),
                    landing: "v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });

            let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
                panic!("{pdk} (split={split}): rectangular checked site access must succeed: {e:?}")
            });
            assert!(
                drawn
                    .shapes
                    .iter()
                    .any(|(owner, s)| owner == "v" && s.layer == "via3"),
                "{pdk} (split={split}): expected drawn via3 cut"
            );
        }
    }
}

#[test]
fn nonrectangular_site_cavity_island_is_not_connected_by_bounding_box_both_pdks() {
    for pdk in PDKS {
        let l_site =
            ExactRegion::from_rects([Rect::new(0, 0, 440, 3440), Rect::new(0, 3000, 3200, 3440)])
                .expect("inverted L-shape m3");
        let mut m = empty_request(pdk);
        add_checked_site_pin(
            &mut m, "row_l", "p", "XL", "y", "sole", "sig", "m3", &l_site,
        );
        // Isolated same-net island inside the L-shape's empty cavity.
        add_drawn(&mut m, "m3", "sig", Rect::new(1900, 1200, 2400, 2000));
        add_rect_pin(&mut m, "dst", "sig", "m3", Rect::new(1400, -600, 1800, 0));
        m.graph
            .get_or_insert_default()
            .segments
            .push(request_testing::segment(
                "esc",
                "m3",
                "p",
                "dst",
                Direction::DOWN,
                400,
                false,
            ));
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "xcol",
                request_testing::rect(1400, -600, 1800, 3440),
            ));
        m.graph.get_or_insert_default().withins.push(graph::Within {
            name: "hold_p_x".into(),
            item: "esc".into(),
            object: "xcol".into(),
            end: EnumValue::from(WithinEnd::NEITHER),
            ..Default::default()
        });

        let err = lower_and_replay(&m).expect_err(&format!(
            "{pdk}: isolated same-net island in L-shape cavity must be rejected as unseparated, \
             not bridged by $native_fill"
        ));
        let Stopped::Failed(failure) = err;
        let text = format!("{failure:?}");
        assert!(
            text.contains("Unseparated") || text.contains("conflict") || text.contains("apart"),
            "{pdk}: expected separation refusal against isolated cavity island, got {text}"
        );
    }
}

#[test]
fn split_same_net_backing_below_l_site_preserves_access_feasibility_both_pdks() {
    for pdk in PDKS {
        let l_site =
            ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                .expect("L-shape m3");
        for split in [false, true] {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_l", "p", "XL", "y", "sole", "sig", "m3", &l_site,
            );
            if let Some(graph::Node {
                kind: Some(graph::node::Kind::Pin(pin)),
                ..
            }) = m.graph.get_or_insert_default().nodes.last_mut()
            {
                pin.native_area = EnumValue::from(graph::pin::NativeArea::AUTO);
            }
            if split {
                add_drawn(&mut m, "m3", "sig", Rect::new(0, -1200, 1100, 0));
                add_drawn(&mut m, "m3", "sig", Rect::new(1100, -1200, 2200, 0));
            } else {
                add_drawn(&mut m, "m3", "sig", Rect::new(0, -1200, 2200, 440));
            }
            add_rect_pin(
                &mut m,
                "dst",
                "sig",
                "m4",
                Rect::new(2800, -1960, 3400, -1560),
            );
            add_single_cuts(&mut m, "sig", "v");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("v", "m3", "m4", None, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p",
                    "v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "v",
                    "dst",
                    Direction::RIGHT,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_l".into(),
                    pin: "p".into(),
                    landing: "v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });

            lower_and_replay(&m).unwrap_or_else(|e| {
                panic!(
                    "{pdk} (split={split}): downward access across extended backing metal must \
                     succeed regardless of subdivision: {e:?}"
                )
            });
        }
    }
}

#[test]
fn same_layer_direct_and_escaped_access_keeps_symmetry_and_cut_filling_both_pdks() {
    for pdk in PDKS {
        let p_rect = Rect::new(0, 1800, 2200, 2240);
        let q_rect = Rect::new(0, 0, 2200, 440);
        let p_site = ExactRegion::from_rects([p_rect]).expect("p rect");
        let q_site = ExactRegion::from_rects([q_rect]).expect("q rect");

        // 1. Self-mirror of `v` directly at `q` while also landing downward
        //    `access` from `p` on the same layer must pair `q` with `q` and
        //    `p` with `p`, never comparing `p` against `q`.
        {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_pq", "p", "XP", "y", "sole", "sig", "m3", &p_site,
            );
            add_checked_site_pin(
                &mut m, "row_pq", "q", "XQ", "y", "sole", "sig", "m3", &q_site,
            );
            add_single_cuts(&mut m, "sig", "v");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("v", "m3", "m4", Some("q"), None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p",
                    "v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_p".into(),
                    pin: "p".into(),
                    landing: "v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            m.graph
                .get_or_insert_default()
                .correspondences
                .push(graph::Correspondence {
                    name: "self_mirror_same_layer".into(),
                    transform: EnumValue::from(Transform::MIRROR_X),
                    about: MessageField::some(graph::Pair {
                        first: "q".into(),
                        second: "q".into(),
                        ..Default::default()
                    }),
                    pairs: vec![graph::Pair {
                        first: "v".into(),
                        second: "v".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                });

            lower_and_replay(&m).unwrap_or_else(|e| {
                panic!(
                    "{pdk}: same-layer direct+access self-mirror of two symmetric sites must \
                     succeed: {e:?}"
                )
            });
        }

        // 2. Without symmetry, escaping past checked `p` to direct landing `q`
        //    under a 400 nm m4 collector must fill redundant cuts inside `q`.
        {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_pq", "p", "XP", "y", "sole", "sig", "m3", &p_site,
            );
            add_checked_site_pin(
                &mut m, "row_pq", "q", "XQ", "y", "sole", "sig", "m3", &q_site,
            );
            add_rect_pin(&mut m, "dst", "sig", "m4", Rect::new(2800, 0, 3400, 440));
            add_single_cuts(&mut m, "sig", "v");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("v", "m3", "m4", Some("q"), None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p",
                    "v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "v",
                    "dst",
                    Direction::RIGHT,
                    400,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_p".into(),
                    pin: "p".into(),
                    landing: "v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "xband",
                    request_testing::rect(800, 0, 1400, 440),
                ));
            m.graph.get_or_insert_default().withins.push(graph::Within {
                name: "hold_x".into(),
                item: "v".into(),
                object: "xband".into(),
                end: EnumValue::from(WithinEnd::NEITHER),
                ..Default::default()
            });

            let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
                panic!("{pdk}: escaped same-layer access at q must lower: {e:?}")
            });
            let cuts: Vec<Rect> = drawn
                .shapes
                .iter()
                .filter(|(owner, s)| owner == "v" && s.layer == "via3")
                .map(|(_, s)| s.rect)
                .collect();
            let expected_min = if pdk == "sky130A" { 3 } else { 2 };
            assert!(
                cuts.len() >= expected_min,
                "{pdk}: expected at least {expected_min} cuts inside q, got {cuts:?}"
            );
            for cut in &cuts {
                assert!(q_rect.contains(cut), "{pdk}: cut {cut:?} escaped q");
            }
        }
    }
}

#[test]
fn split_backing_straddled_by_via_pad_fills_notch_both_pdks() {
    for pdk in PDKS {
        let l_site =
            ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                .expect("L-shape m3");
        for split in [false, true] {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_l", "p", "XL", "y", "sole", "sig", "m3", &l_site,
            );
            if let Some(graph::Node {
                kind: Some(graph::node::Kind::Pin(pin)),
                ..
            }) = m.graph.get_or_insert_default().nodes.last_mut()
            {
                pin.native_area = EnumValue::from(graph::pin::NativeArea::AUTO);
            }
            if split {
                add_drawn(&mut m, "m3", "sig", Rect::new(0, -1200, 1100, 0));
                add_drawn(&mut m, "m3", "sig", Rect::new(1100, -1200, 2200, 0));
            } else {
                add_drawn(&mut m, "m3", "sig", Rect::new(0, -1200, 2200, 0));
            }
            add_rect_pin(
                &mut m,
                "dst",
                "sig",
                "m4",
                Rect::new(2800, -1820, 3400, -1420),
            );
            add_single_cuts(&mut m, "sig", "v");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("v", "m3", "m4", None, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "acc_esc",
                    "m3",
                    "p",
                    "v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "v",
                    "dst",
                    Direction::RIGHT,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_l".into(),
                    pin: "p".into(),
                    landing: "v".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "xband",
                    request_testing::rect(1095, -2000, 1105, 2200),
                ));
            m.graph.get_or_insert_default().withins.push(graph::Within {
                name: "hold_x".into(),
                item: "v".into(),
                object: "xband".into(),
                points: true,
                end: EnumValue::from(WithinEnd::NEITHER),
                ..Default::default()
            });

            lower_and_replay(&m).unwrap_or_else(|e| {
                panic!(
                    "{pdk} (split={split}): via pad straddling split backing seam must fill \
                     notch identically to unsplit: {e:?}"
                )
            });
        }
    }
}

#[test]
fn singleton_symmetry_refuses_mismatched_direct_vs_access_roles_and_shared_access_keeps_all_clamps()
{
    for pdk in PDKS {
        // 1. Direct via `a` at checked L-site `p` cannot pair with access-only
        //    via `b` from mirrored L-site `q`.
        {
            let p_site =
                ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                    .expect("left L");
            let q_site = ExactRegion::from_rects([
                Rect::new(5560, 0, 6000, 2200),
                Rect::new(3800, 0, 6000, 440),
            ])
            .expect("right L");
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_pq", "p", "XL", "y", "sole", "sig", "m3", &p_site,
            );
            add_checked_site_pin(
                &mut m, "row_pq", "q", "XR", "y", "sole", "sig", "m3", &q_site,
            );
            add_single_cuts(&mut m, "sig", "va");
            add_single_cuts(&mut m, "sig", "vb");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("va", "m3", "m4", Some("p"), None));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("vb", "m3", "m4", None, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "esc_b",
                    "m3",
                    "q",
                    "vb",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "bridge",
                    "m4",
                    "va",
                    "vb",
                    Direction::RIGHT,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .accesses
                .push(graph::NativeAccess {
                    name: "acc_q".into(),
                    pin: "q".into(),
                    landing: "vb".into(),
                    side: EnumValue::from(AccessSide::DOWN),
                    ..Default::default()
                });
            m.graph
                .get_or_insert_default()
                .correspondences
                .push(graph::Correspondence {
                    name: "mismatch_role".into(),
                    transform: EnumValue::from(Transform::MIRROR_X),
                    about: MessageField::some(graph::Pair {
                        first: "p".into(),
                        second: "q".into(),
                        ..Default::default()
                    }),
                    pairs: vec![graph::Pair {
                        first: "va".into(),
                        second: "vb".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                });

            let err = lower_and_replay(&m).expect_err(&format!(
                "{pdk}: pairing a direct checked-site via with an access-only via must be refused"
            ));
            let Stopped::Failed(failure) = err;
            let text = format!("{failure:?}");
            assert!(
                text.contains("exact site regions"),
                "{pdk}: expected exact site symmetry refusal, got {text}"
            );
        }

        // 2. Shared access landing between two checked sites keeps both clamps
        //    regardless of access declaration order.
        let p_site =
            ExactRegion::from_rects([Rect::new(0, 0, 440, 2200), Rect::new(0, 0, 2200, 440)])
                .expect("upper L");
        let q_site = ExactRegion::from_rects([Rect::new(0, -1800, 2200, -1360)]).expect("lower q");
        for reversed in [false, true] {
            let mut m = empty_request(pdk);
            add_checked_site_pin(
                &mut m, "row_pq", "p", "XU", "y", "sole", "sig", "m3", &p_site,
            );
            if let Some(graph::Node {
                kind: Some(graph::node::Kind::Pin(pin)),
                ..
            }) = m.graph.get_or_insert_default().nodes.last_mut()
            {
                pin.native_area = EnumValue::from(graph::pin::NativeArea::AUTO);
            }
            add_drawn(&mut m, "m3", "sig", Rect::new(0, 0, 3600, 440));
            add_checked_site_pin(
                &mut m, "row_pq", "q", "XL", "y", "sole", "sig", "m3", &q_site,
            );
            if let Some(graph::Node {
                kind: Some(graph::node::Kind::Pin(pin)),
                ..
            }) = m.graph.get_or_insert_default().nodes.last_mut()
            {
                pin.native_area = EnumValue::from(graph::pin::NativeArea::AUTO);
            }
            add_rect_pin(&mut m, "dst", "sig", "m4", Rect::new(3800, 0, 4400, 440));
            add_single_cuts(&mut m, "sig", "v");
            m.graph
                .get_or_insert_default()
                .nodes
                .push(request_testing::via("v", "m3", "m4", None, None));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "esc_p",
                    "m3",
                    "p",
                    "v",
                    Direction::DOWN,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "esc_q",
                    "m3",
                    "q",
                    "v",
                    Direction::UP,
                    0,
                    false,
                ));
            m.graph
                .get_or_insert_default()
                .segments
                .push(request_testing::segment(
                    "s_out",
                    "m4",
                    "v",
                    "dst",
                    Direction::RIGHT,
                    400,
                    false,
                ));
            let acc_p = graph::NativeAccess {
                name: "acc_p".into(),
                pin: "p".into(),
                landing: "v".into(),
                side: EnumValue::from(AccessSide::DOWN),
                ..Default::default()
            };
            let acc_q = graph::NativeAccess {
                name: "acc_q".into(),
                pin: "q".into(),
                landing: "v".into(),
                side: EnumValue::from(AccessSide::UP),
                ..Default::default()
            };
            let accs = if reversed {
                vec![acc_q, acc_p]
            } else {
                vec![acc_p, acc_q]
            };
            m.graph.get_or_insert_default().accesses.extend(accs);
            m.objects
                .get_or_insert_default()
                .objects
                .push(request_testing::object(
                    "xband",
                    request_testing::rect(1000, 0, 2000, 440),
                ));
            m.graph.get_or_insert_default().withins.push(graph::Within {
                name: "hold_x".into(),
                item: "v".into(),
                object: "xband".into(),
                end: EnumValue::from(WithinEnd::NEITHER),
                ..Default::default()
            });

            let drawn = lower_and_replay(&m).unwrap_or_else(|e| {
                panic!("{pdk} (reversed={reversed}): shared access landing must lower: {e:?}")
            });
            let cuts: Vec<Rect> = drawn
                .shapes
                .iter()
                .filter(|(owner, s)| owner == "v" && s.layer == "via3")
                .map(|(_, s)| s.rect)
                .collect();
            assert!(
                !cuts.is_empty(),
                "{pdk} (reversed={reversed}): expected cuts"
            );
            for cut in &cuts {
                assert!(
                    cut.x1 <= 2200 && p_site.contains_rect(cut),
                    "{pdk} (reversed={reversed}): shared access cut {cut:?} escaped p_site (x <= 2200)"
                );
            }
        }
    }
}
