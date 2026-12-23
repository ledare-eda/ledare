// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::{EnumValue, Message, MessageField};
use physical_interface_rust_proto::ledare::{
    CanonicalRegion, InterfaceIdentity, RegionSlab, YInterval as YIntervalPb,
};

use super::*;
use crate::proto_rect;

#[test]
fn validate_drawing_bindings_accepts_consistent_bindings_and_rejects_mismatches() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Placement, Shape};
    use physical_interface_rust_proto::ledare::{
        FinishingProvenance, ForwardedCopy, LayerOwnership, PlacedInstanceBinding, RunContribution,
        SiteBacking, SitePoint, SourceHandle, SourceLocation, TerminalPiece,
    };

    let child_cell = Cell {
        name: "leaf_child".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![Shape {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 200, 200))),
                ..Default::default()
            }],
            pins: vec![Pin {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 200, 200))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_cell = Cell {
        name: "top_block".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                // 0: wire
                Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                    scope: String::new(),
                    ..Default::default()
                },
                // 1: overlapping contribution at identical coordinates
                Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                    scope: String::new(),
                    ..Default::default()
                },
                // 2: via cut
                Shape {
                    layer: "via1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(50, 50, 150, 150))),
                    scope: String::new(),
                    ..Default::default()
                },
                // 3: device terminal
                Shape {
                    layer: "diff".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 300, 200, 500))),
                    scope: "sub".to_string(),
                    ..Default::default()
                },
                // 4: finishing relaxed strip
                Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 200, 400, 260))),
                    relaxed_strip: true,
                    scope: String::new(),
                    ..Default::default()
                },
                // 5: forwarded copy shape
                Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 200))),
                    scope: "X1".to_string(),
                    ..Default::default()
                },
            ],
            pins: vec![
                Pin {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                    scope: String::new(),
                    ..Default::default()
                },
                Pin {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 200))),
                    scope: "X1".to_string(),
                    ..Default::default()
                },
            ],
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "leaf_child".to_string(),
                x: 1000,
                y: 0,
                rotation: 90,
                mirror: true,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let lib = Library {
        top: "top_block".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![child_cell, top_cell],
        ..Default::default()
    };
    let tree = Tree::read(lib.encode_to_vec()).unwrap();

    let valid = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "top_block".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        source_handles: vec![SourceHandle {
            handle: "wire_a".to_string(),
            kind: "wire".to_string(),
            scope: String::new(),
            location: MessageField::some(SourceLocation {
                file: "top.stk".to_string(),
                line: 3,
                column: 1,
                end_line: 3,
                end_column: 12,
                ..Default::default()
            }),
            along_handle: "t0".to_string(),
            orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
            ..Default::default()
        }],
        run_contributions: vec![
            RunContribution {
                contribution_id: "c0".to_string(),
                run_id: "r0".to_string(),
                scope: String::new(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                shape_index: 0,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c1".to_string(),
                run_id: "r0".to_string(),
                scope: String::new(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                shape_index: 1,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_PAD),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c2".to_string(),
                run_id: String::new(),
                scope: String::new(),
                layer: "via1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(50, 50, 150, 150))),
                shape_index: 2,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c3".to_string(),
                run_id: String::new(),
                scope: "sub".to_string(),
                layer: "diff".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 300, 200, 500))),
                shape_index: 3,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_TERMINAL),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c4".to_string(),
                run_id: String::new(),
                scope: String::new(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 200, 400, 260))),
                shape_index: 4,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_RELAXED_STRIP),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c5".to_string(),
                run_id: String::new(),
                scope: "X1".to_string(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 200))),
                shape_index: 5,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_FORWARDED_COPY),
                ..Default::default()
            },
        ],
        instances: vec![PlacedInstanceBinding {
            instance: "X1".to_string(),
            scope: String::new(),
            child_field: "leaf".to_string(),
            child_target_label: "@@//pkg:leaf".to_string(),
            child_top_cell: "leaf_child".to_string(),
            child_interface_digest: String::new(),
            x: 1000,
            y: 0,
            rotation: 90,
            mirror: true,
            ..Default::default()
        }],
        terminal_pieces: vec![TerminalPiece {
            piece_id: "sub/t0".to_string(),
            scope: "sub".to_string(),
            owner: "nmos".to_string(),
            terminal: "diff".to_string(),
            layer: "diff".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(0, 300, 200, 500))),
            shape_index: 3,
            endpoints: vec!["M1.d".to_string()],
            ..Default::default()
        }],
        layer_ownership: vec![
            LayerOwnership {
                layer: "m1".to_string(),
                net: "a".to_string(),
                owner_id: "v0".to_string(),
                via_name: "v0".to_string(),
                scope: String::new(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                shape_index: 1,
                is_via_cut: false,
                is_via_pad: true,
                ..Default::default()
            },
            LayerOwnership {
                layer: "via1".to_string(),
                net: "a".to_string(),
                owner_id: "v0".to_string(),
                via_name: "v0".to_string(),
                scope: String::new(),
                rect: MessageField::some(proto_rect(Rect::new(50, 50, 150, 150))),
                shape_index: 2,
                is_via_cut: true,
                is_via_pad: false,
                ..Default::default()
            },
        ],
        forwarded_copies: vec![ForwardedCopy {
            scope: "X1".to_string(),
            instance: "X1".to_string(),
            child_port: "a".to_string(),
            child_site_key: String::new(),
            parent_port: "a".to_string(),
            parent_site_key: String::new(),
            layer: "m1".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 200))),
            pin_index: 1,
            ..Default::default()
        }],
        finishing_provenance: vec![FinishingProvenance {
            kind: EnumValue::from(FinishingKind::FINISHING_RELAXED_STRIP),
            scope: String::new(),
            layer: "m1".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(0, 200, 400, 260))),
            shape_index: 4,
            owner_id: "t_a".to_string(),
            reason: "relaxed_line_width".to_string(),
            origin_shape_index: Some(0),
            origin_contribution_id: "c0".to_string(),
            ..Default::default()
        }],
        site_backings: vec![SiteBacking {
            port: "a".to_string(),
            site_key: String::new(),
            pin_indices: vec![0, 1],
            pin_shape_ordinals: vec![0, 1],
            shape_indices: vec![0, 1, 5],
            contribution_ids: vec!["c0".to_string(), "c1".to_string(), "c5".to_string()],
            representative_points: vec![SitePoint {
                layer: "m1".to_string(),
                x_nm: 200,
                y_nm: 100,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    validate_drawing_bindings(&valid, &tree).expect("valid DrawingBindings must pass");

    // Negative cases:
    // 1. Out-of-bounds shape_index
    let mut bad = valid.clone();
    bad.run_contributions[0].shape_index = 99;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("out of bounds"), "{err}");

    // 2. Rect mismatch on shape_index
    let mut bad = valid.clone();
    bad.run_contributions[0].rect = MessageField::some(proto_rect(Rect::new(0, 0, 401, 200)));
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("rect"), "{err}");

    // 3. Layer mismatch on shape_index
    let mut bad = valid.clone();
    bad.terminal_pieces[0].layer = "m1".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("layer"), "{err}");

    // 4. Net mismatch on shape_index
    let mut bad = valid.clone();
    bad.finishing_provenance[0].net = "b".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("net"), "{err}");

    // 5. Scope mismatch on shape_index
    let mut bad = valid.clone();
    bad.terminal_pieces[0].scope = "wrong_scope".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("scope"), "{err}");

    // 6. Both is_via_cut and is_via_pad set
    let mut bad = valid.clone();
    bad.layer_ownership[0].is_via_cut = true;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("is_via_cut"), "{err}");

    // 7. Out-of-bounds pin_index in forwarded_copies
    let mut bad = valid.clone();
    bad.forwarded_copies[0].pin_index = 5;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("pin_index"), "{err}");

    // 8. Unknown contribution_id in site_backings
    let mut bad = valid.clone();
    bad.site_backings[0]
        .contribution_ids
        .push("missing".to_string());
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("unknown contribution_id"), "{err}");

    // 9. Duplicate contribution_id
    let mut bad = valid.clone();
    bad.run_contributions[1].contribution_id = "c0".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        err.to_string().contains("duplicate contribution_id"),
        "{err}"
    );

    // 10. Placement mismatch on PlacedInstanceBinding
    let mut bad = valid.clone();
    bad.instances[0].rotation = 180;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("placement"), "{err}");

    // 11. Missing PlacedInstanceBinding
    let mut bad = valid.clone();
    bad.instances.clear();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        err.to_string().contains("missing PlacedInstanceBinding"),
        "{err}"
    );

    // 12. Format version mismatch
    let mut bad = valid.clone();
    bad.format_version = 99;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        matches!(err, InterfaceError::UnsupportedFormatVersion { .. }),
        "{err}"
    );

    // 13. Multiple distinct child_site_keys partitioning one forwarded pin rect
    // (each contained within pin.rect) pass validation.
    let mut multi_site = valid.clone();
    multi_site.forwarded_copies = vec![
        ForwardedCopy {
            scope: "X1".to_string(),
            instance: "X1".to_string(),
            child_port: "a".to_string(),
            child_site_key: "north".to_string(),
            parent_port: "a".to_string(),
            parent_site_key: String::new(),
            layer: "m1".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(1000, 100, 1200, 200))),
            pin_index: 1,
            ..Default::default()
        },
        ForwardedCopy {
            scope: "X1".to_string(),
            instance: "X1".to_string(),
            child_port: "a".to_string(),
            child_site_key: "south".to_string(),
            parent_port: "a".to_string(),
            parent_site_key: String::new(),
            layer: "m1".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 100))),
            pin_index: 1,
            ..Default::default()
        },
    ];
    validate_drawing_bindings(&multi_site, &tree)
        .expect("contained multi-site forwarded copies must pass");

    // 14. ForwardedCopy rect extending outside the referenced pin rect is rejected.
    let mut bad = multi_site.clone();
    bad.forwarded_copies[0].rect = MessageField::some(proto_rect(Rect::new(1000, 100, 1201, 200)));
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("not contained"), "{err}");

    // 15. Duplicate (pin_index, instance, child_port, child_site_key) is rejected.
    let mut bad = multi_site.clone();
    bad.forwarded_copies[1].child_site_key = "north".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        err.to_string().contains("duplicate forwarded copy"),
        "{err}"
    );

    // 16. Duplicate (port, site_key) in site_backings is rejected.
    let mut bad = valid.clone();
    bad.site_backings.push(valid.site_backings[0].clone());
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("duplicate site_backing"), "{err}");

    // 17. Mixing empty site_key with multiple site_backings on one port is rejected.
    let mut bad = valid.clone();
    let mut second = valid.site_backings[0].clone();
    second.site_key = "pin_1".to_string();
    bad.site_backings.push(second);
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("empty site_key"), "{err}");

    // Of several such ports, the first in the backings' order is named.
    let backing = |(port, site_key): (&str, &str)| SiteBacking {
        port: port.to_string(),
        site_key: site_key.to_string(),
        ..Default::default()
    };
    bad.site_backings = ["d", "b", "e", "a", "c"]
        .into_iter()
        .flat_map(|port| [(port, ""), (port, "pin_1")])
        .map(backing)
        .collect();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        err.to_string().contains("site_backings for port \"d\""),
        "{err}"
    );

    // 18. Non-empty flattened_subcells is rejected (must be merged before validation).
    let mut bad = valid.clone();
    bad.flattened_subcells
        .push(physical_interface_rust_proto::ledare::FlattenedSubcell {
            instance: "sub".to_string(),
            subcell_name: "sub".to_string(),
            ..Default::default()
        });
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("flattened_subcells"), "{err}");

    // 19. ForwardedCopy with valid exact nonrectangular L-shaped region passes;
    // mismatched bounds or non-canonical region fails.
    let l_fwd_region =
        Region::from_rects([Rect::new(1000, 0, 1080, 200), Rect::new(1080, 0, 1200, 80)]).unwrap();
    let mut with_l = valid.clone();
    with_l.forwarded_copies[0].region = MessageField::some(l_fwd_region.to_proto());
    validate_drawing_bindings(&with_l, &tree)
        .expect("exact L-shaped ForwardedCopy.region within pin rect must pass");

    let mut bad_bounds = with_l.clone();
    bad_bounds.forwarded_copies[0].rect =
        MessageField::some(proto_rect(Rect::new(1000, 0, 1190, 200)));
    let err = validate_drawing_bindings(&bad_bounds, &tree).unwrap_err();
    assert!(err.to_string().contains("region bounds"), "{err}");

    let mut bad_noncanon = with_l.clone();
    bad_noncanon.forwarded_copies[0].region = MessageField::some(CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 1000,
                x1: 1100,
                y_intervals: vec![YIntervalPb {
                    y0: 0,
                    y1: 200,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 1100,
                x1: 1200,
                y_intervals: vec![YIntervalPb {
                    y0: 0,
                    y1: 200,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    let err = validate_drawing_bindings(&bad_noncanon, &tree).unwrap_err();
    assert!(err.to_string().contains("invalid region"), "{err}");

    // 20. SiteBacking.region rejects representative points in an empty notch
    // outside the exact region even when inside the bounding box.
    let l_backing_region =
        Region::from_rects([Rect::new(0, 0, 100, 200), Rect::new(100, 0, 400, 60)]).unwrap();
    let mut with_backing_l = valid.clone();
    with_backing_l.site_backings[0].layer = "m1".to_string();
    with_backing_l.site_backings[0].region = MessageField::some(l_backing_region.to_proto());
    with_backing_l.site_backings[0].representative_points = vec![SitePoint {
        layer: "m1".to_string(),
        x_nm: 50,
        y_nm: 100,
        ..Default::default()
    }];
    validate_drawing_bindings(&with_backing_l, &tree)
        .expect("interior point inside L-shaped SiteBacking.region must pass");

    // Point (250, 150) lies inside bounding box (0,0)-(400,200) but in the empty notch.
    let mut bad_notch_pt = with_backing_l.clone();
    bad_notch_pt.site_backings[0].representative_points[0].x_nm = 250;
    bad_notch_pt.site_backings[0].representative_points[0].y_nm = 150;
    let err = validate_drawing_bindings(&bad_notch_pt, &tree).unwrap_err();
    assert!(
        err.to_string().contains("outside site backing region"),
        "{err}"
    );

    // Layer mismatch between representative point and SiteBacking.layer is rejected.
    let mut bad_pt_layer = with_backing_l.clone();
    bad_pt_layer.site_backings[0].representative_points[0].layer = "m2".to_string();
    let err = validate_drawing_bindings(&bad_pt_layer, &tree).unwrap_err();
    assert!(err.to_string().contains("site backing layer"), "{err}");

    // Mismatched pin_shape_ordinals (length or per-port ordinal) is rejected.
    let mut bad_ord_len = valid.clone();
    bad_ord_len.site_backings[0].pin_shape_ordinals = vec![0];
    let err = validate_drawing_bindings(&bad_ord_len, &tree).unwrap_err();
    assert!(err.to_string().contains("pin_shape_ordinals"), "{err}");

    let mut bad_ord_val = valid.clone();
    bad_ord_val.site_backings[0].pin_shape_ordinals = vec![1, 0];
    let err = validate_drawing_bindings(&bad_ord_val, &tree).unwrap_err();
    assert!(
        err.to_string().contains("expected per-port ordinal"),
        "{err}"
    );

    // 21. Unresolved subcell child_pin_index on a ForwardedCopy is rejected.
    let mut bad_child_pin = valid.clone();
    bad_child_pin.forwarded_copies[0].child_pin_index = Some(0);
    let err = validate_drawing_bindings(&bad_child_pin, &tree).unwrap_err();
    assert!(err.to_string().contains("child_pin_index"), "{err}");

    // 22. FinishingProvenance origin_shape_index and origin_contribution_id
    // validation: self-reference, out-of-bounds, unknown contribution, and
    // shape mismatch are all rejected.
    let mut bad_self_orig = valid.clone();
    bad_self_orig.finishing_provenance[0].origin_shape_index = Some(4);
    let err = validate_drawing_bindings(&bad_self_orig, &tree).unwrap_err();
    assert!(
        err.to_string().contains("cannot equal shape_index"),
        "{err}"
    );

    let mut bad_oob_orig = valid.clone();
    bad_oob_orig.finishing_provenance[0].origin_shape_index = Some(99);
    let err = validate_drawing_bindings(&bad_oob_orig, &tree).unwrap_err();
    assert!(err.to_string().contains("out of bounds"), "{err}");

    let mut bad_orig_cid = valid.clone();
    bad_orig_cid.finishing_provenance[0].origin_contribution_id = "missing_cid".to_string();
    let err = validate_drawing_bindings(&bad_orig_cid, &tree).unwrap_err();
    assert!(
        err.to_string().contains("unknown origin_contribution_id"),
        "{err}"
    );

    let mut bad_orig_mismatch = valid.clone();
    bad_orig_mismatch.finishing_provenance[0].origin_contribution_id = "c1".to_string();
    let err = validate_drawing_bindings(&bad_orig_mismatch, &tree).unwrap_err();
    assert!(err.to_string().contains("targets shape_index"), "{err}");
}
