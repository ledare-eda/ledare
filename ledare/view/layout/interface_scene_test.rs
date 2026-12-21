// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit and pipeline tests for the Physical Interface layout viewer backend:
//! standalone `InterfaceScene` assembly, exact canonical-slab outlines &
//! cavity-excluding hit testing, `DrawingBindings`-only shared-source links,
//! derived side coverage, feed policy rows & stable selection identities,
//! private subcell cuts, failed-drawing declaration-only fallback, Logical &
//! Proportional child boundary placement (off-centre, reflected bank,
//! opposite-end through-run, two aliases on a single wire, promised axis
//! coincidence vs separable incidental equality), and full JSON round-trips.

use std::collections::BTreeMap;
use std::path::Path;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Cell, Geometry, Library, Placement, Rect, Shape, cell};
use circuit_rust_proto::ledare::{
    Connection, Instance, Module, Netlist, Package, Port, module, port,
};
use expansion_rust_proto::ledare::stick::{
    AuthoredChildLandmark, AuthoredInterface, AuthoredLandmark, AuthoredLine, AuthoredLineAt,
    AuthoredLineSource, AuthoredSegments, Expanded, FrameIndex, TrackIndex, WireIndex,
    authored_line, authored_line_source,
};
use graph_rust_proto::ledare::routing::{
    Boundary, Correspondence, Graph, Node, Pair, Pin, Segment, Via, boundary, correspondence, node,
    segment,
};
use layout_view::scene::{
    ChildBoundaryScene, Inputs, InterfaceBuildOptions, InterfaceScene, SelectionIdentity,
    build as build_scene, build_interface_scene, hit_test_loops, hit_test_site,
};
use lowering_rust_proto::ledare::lowering::{Drawn, DrawnPoint, Owned};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, AttachmentEvent, Axis, CanonicalRegion, ChildRequirementOrigin,
    ComponentPath, ConnectForm, ConnectRequirement, ContributionKind, Counterexample,
    DesignatedConductor, DrawingBindings, ForwardedCopy, Guarantee, InterfaceCheckEntry,
    InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic, InterfaceIdentity,
    InterfacePort, InterfaceReport, Landmark, LayerOwnership, MatingEnd, MeasuredWitness,
    PhysicalInterface, PlacedInstanceBinding, PortGroup, PublishedPositionGuarantee, RegionSlab,
    Requirement, RequirementOrigin, RunContribution, Site, SiteBacking, SiteOrigin, SourceHandle,
    SourceLocation, WholeForwardRequirement, YInterval, guarantee, requirement, requirement_origin,
};
use placed_rust_proto::ledare::rows::{Contact, Row, Rows, contact};
use placement_rust_proto::ledare::rows::{
    AlignAnchor, AlignLink, Declarations, DeclaredFrame, DeclaredRow, Instances, Value,
    align_anchor, declared_row, value,
};

const SQUARE_GDS: &[u8] = include_bytes!("gds/testdata/square.gds");

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn rect_region(x0: i64, y0: i64, x1: i64, y1: i64) -> CanonicalRegion {
    CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Builds an inverted-U canonical region (left arm, top crossbar, right arm)
/// with an open bottom-centre cavity:
/// - Left arm: `[0, 0, 200, 1000]`
/// - Crossbar: `[200, 800, 800, 1000]`
/// - Right arm: `[800, 0, 1000, 1000]`
fn inverted_u_region() -> CanonicalRegion {
    CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 0,
                x1: 200,
                y_intervals: vec![YInterval {
                    y0: 0,
                    y1: 1000,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 200,
                x1: 800,
                y_intervals: vec![YInterval {
                    y0: 800,
                    y1: 1000,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 800,
                x1: 1000,
                y_intervals: vec![YInterval {
                    y0: 0,
                    y1: 1000,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Builds a hollow square frame `[0..1000] x [0..1000]` with hole `[200..800] x [200..800]`.
fn hollow_frame_region() -> CanonicalRegion {
    CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 0,
                x1: 200,
                y_intervals: vec![YInterval {
                    y0: 0,
                    y1: 1000,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 200,
                x1: 800,
                y_intervals: vec![
                    YInterval {
                        y0: 0,
                        y1: 200,
                        ..Default::default()
                    },
                    YInterval {
                        y0: 800,
                        y1: 1000,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            RegionSlab {
                x0: 800,
                x1: 1000,
                y_intervals: vec![YInterval {
                    y0: 0,
                    y1: 1000,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn identity(label: &str, top_cell: &str, unchecked: bool) -> InterfaceIdentity {
    InterfaceIdentity {
        target_label: label.to_owned(),
        pdk: "demo".to_owned(),
        top_cell: top_cell.to_owned(),
        unchecked,
        ..Default::default()
    }
}

fn pin_contact(
    name: &str,
    device: &str,
    terminal: &str,
    site_key: &str,
    net: &str,
    layer: &str,
    r: [i64; 4],
) -> Contact {
    Contact {
        name: name.to_owned(),
        kind: EnumValue::from(contact::Kind::TERMINAL),
        device: device.to_owned(),
        terminal: terminal.to_owned(),
        site_key: site_key.to_owned(),
        shape: MessageField::some(Shape {
            layer: layer.to_owned(),
            net: net.to_owned(),
            rect: MessageField::some(rect(r[0], r[1], r[2], r[3])),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn pin_node(name: &str, source: &str) -> Node {
    Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: name.to_owned(),
            source: source.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A pin that asks for a continuation of its terminal's strip (`Pin.continues`).
fn continuing_pin_node(name: &str, source: &str) -> Node {
    Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: name.to_owned(),
            source: source.to_owned(),
            continues: true,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn boundary_node(name: &str, layer: &str, side: boundary::Side) -> Node {
    Node {
        kind: Some(node::Kind::Boundary(Box::new(Boundary {
            name: name.to_owned(),
            layer: layer.to_owned(),
            side: EnumValue::from(side),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn via_node(name: &str, bottom: &str, top: &str) -> Node {
    Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: name.to_owned(),
            bottom: bottom.to_owned(),
            top: top.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn seg(name: &str, start: &str, end: &str, layer: &str, dir: segment::Direction) -> Segment {
    Segment {
        name: name.to_owned(),
        start: start.to_owned(),
        end: end.to_owned(),
        layer: layer.to_owned(),
        direction: EnumValue::from(dir),
        ..Default::default()
    }
}

/// A segment that continues a rail from its start (`Segment.continues`).
fn continuing_seg(
    name: &str,
    start: &str,
    end: &str,
    layer: &str,
    dir: segment::Direction,
) -> Segment {
    Segment {
        continues: true,
        ..seg(name, start, end, layer, dir)
    }
}

// =============================================================================
// 1. Standalone Interface Scene, Landmarks, Abutment, and line_at Ticks
// =============================================================================

#[test]
fn standalone_interface_outline_abutment_landmarks_and_line_at() {
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/ota:ota", "ota", false)),
        outline: MessageField::some(rect(-1000, 0, 1000, 2000)),
        landmarks: vec![
            Landmark {
                name: "sym".to_owned(),
                axis: EnumValue::from(Axis::AXIS_VERTICAL),
                coordinate_quarter_nm: 0,
                ..Default::default()
            },
            Landmark {
                name: "mid_rail".to_owned(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: 4002, // 1000.5 nm exact quarter-nm
                ..Default::default()
            },
        ],
        guarantees: vec![
            Guarantee {
                kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                    edges: vec![
                        EnumValue::from(port::Edge::LEFT),
                        EnumValue::from(port::Edge::RIGHT),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Guarantee {
                kind: Some(guarantee::Kind::PublishedPosition(Box::new(
                    PublishedPositionGuarantee {
                        landmark: "sym".to_owned(),
                        axis: EnumValue::from(Axis::AXIS_VERTICAL),
                        coordinate_nm: 0,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Guarantee {
                kind: Some(guarantee::Kind::PublishedPosition(Box::new(
                    PublishedPositionGuarantee {
                        landmark: "mid_rail".to_owned(),
                        axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        coordinate_nm: 1000,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Standalone without report or bindings: guarantees lack evidence ("unchecked").
    let unchecked_scene = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: None,
        report: None,
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "ota",
        pdk_fallback: "demo",
    });
    assert!(unchecked_scene.has_geometry);
    assert!(!unchecked_scene.declaration_only);
    assert_eq!(
        unchecked_scene.outline,
        Some([-1000.0, 0.0, 1000.0, 2000.0])
    );
    assert_eq!(unchecked_scene.abutting_edges.len(), 2);
    assert_eq!(unchecked_scene.abutting_edges[0].edge, "left");
    assert_eq!(
        unchecked_scene.abutting_edges[0].line,
        Some([-1000.0, 0.0, -1000.0, 2000.0])
    );
    assert_eq!(unchecked_scene.abutting_edges[1].edge, "right");
    assert_eq!(unchecked_scene.landmarks.len(), 2);
    assert_eq!(unchecked_scene.landmarks[0].name, "sym");
    assert_eq!(unchecked_scene.landmarks[0].axis, "vertical");
    assert_eq!(
        unchecked_scene.landmarks[0].line,
        Some([0.0, 0.0, 0.0, 2000.0])
    );
    let sym_tick = unchecked_scene.landmarks[0]
        .published_position
        .as_ref()
        .expect("sym line_at tick");
    assert_eq!(sym_tick.requested_nm, 0);
    assert_eq!(sym_tick.actual_quarter_nm, 0);
    assert_eq!(sym_tick.local_origin_nm, [0.0, 0.0]);
    assert_eq!(sym_tick.status, "unchecked");
    assert_eq!(sym_tick.inspector.rule, "line_at");
    assert_eq!(sym_tick.inspector.units, "nm");

    assert_eq!(unchecked_scene.landmarks[1].coordinate_quarter_nm, 4002);
    assert!((unchecked_scene.landmarks[1].coordinate_nm - 1000.5).abs() < 1e-9);

    // With a report marking `mid_rail` violated (actual 4002 qnm vs requested 4000 qnm).
    let report = InterfaceReport {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/ota:ota", "ota", false)),
        checked: true,
        passed: false,
        entries: vec![
            InterfaceCheckEntry {
                key: "guarantee:abutment:0".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED),
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "guarantee:line_at:sym".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED),
                witnesses: vec![MeasuredWitness {
                    label: "line_at".to_owned(),
                    unit: "quarter_nm".to_owned(),
                    actual: 0,
                    requested: 0,
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "guarantee:line_at:mid_rail".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                witnesses: vec![MeasuredWitness {
                    label: "line_at".to_owned(),
                    unit: "quarter_nm".to_owned(),
                    actual: 4002,
                    requested: 4000,
                    detail: "off by 0.5 nm".to_owned(),
                    ..Default::default()
                }],
                diagnostics: vec![InterfaceDiagnostic {
                    rule: "line_at".to_owned(),
                    message: "mid_rail at 1000.5 nm != requested 1000 nm".to_owned(),
                    declaring_location: MessageField::some(SourceLocation {
                        file: "ota.stk".to_owned(),
                        line: 42,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let checked_scene = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: None,
        report: Some(&report),
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "ota",
        pdk_fallback: "demo",
    });
    assert!(checked_scene.checked);
    assert_eq!(checked_scene.passed, Some(false));
    assert_eq!(checked_scene.abutting_edges[0].status, "passed");
    assert_eq!(
        checked_scene.landmarks[0]
            .published_position
            .as_ref()
            .unwrap()
            .status,
        "passed"
    );
    let mid_tick = checked_scene.landmarks[1]
        .published_position
        .as_ref()
        .expect("mid_rail tick");
    assert_eq!(mid_tick.status, "violated");
    assert_eq!(mid_tick.requested_nm, 1000);
    assert_eq!(mid_tick.actual_quarter_nm, 4002);
    assert!((mid_tick.actual_nm - 1000.5).abs() < 1e-9);
    assert_eq!(mid_tick.inspector.source, "ota.stk:42");
    assert!(mid_tick.inspector.detail.contains("1000.5"));
    assert!(mid_tick.inspector.detail.contains("1000"));
}

// =============================================================================
// 2. Shared-Source Highlighting Strictly from DrawingBindings (Never by Name)
// =============================================================================

#[test]
fn shared_source_highlighting_strictly_from_drawing_bindings() {
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/demo:demo", "demo", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        landmarks: vec![
            // Same name as port `vdd`, intentionally NOT bound to `vdd`!
            Landmark {
                name: "vdd".to_owned(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: 3600,
                ..Default::default()
            },
            // Different name from port `out`, explicitly bound via DrawingBindings!
            Landmark {
                name: "bus_axis".to_owned(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: 2000,
                ..Default::default()
            },
        ],
        ports: vec![
            InterfacePort {
                name: "vdd".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(0, 800, 1000, 1000)),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "out".to_owned(),
                single_unnamed_site: false,
                sites: vec![Site {
                    key: "bar".to_owned(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(0, 400, 1000, 600)),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Without DrawingBindings: ZERO shared_sources (never inferred from matching name "vdd").
    let without_bindings = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: None,
        report: None,
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "demo",
        pdk_fallback: "demo",
    });
    assert!(without_bindings.landmarks[0].shared_sources.is_empty());
    assert!(without_bindings.landmarks[1].shared_sources.is_empty());

    // Landmark selection key is strictly separate from port/site selection key of the same name.
    assert_ne!(
        without_bindings.landmarks[0].selection_key,
        without_bindings.ports[0].selection_key
    );
    assert_ne!(
        without_bindings.landmarks[0].selection_key,
        without_bindings.ports[0].sites[0].selection_key
    );
    assert_eq!(
        without_bindings.landmarks[0].selection_key.resource_kind,
        "landmark"
    );
    assert_eq!(
        without_bindings.ports[0].selection_key.resource_kind,
        "port"
    );
    assert_eq!(
        without_bindings.ports[0].sites[0]
            .selection_key
            .resource_kind,
        "site"
    );

    // With DrawingBindings linking `bus_axis` -> `run_out` -> `out:bar` (and NOT `vdd`):
    let bindings = DrawingBindings {
        format_version: 1,
        source_handles: vec![SourceHandle {
            handle: "bus_axis".to_owned(),
            kind: "landmark".to_owned(),
            along_handle: "run_out".to_owned(),
            location: MessageField::some(SourceLocation {
                file: "demo.stk".to_owned(),
                line: 18,
                ..Default::default()
            }),
            ..Default::default()
        }],
        run_contributions: vec![RunContribution {
            contribution_id: "c_out_0".to_owned(),
            run_id: "run_out".to_owned(),
            layer: "m2".to_owned(),
            net: "out".to_owned(),
            rect: MessageField::some(rect(0, 400, 1000, 600)),
            shape_index: 7,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        }],
        site_backings: vec![SiteBacking {
            port: "out".to_owned(),
            site_key: "bar".to_owned(),
            contribution_ids: vec!["c_out_0".to_owned()],
            shape_indices: vec![7],
            ..Default::default()
        }],
        ..Default::default()
    };

    let with_bindings = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: Some(&bindings),
        authored_interface: None,
        report: None,
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "demo",
        pdk_fallback: "demo",
    });
    // Name-matching landmark `vdd` STILL has no shared source!
    assert!(with_bindings.landmarks[0].shared_sources.is_empty());
    // Bound landmark `bus_axis` highlights `out:bar` with its source location!
    assert_eq!(with_bindings.landmarks[1].shared_sources.len(), 1);
    assert_eq!(with_bindings.landmarks[1].shared_sources[0].port, "out");
    assert_eq!(with_bindings.landmarks[1].shared_sources[0].site_key, "bar");
    assert_eq!(
        with_bindings.landmarks[1].shared_sources[0].selection_key,
        SelectionIdentity::site("", "out", "bar")
    );
    assert_eq!(with_bindings.landmarks[1].inspector.source, "demo.stk:18");
}

// =============================================================================
// 3. Exact Nonrectangular Outlines (Inverted-U & Hollow Frame) + Cavity Hit-Test
// =============================================================================

#[test]
fn inverted_u_exact_outline_suppresses_seams_and_excludes_cavity_hit() {
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/ota:ota", "ota", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        ports: vec![
            InterfacePort {
                name: "tail".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(inverted_u_region()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "ring".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(hollow_frame_region()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let scene = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: None,
        report: None,
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "ota",
        pdk_fallback: "demo",
    });

    // OTA inverted-U: single seam-free 8-vertex orthogonal loop.
    let u_site = &scene.ports[0].sites[0];
    assert_eq!(
        u_site.loops.len(),
        1,
        "inverted-U must merge into one seam-free loop"
    );
    assert_eq!(
        u_site.loops[0].len(),
        8,
        "inverted-U orthogonal polygon has exactly 8 vertices (no internal seams)"
    );
    // Selecting either arm or the crossbar hits the unified U site; empty centre does NOT!
    assert!(hit_test_site(u_site, 100.0, 400.0), "left arm inside U");
    assert!(hit_test_site(u_site, 900.0, 400.0), "right arm inside U");
    assert!(hit_test_site(u_site, 500.0, 900.0), "crossbar inside U");
    assert!(
        !hit_test_site(u_site, 500.0, 400.0),
        "empty centre cavity of U must be OUTSIDE hit region"
    );
    // Exact loop hit-test agrees with slab hit-test.
    assert!(hit_test_loops(&u_site.loops, 100.0, 400.0));
    assert!(hit_test_loops(&u_site.loops, 900.0, 400.0));
    assert!(hit_test_loops(&u_site.loops, 500.0, 900.0));
    assert!(!hit_test_loops(&u_site.loops, 500.0, 400.0));

    // Hollow frame: 2 loops (outer CCW + inner CW hole), centre hole outside hit region.
    let frame_site = &scene.ports[1].sites[0];
    assert_eq!(frame_site.loops.len(), 2, "hollow frame has outer + hole");
    assert!(hit_test_site(frame_site, 100.0, 500.0), "metal left bar");
    assert!(hit_test_site(frame_site, 500.0, 900.0), "metal top bar");
    assert!(
        !hit_test_site(frame_site, 500.0, 500.0),
        "central hole must be OUTSIDE hit region"
    );
}

// =============================================================================
// 4. Mating Offers, Continuable Marks, Incidental Edge Metal & Derived Coverage
// =============================================================================

#[test]
fn mating_continuable_incidental_and_derived_side_coverage() {
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/mux:mux", "mux", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        ports: vec![
            // `any_of(left, right)` offered on opposite sides + optional extra site on top.
            InterfacePort {
                name: "p_any".to_owned(),
                sites: vec![
                    Site {
                        key: "left".to_owned(),
                        layer: "m2".to_owned(),
                        region: MessageField::some(rect_region(0, 400, 300, 600)),
                        designated: MessageField::some(DesignatedConductor {
                            orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            x0: 0,
                            y0: 400,
                            x1: 300,
                            y1: 600,
                            mating_ends: vec![MatingEnd {
                                side: EnumValue::from(port::Edge::LEFT),
                                continuable: true,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    Site {
                        key: "right".to_owned(),
                        layer: "m2".to_owned(),
                        region: MessageField::some(rect_region(700, 400, 1000, 600)),
                        designated: MessageField::some(DesignatedConductor {
                            orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            x0: 700,
                            y0: 400,
                            x1: 1000,
                            y1: 600,
                            mating_ends: vec![MatingEnd {
                                side: EnumValue::from(port::Edge::RIGHT),
                                continuable: false,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    Site {
                        key: "extra".to_owned(),
                        layer: "m3".to_owned(),
                        optional_site: true,
                        region: MessageField::some(rect_region(400, 700, 600, 1000)),
                        designated: MessageField::some(DesignatedConductor {
                            orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                            x0: 400,
                            y0: 700,
                            x1: 600,
                            y1: 1000,
                            mating_ends: vec![MatingEnd {
                                side: EnumValue::from(port::Edge::TOP),
                                continuable: false,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            // `all_of(left, right)` on opposite sides, plus incidental bottom touch.
            InterfacePort {
                name: "p_all".to_owned(),
                sites: vec![
                    Site {
                        key: "left".to_owned(),
                        layer: "m2".to_owned(),
                        // Touches bottom y=0 incidentally without offering BOTTOM.
                        region: MessageField::some(rect_region(0, 0, 200, 300)),
                        designated: MessageField::some(DesignatedConductor {
                            orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            x0: 0,
                            y0: 100,
                            x1: 200,
                            y1: 300,
                            mating_ends: vec![MatingEnd {
                                side: EnumValue::from(port::Edge::LEFT),
                                continuable: false,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    Site {
                        key: "right".to_owned(),
                        layer: "m2".to_owned(),
                        region: MessageField::some(rect_region(800, 100, 1000, 300)),
                        designated: MessageField::some(DesignatedConductor {
                            orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            x0: 800,
                            y0: 100,
                            x1: 1000,
                            y1: 300,
                            mating_ends: vec![MatingEnd {
                                side: EnumValue::from(port::Edge::RIGHT),
                                continuable: false,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            // Implicit sole site offered on BOTTOM.
            InterfacePort {
                name: "p_sole".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m1".to_owned(),
                    region: MessageField::some(rect_region(400, 0, 600, 200)),
                    designated: MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        x0: 400,
                        y0: 0,
                        x1: 600,
                        y1: 200,
                        mating_ends: vec![MatingEnd {
                            side: EnumValue::from(port::Edge::BOTTOM),
                            continuable: true,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        requirements: vec![
            Requirement {
                port: "p_any".to_owned(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Own(Box::default())),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    site_keys: vec!["left".to_owned(), "right".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Requirement {
                port: "p_all".to_owned(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Own(Box::default())),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                    site_keys: vec!["left".to_owned(), "right".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let scene = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: None,
        report: None,
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "mux",
        pdk_fallback: "demo",
    });

    // Check continuable vs reaches marks & optional site labeling.
    let p_any = &scene.ports[0];
    let left_strip = p_any.sites[0]
        .designated
        .as_ref()
        .expect("left designated strip");
    assert_eq!(left_strip.width_nm, 200);
    assert_eq!(left_strip.layer, "m2");
    assert_eq!(left_strip.mating_ends.len(), 1);
    assert!(left_strip.mating_ends[0].continuable);
    assert_eq!(left_strip.mating_ends[0].outward_direction, [-1, 0]);
    assert_eq!(left_strip.mating_ends[0].side, "left");

    let right_strip = p_any.sites[1]
        .designated
        .as_ref()
        .expect("right designated strip");
    assert!(!right_strip.mating_ends[0].continuable);
    assert_eq!(right_strip.mating_ends[0].outward_direction, [1, 0]);

    assert!(p_any.sites[2].optional_site);
    assert_eq!(p_any.sites[2].access_role, "extra_access");

    // Derived side coverage for `p_any`: LEFT and RIGHT cover all; TOP does NOT (optional excluded).
    fn cov<'a>(
        port: &'a layout_view::scene::InterfacePortItem,
        side: &str,
    ) -> &'a layout_view::scene::SideCoverageItem {
        port.side_coverage
            .iter()
            .find(|c| c.side == side)
            .expect("side coverage entry")
    }
    assert!(cov(p_any, "left").covers_all);
    assert!(cov(p_any, "right").covers_all);
    assert!(!cov(p_any, "top").covers_all);
    assert!(cov(p_any, "top").offered_sites.is_empty());
    assert!(!cov(p_any, "top").missing_choices.is_empty());
    assert!(!cov(p_any, "bottom").covers_all);

    // Derived side coverage for `p_all` (`all_of` on opposite sides): NEITHER covers all!
    let p_all = &scene.ports[1];
    assert!(!cov(p_all, "left").covers_all);
    assert_eq!(cov(p_all, "left").missing_choices, vec!["p_all.right"]);
    assert!(!cov(p_all, "right").covers_all);
    assert_eq!(cov(p_all, "right").missing_choices, vec!["p_all.left"]);
    // Incidental edge metal on bottom is distinguished from offered mating ends.
    assert_eq!(p_all.sites[0].incidental_edge_sides, vec!["bottom"]);
    assert_eq!(p_all.policy_rows[0].form, "all_sites");

    // Implicit sole site offered on BOTTOM.
    let p_sole = &scene.ports[2];
    assert!(cov(p_sole, "bottom").covers_all);
    assert!(!cov(p_sole, "top").covers_all);
    assert_eq!(p_sole.policy_rows[0].form, "implicit_sole");
}

// =============================================================================
// 5. Port Groups, Repeated `connect` Rows, Stable Selection Keys, Statuses &
//    Counterexamples, `can_leave_open`, `whole_forward` + Origins
// =============================================================================

#[test]
fn port_groups_repeated_connect_rows_statuses_counterexample_and_whole_forward() {
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/amp:amp", "amp", false)),
        outline: MessageField::some(rect(0, 0, 2000, 1000)),
        port_groups: vec![
            PortGroup {
                name: "inputs".to_owned(),
                ports: vec!["in_p".to_owned(), "in_n".to_owned()],
                ..Default::default()
            },
            PortGroup {
                name: "bias".to_owned(),
                ports: vec!["vbias".to_owned(), "aux".to_owned()],
                ..Default::default()
            },
        ],
        ports: vec![
            InterfacePort {
                name: "in_p".to_owned(),
                group: "inputs".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(0, 100, 200, 300)),
                    origins: vec![SiteOrigin {
                        instance: "X_in".to_owned(),
                        port: "p".to_owned(),
                        site_key: "gate".to_owned(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "in_n".to_owned(),
                group: "inputs".to_owned(),
                single_unnamed_site: true,
                can_leave_open: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(1800, 100, 2000, 300)),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "vbias".to_owned(),
                group: "bias".to_owned(),
                sites: vec![
                    Site {
                        key: "b".to_owned(),
                        layer: "m2".to_owned(),
                        region: MessageField::some(rect_region(100, 700, 300, 900)),
                        ..Default::default()
                    },
                    Site {
                        key: "a".to_owned(),
                        layer: "m2".to_owned(),
                        region: MessageField::some(rect_region(400, 700, 600, 900)),
                        ..Default::default()
                    },
                    Site {
                        key: "c".to_owned(),
                        layer: "m2".to_owned(),
                        region: MessageField::some(rect_region(800, 700, 1000, 900)),
                        ..Default::default()
                    },
                    Site {
                        key: "d".to_owned(),
                        layer: "m2".to_owned(),
                        region: MessageField::some(rect_region(1100, 700, 1300, 900)),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "aux".to_owned(),
                group: "bias".to_owned(),
                single_unnamed_site: true,
                can_leave_open: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(1500, 700, 1700, 900)),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        requirements: vec![
            Requirement {
                port: "in_p".to_owned(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Child(Box::new(
                        ChildRequirementOrigin {
                            instance: "X_in".to_owned(),
                            child_port: "p".to_owned(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: "X_in".to_owned(),
                        child_port: "p".to_owned(),
                        site_keys: vec![String::new()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            // Repeated `connect` row 1: authored order ["b", "a"] -> canonical key sorted "a,b"!
            Requirement {
                port: "vbias".to_owned(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Own(Box::default())),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    site_keys: vec!["b".to_owned(), "a".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            // Repeated `connect` row 2: independent status & counterexample!
            Requirement {
                port: "vbias".to_owned(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Own(Box::default())),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    site_keys: vec!["c".to_owned(), "d".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let report = InterfaceReport {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/amp:amp", "amp", false)),
        checked: true,
        passed: false,
        entries: vec![
            InterfaceCheckEntry {
                key: "external_wiring:can_leave_open:in_n".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED,
                ),
                port: "in_n".to_owned(),
                witnesses: vec![MeasuredWitness {
                    label: "can_leave_open".to_owned(),
                    detail: "No internal required branch on in_n".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "vbias:any_of:a,b".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                ),
                port: "vbias".to_owned(),
                covering_requirements: vec!["connect(vbias, any_of([b, a]))".to_owned()],
                component_paths: vec![ComponentPath {
                    nodes: vec!["vbias:a".to_owned(), "M1.g".to_owned()],
                    ..Default::default()
                }],
                attachment_events: vec![AttachmentEvent {
                    instance: "M1".to_owned(),
                    port: "g".to_owned(),
                    site_key: "a".to_owned(),
                    layer: "m2".to_owned(),
                    rect: MessageField::some(rect(420, 720, 580, 880)),
                    cut_count: 2,
                    parent_net: "vbias".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:coverage:vbias:1".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                port: "vbias".to_owned(),
                site_key: "c".to_owned(),
                counterexample: MessageField::some(Counterexample {
                    description: "Connecting only d leaves branch X_bias.c unfed".to_owned(),
                    connected_sites: vec!["vbias:d".to_owned()],
                    unfed_branches: vec!["X_bias.c".to_owned()],
                    ..Default::default()
                }),
                diagnostics: vec![InterfaceDiagnostic {
                    rule: "connect_coverage".to_owned(),
                    message: "Connecting only d leaves branch X_bias.c unfed".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:internal:mid_net".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
                ),
                port: "mid_net".to_owned(),
                component_paths: vec![ComponentPath {
                    nodes: vec!["M1.d".to_owned(), "M2.s".to_owned()],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let scene = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: None,
        report: Some(&report),
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "amp",
        pdk_fallback: "demo",
    });

    // Port groups preserve exact schematic order and report missing feeds when collapsed.
    assert_eq!(scene.port_groups.len(), 2);
    assert_eq!(scene.port_groups[0].name, "inputs");
    assert_eq!(scene.port_groups[0].port_names, vec!["in_p", "in_n"]);
    assert!(!scene.port_groups[0].has_warning);
    assert_eq!(scene.port_groups[1].name, "bias");
    assert_eq!(scene.port_groups[1].port_names, vec!["vbias", "aux"]);
    assert!(scene.port_groups[1].has_warning);
    assert_eq!(scene.port_groups[1].missing_feeds.len(), 1);
    assert_eq!(scene.port_groups[1].missing_feeds[0].port, "vbias");

    // `in_p` carries whole_forward row + site origin selection key.
    let in_p = &scene.ports[0];
    assert_eq!(in_p.policy_rows.len(), 1);
    assert_eq!(in_p.policy_rows[0].form, "whole_forward");
    assert_eq!(in_p.policy_rows[0].origin_instance, "X_in");
    assert_eq!(in_p.policy_rows[0].origin_port, "p");
    assert_eq!(in_p.policy_rows[0].status, "open_obligation");
    assert_eq!(in_p.sites[0].origins.len(), 1);
    assert_eq!(
        in_p.sites[0].origins[0].selection_key,
        SelectionIdentity::site("X_in", "p", "gate")
    );

    // `in_n` carries `can_leave_open` witness detail & deliberately_unused status.
    let in_n = &scene.ports[1];
    assert!(in_n.can_leave_open);
    assert_eq!(
        in_n.can_leave_open_detail,
        "No internal required branch on in_n"
    );
    assert_eq!(in_n.policy_rows[0].status, "deliberately_unused");

    // `vbias` has two repeated `connect` rows with independent statuses!
    let vbias = &scene.ports[2];
    assert_eq!(vbias.policy_rows.len(), 2);

    let row0 = &vbias.policy_rows[0];
    assert_eq!(row0.label, "one of b, a");
    assert_eq!(
        row0.site_keys,
        vec!["b", "a"],
        "display preserves authored order"
    );
    assert_eq!(
        row0.selection_key.public_key, "vbias:any_of:a,b",
        "selection identity uses sorted site keys"
    );
    assert_eq!(row0.status, "covered_by_public_requirement");
    assert_eq!(row0.attachments.len(), 1);
    assert_eq!(row0.attachments[0].cut_count, 2);
    assert_eq!(row0.component_paths.len(), 1);
    assert_eq!(row0.requirement_kind_note, "authored physical requirement");

    let row1 = &vbias.policy_rows[1];
    assert_eq!(row1.label, "one of c, d");
    assert_eq!(row1.selection_key.public_key, "vbias:any_of:c,d");
    assert_eq!(row1.status, "violated");
    let ce = row1
        .counterexample
        .as_ref()
        .expect("violated row carries counterexample");
    assert_eq!(ce.connected_sites, vec!["vbias:d"]);
    assert_eq!(ce.unfed_branches, vec!["X_bias.c"]);
    assert_eq!(row1.inspector.status, "violated");
    assert!(!row1.inspector.detail.is_empty());

    // Internal net check recorded with `satisfied_locally`.
    assert_eq!(scene.internal_checks.len(), 1);
    assert_eq!(scene.internal_checks[0].net, "mid_net");
    assert_eq!(scene.internal_checks[0].status, "satisfied_locally");
}

// =============================================================================
// 6. Private Subcell Cut & Failed-Drawing Declaration-Only Fallback
// =============================================================================

#[test]
fn private_subcell_cut_omits_obligations_and_links_enclosing_check() {
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/top:top", "sub_cut", false)),
        outline: MessageField::some(rect(0, 0, 600, 400)),
        landmarks: vec![Landmark {
            name: "mid".to_owned(),
            axis: EnumValue::from(Axis::AXIS_VERTICAL),
            coordinate_quarter_nm: 1200,
            ..Default::default()
        }],
        ports: vec![InterfacePort {
            name: "a".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m1".to_owned(),
                region: MessageField::some(rect_region(0, 100, 600, 300)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        requirements: vec![Requirement {
            port: "a".to_owned(),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                site_keys: vec![String::new()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let scene = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: None,
        report: None,
        occurrence_path: "sub_call_0",
        is_private_subcell: true,
        enclosing_wiring_check: Some("//blocks/top:top_wiring_check"),
        title_fallback: "sub_cut",
        pdk_fallback: "demo",
    });

    assert!(scene.is_private_subcell);
    assert_eq!(scene.occurrence_path, "sub_call_0");
    assert_eq!(
        scene.enclosing_wiring_check.as_deref(),
        Some("//blocks/top:top_wiring_check")
    );
    assert_eq!(scene.landmarks.len(), 1);
    assert_eq!(
        scene.landmarks[0].selection_key.occurrence_path,
        "sub_call_0"
    );
    assert_eq!(scene.ports.len(), 1);
    assert!(
        scene.ports[0].policy_rows.is_empty(),
        "private subcell cut must omit block obligations"
    );
}

#[test]
fn failed_drawing_declaration_only_fallback_invents_no_geometry() {
    // Case A: Report-only (drawing failed before any PhysicalInterface was emitted).
    let report = InterfaceReport {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/broken:broken", "broken", false)),
        checked: true,
        passed: false,
        entries: vec![InterfaceCheckEntry {
            key: "decl:port:out".to_owned(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            port: "out".to_owned(),
            diagnostics: vec![InterfaceDiagnostic {
                rule: "drawing_failed".to_owned(),
                message: "routing could not place net out".to_owned(),
                declaring_location: MessageField::some(SourceLocation {
                    file: "broken.stk".to_owned(),
                    line: 12,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let report_only = build_interface_scene(&InterfaceBuildOptions {
        interface: None,
        drawing_bindings: None,
        authored_interface: None,
        report: Some(&report),
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "broken",
        pdk_fallback: "demo",
    });
    assert!(report_only.declaration_only);
    assert!(!report_only.has_geometry);
    assert!(report_only.outline.is_none());
    assert!(report_only.landmarks.is_empty());
    assert!(
        report_only.ports.is_empty(),
        "report-only mode must not fabricate public ports without a PhysicalInterface"
    );
    assert_eq!(report_only.diagnostics.len(), 1);
    assert_eq!(
        report_only.diagnostics[0].declaring_location,
        "broken.stk:12"
    );

    // Case B: Failed candidate carrying declared names/landmarks without geometry.
    let no_geom_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/broken:broken", "broken", false)),
        landmarks: vec![Landmark {
            name: "axis".to_owned(),
            axis: EnumValue::from(Axis::AXIS_VERTICAL),
            coordinate_quarter_nm: 0,
            ..Default::default()
        }],
        ports: vec![InterfacePort {
            name: "out".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m2".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let decl_only = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&no_geom_iface),
        drawing_bindings: None,
        authored_interface: None,
        report: Some(&report),
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "broken",
        pdk_fallback: "demo",
    });
    assert!(decl_only.declaration_only);
    assert!(!decl_only.has_geometry);
    assert!(decl_only.outline.is_none());
    assert_eq!(decl_only.landmarks.len(), 1);
    assert!(
        decl_only.landmarks[0].line.is_none(),
        "no invented landmark line"
    );
    assert_eq!(decl_only.ports.len(), 1);
    assert!(
        decl_only.ports[0].sites[0].loops.is_empty(),
        "no invented loops"
    );
    assert!(
        decl_only.ports[0].sites[0].bounds.is_none(),
        "no invented bounds"
    );

    // End-to-end render via `layout_view::render_all` with ONLY the report proto!
    let report_bytes = report.encode_to_vec();
    let rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "broken",
            pdk_name: "demo",
            interface_report: Some(&report_bytes),
            ..Default::default()
        },
        Path::new("broken_report.binpb"),
        true,
        &layout_view::html::Options::default(),
    )
    .expect("declaration-only render succeeds");
    assert!(rendered.scene.has_interface);
    assert!(!rendered.scene.has_logical);
    assert!(!rendered.scene.has_finished_mask);
    let data_json = layout_view::json::json(&rendered.scene, None, None);
    let parsed: serde_json::Value = serde_json::from_str(&data_json).expect("valid JSON");
    assert_eq!(parsed["initialMode"], "interface");
    assert_eq!(parsed["hasInterface"], true);
    assert_eq!(parsed["interface"]["declarationOnly"], true);
    assert_eq!(parsed["interface"]["hasGeometry"], false);
}

// =============================================================================
// 7. Child Boundaries in Proportional & Logical Scenes
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn build_parent_with_children(
    child_interfaces: BTreeMap<String, PhysicalInterface>,
    placements: Vec<Placement>,
    rows_vec: Vec<Row>,
    graph: Graph,
    frames: Vec<FrameIndex>,
    drawn: Option<Drawn>,
    circuit_instances: Vec<Instance>,
    authored_interface: Option<AuthoredInterface>,
    parent_interface: Option<PhysicalInterface>,
    parent_report: Option<InterfaceReport>,
) -> layout_view::scene::Scene {
    let mut expanded = Expanded {
        graph: MessageField::some(graph),
        frames,
        ..Default::default()
    };
    if let Some(ai) = authored_interface {
        expanded.authored_interface = MessageField::some(ai);
    }
    let mut rows = Rows {
        rows: rows_vec,
        ..Default::default()
    };
    for r in &rows.rows {
        for c in &r.contacts {
            rows.pins.push(placed_rust_proto::ledare::rows::Pin {
                name: c.name.clone(),
                shape: c.shape.clone(),
                ..Default::default()
            });
        }
    }
    let cells = Library {
        top: "top".to_owned(),
        cells: vec![Cell {
            name: "top".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                placements,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_owned(),
        modules: vec![Module {
            name: "top".to_owned(),
            ports: vec![Port {
                name: "sig_in".to_owned(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: circuit_instances,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    build_scene(&Inputs {
        title: "parent_top",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: drawn.as_ref(),
        declarations: None,
        rows_statements: None,
        circuit: Some(&circuit),
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: parent_interface.as_ref(),
        drawing_bindings: None,
        interface_report: parent_report.as_ref(),
        child_interfaces: Some(&child_interfaces),
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("parent scene builds")
}

#[test]
fn child_boundary_proportional_and_logical_from_interface_alone() {
    // Child X1 has:
    // - U-shaped `in_p` site (left/right arms + crossbar) on m2, attached to parent net `sig_in`
    // - Continuable `out_p` site on RIGHT edge on m2, extended by parent segment to via `v_stop`
    // - Vertical landmark `mid` with `line_at` guarantee
    // - Abutting `left` edge
    let x1_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/leaf:leaf", "leaf", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        landmarks: vec![Landmark {
            name: "mid".to_owned(),
            axis: EnumValue::from(Axis::AXIS_VERTICAL),
            coordinate_quarter_nm: 2000, // x = 500 nm local
            ..Default::default()
        }],
        ports: vec![
            InterfacePort {
                name: "in_p".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(inverted_u_region()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "out_p".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(700, 400, 1000, 600)),
                    designated: MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        x0: 700,
                        y0: 400,
                        x1: 1000,
                        y1: 600,
                        mating_ends: vec![MatingEnd {
                            side: EnumValue::from(port::Edge::RIGHT),
                            continuable: true,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        guarantees: vec![
            Guarantee {
                kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                    edges: vec![EnumValue::from(port::Edge::LEFT)],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Guarantee {
                kind: Some(guarantee::Kind::PublishedPosition(Box::new(
                    PublishedPositionGuarantee {
                        landmark: "mid".to_owned(),
                        axis: EnumValue::from(Axis::AXIS_VERTICAL),
                        coordinate_nm: 500,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Place X1 at (1000, 0) in row `r0`, no rotation/mirror.
    let mut children = BTreeMap::new();
    children.insert("X1".to_owned(), x1_iface);

    let placements = vec![Placement {
        name: "X1".to_owned(),
        cell: "leaf".to_owned(),
        x: 1000,
        y: 0,
        rotation: 0,
        mirror: false,
        ..Default::default()
    }];

    let rows = vec![Row {
        name: "r0".to_owned(),
        envelope: MessageField::some(rect(1000, 0, 2000, 1000)),
        contacts: vec![
            pin_contact(
                "r0.X1.in_p",
                "X1",
                "in_p",
                "",
                "sig_in",
                "m2",
                [1020, 820, 1180, 980],
            ),
            pin_contact(
                "r0.X1.out_p",
                "X1",
                "out_p",
                "",
                "sig_out",
                "m2",
                [1700, 400, 2000, 600],
            ),
        ],
        ..Default::default()
    }];

    let graph = Graph {
        nodes: vec![
            pin_node("p_in", "r0.X1.in_p"),
            via_node("v_in", "m2", "m3"),
            continuing_pin_node("p_out", "r0.X1.out_p"),
            via_node("v_stop", "m2", "m3"),
        ],
        segments: vec![
            seg("s_in", "p_in", "v_in", "m3", segment::Direction::UP),
            seg("s_cont", "p_out", "v_stop", "m2", segment::Direction::RIGHT),
        ],
        ..Default::default()
    };
    let frames = vec![FrameIndex {
        label: "core".to_owned(),
        tracks: vec![TrackIndex {
            label: "t_in".to_owned(),
            wires: vec![WireIndex {
                name: "t_in.sig_in".to_owned(),
                net: "sig_in".to_owned(),
                layer: "m3".to_owned(),
                stops: vec!["v_in".to_owned()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }];

    // Drawn shapes:
    // - Via pad + 2 cuts on `in_p` left arm only (leaving right arm unoccupied!)
    // - Parent continuation wire extending RIGHT from `out_p` `[2000..2800] x [400..600]`
    let drawn = Drawn {
        points: vec![
            DrawnPoint {
                name: "p_out".to_owned(),
                x: 2000,
                y: 500,
                ..Default::default()
            },
            DrawnPoint {
                name: "v_stop".to_owned(),
                x: 2800,
                y: 500,
                ..Default::default()
            },
        ],
        shapes: vec![
            Owned {
                owner: "v_in@pad".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m2".to_owned(),
                    net: "sig_in".to_owned(),
                    rect: MessageField::some(rect(1040, 840, 1160, 960)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "v_in@cut0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "via2".to_owned(),
                    net: "sig_in".to_owned(),
                    rect: MessageField::some(rect(1050, 860, 1090, 900)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "v_in@cut1".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "via2".to_owned(),
                    net: "sig_in".to_owned(),
                    rect: MessageField::some(rect(1110, 860, 1150, 900)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "s_cont".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m2".to_owned(),
                    net: "sig_out".to_owned(),
                    rect: MessageField::some(rect(2000, 400, 2800, 600)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let circuit_instances = vec![Instance {
        name: "X1".to_owned(),
        module: "leaf".to_owned(),
        connections: vec![
            Connection {
                port: "in_p".to_owned(),
                net: "sig_in".to_owned(),
                ..Default::default()
            },
            Connection {
                port: "out_p".to_owned(),
                net: "sig_out".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }];

    // Built with child's `PhysicalInterface` alone (no child source/report/sign-off!).
    let scene = build_parent_with_children(
        children,
        placements,
        rows,
        graph,
        frames,
        Some(drawn),
        circuit_instances,
        None,
        None,
        None,
    );

    // 1. Opaque `cell` box replaced by transformed child site metal rects in `scene.morph_rects`.
    let cell_layer = scene.palette.by_name.get("cell").copied();
    let x1_dev = scene.devices.iter().position(|d| d.name == "X1");
    assert!(
        !scene
            .morph_rects
            .iter()
            .any(|r| Some(r.layer) == cell_layer && (x1_dev.is_none() || r.device == x1_dev)),
        "opaque cell box must be replaced when child PhysicalInterface is provided"
    );
    let m2_layer = scene.palette.by_name.get("m2").copied();
    assert!(
        scene
            .morph_rects
            .iter()
            .any(|r| Some(r.layer) == m2_layer && r.p[0] >= 1000.0 && r.p[2] <= 2000.0),
        "transformed child site metal rects emitted in scene.morph_rects"
    );

    // 2. Child boundary carries exact transformed outline, landmarks, abutting edges.
    assert_eq!(scene.child_boundaries.len(), 1);
    let cb = &scene.child_boundaries[0];
    assert_eq!(cb.instance, "X1");
    assert_eq!(cb.p_outline, [1000.0, 0.0, 2000.0, 1000.0]);
    assert_eq!(cb.abutting_edges.len(), 1);
    assert_eq!(cb.abutting_edges[0].edge, "left");
    assert_eq!(cb.landmarks.len(), 1);
    assert_eq!(cb.landmarks[0].name, "mid");
    assert!((cb.landmarks[0].coordinate_nm - 1500.0).abs() < 1e-6);
    assert!(cb.landmarks[0].published_position.is_some());

    // 3. Distinct child-local pin name vs parent net name, exact transformed U-polygon,
    //    actual attachment (1 pad + 2 cuts) separated from unoccupied site metal!
    let in_port = cb
        .ports
        .iter()
        .find(|p| p.child_port == "in_p")
        .expect("in_p port");
    assert_eq!(in_port.parent_net, "sig_in");
    let in_site = &in_port.sites[0];
    assert_eq!(in_site.label_text, "in_p (sig_in)");
    assert_eq!(in_site.p_loops.len(), 1);
    assert_eq!(in_site.p_loops[0].len(), 8);
    assert!(hit_test_loops(&in_site.p_loops, 1100.0, 400.0));
    assert!(!hit_test_loops(&in_site.p_loops, 1500.0, 400.0));
    assert_eq!(in_site.attachments.len(), 1);
    assert_eq!(in_site.attachments[0].kind, "via");
    assert_eq!(in_site.attachments[0].cut_count, 2);
    assert_eq!(in_site.attachments[0].pad_rects.len(), 1);
    assert_eq!(in_site.attachments[0].cut_rects.len(), 2);
    assert!(
        in_site.unoccupied_metal_present,
        "unoccupied metal remains distinct from actual attachment"
    );

    // 4. Shared attachment coordinate in Logical: parent via `v_in` and its
    //    vertical escape wire from `p_in` align directly inside `in_site.l_box`!
    let v_in_ent = scene
        .entities
        .iter()
        .position(|e| e.name == "v_in")
        .expect("v_in via entity");
    let v_in_glyph = scene
        .vias
        .iter()
        .find(|v| v.entity == v_in_ent)
        .expect("v_in via glyph");
    assert!(
        v_in_glyph.lx >= in_site.l_box[0] - 1e-6 && v_in_glyph.lx <= in_site.l_box[2] + 1e-6,
        "attached wire/via X {} must lie inside child site logical X [{}, {}]",
        v_in_glyph.lx,
        in_site.l_box[0],
        in_site.l_box[2]
    );
    let m3_layer = scene.palette.by_name.get("m3").copied();
    let wire_rect = scene
        .morph_rects
        .iter()
        .find(|r| {
            Some(r.layer) == m3_layer
                && ((r.l[0] + r.l[2]) * 0.5 - v_in_glyph.lx).abs() < 1e-6
                && (r.l[3] - r.l[1]) > 1.0
        })
        .expect("vertical m3 wire segment rect connected to v_in");
    let pin_end_ly =
        if (wire_rect.l[1] - v_in_glyph.ly).abs() < (wire_rect.l[3] - v_in_glyph.ly).abs() {
            wire_rect.l[3]
        } else {
            wire_rect.l[1]
        };
    assert!(
        pin_end_ly >= in_site.l_box[1] - 4.0 && pin_end_ly <= in_site.l_box[3] + 4.0,
        "vertical wire pin endpoint Y {pin_end_ly} (rect {:?}, via Y {}) must meet child site logical Y [{}, {}]",
        wire_rect.l,
        v_in_glyph.ly,
        in_site.l_box[1],
        in_site.l_box[3]
    );

    // 5. Continued route traced on `out_p` up to stopping terminal `v_stop` with width source!
    let out_port = cb
        .ports
        .iter()
        .find(|p| p.child_port == "out_p")
        .expect("out_p port");
    assert!(out_port.sites[0].designated.as_ref().unwrap().mating_ends[0].used_by_parent);
    assert_eq!(cb.continued_routes.len(), 1);
    let cont = &cb.continued_routes[0];
    assert_eq!(cont.child_port, "out_p");
    assert_eq!(cont.width_nm, 200);
    assert!(!cont.width_source.is_empty());
    assert_eq!(cont.stopping_terminal, "via `v_stop`");
    assert!(!cont.pieces.is_empty());

    // 6. Physical-scale detail indicator emitted for cavity geometry of inverted-U site.
    assert!(
        cb.detail_indicators
            .iter()
            .any(|d| d.kind == "cavity_geometry"),
        "cavity_geometry detail indicator must be emitted for inverted-U site"
    );
}

#[test]
fn off_centre_child_stays_off_centre_in_symmetric_parent() {
    let child_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/cell:cell", "cell", false)),
        outline: MessageField::some(rect(0, 0, 1000, 600)),
        landmarks: vec![Landmark {
            name: "local_axis".to_owned(),
            axis: EnumValue::from(Axis::AXIS_VERTICAL),
            coordinate_quarter_nm: 2000, // local x = 500
            ..Default::default()
        }],
        ports: vec![InterfacePort {
            name: "a".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m2".to_owned(),
                region: MessageField::some(rect_region(400, 200, 600, 400)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Parent is symmetric around x = 0 (via a MIRROR_X correspondence on pair contacts at -1000/+1000),
    // while placing child `X_off` strictly off-centre at [2000..3000].
    let mut children = BTreeMap::new();
    children.insert("X_off".to_owned(), child_iface);

    let placements = vec![Placement {
        name: "X_off".to_owned(),
        cell: "cell".to_owned(),
        x: 2000,
        y: 0,
        ..Default::default()
    }];
    let rows = vec![
        Row {
            name: "sym_row".to_owned(),
            envelope: MessageField::some(rect(-1200, 1000, 1200, 1600)),
            contacts: vec![
                pin_contact(
                    "sym_l",
                    "M1",
                    "d",
                    "",
                    "nl",
                    "m1",
                    [-1100, 1100, -900, 1500],
                ),
                pin_contact("sym_r", "M2", "d", "", "nr", "m1", [900, 1100, 1100, 1500]),
            ],
            ..Default::default()
        },
        Row {
            name: "r0".to_owned(),
            envelope: MessageField::some(rect(-3000, 0, 3000, 600)),
            contacts: vec![pin_contact(
                "r0.X_off.a",
                "X_off",
                "a",
                "",
                "sig_in",
                "m2",
                [2400, 200, 2600, 400],
            )],
            ..Default::default()
        },
    ];
    let graph = Graph {
        nodes: vec![
            pin_node("pl", "sym_l"),
            pin_node("pr", "sym_r"),
            pin_node("p_a", "r0.X_off.a"),
        ],
        correspondences: vec![Correspondence {
            name: "mirror".to_owned(),
            transform: EnumValue::from(correspondence::Transform::MIRROR_X),
            about: MessageField::some(Pair {
                first: "pl".to_owned(),
                second: "pr".to_owned(),
                ..Default::default()
            }),
            pairs: vec![Pair {
                first: "pl".to_owned(),
                second: "pr".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let scene = build_parent_with_children(
        children,
        placements,
        rows,
        graph,
        Vec::new(),
        None,
        Vec::new(),
        None,
        None,
        None,
    );

    let cb = &scene.child_boundaries[0];
    assert_eq!(cb.p_outline, [2000.0, 0.0, 3000.0, 600.0]);
    assert!(
        cb.l_outline[0] > 0.0,
        "off-centre child left edge {} must remain strictly right of mirror axis 0",
        cb.l_outline[0]
    );
    let lm = &cb.landmarks[0];
    assert!(!lm.promised_coincident);
    assert!(
        lm.l_line[0] > 0.0,
        "off-centre child local axis {} must NOT be snapped to parent mirror axis 0",
        lm.l_line[0]
    );
}

#[test]
fn reflected_bank_preserves_port_group_order_and_selection_identity() {
    let bank_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/bank:bank", "bank", false)),
        outline: MessageField::some(rect(0, 0, 1000, 600)),
        port_groups: vec![PortGroup {
            name: "bits".to_owned(),
            ports: vec!["b0".to_owned(), "b1".to_owned()],
            ..Default::default()
        }],
        ports: vec![
            InterfacePort {
                name: "b0".to_owned(),
                group: "bits".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(0, 200, 200, 400)),
                    designated: MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        x0: 0,
                        y0: 200,
                        x1: 200,
                        y1: 400,
                        mating_ends: vec![MatingEnd {
                            side: EnumValue::from(port::Edge::LEFT),
                            continuable: false,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "b1".to_owned(),
                group: "bits".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(800, 200, 1000, 400)),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        guarantees: vec![Guarantee {
            kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                edges: vec![EnumValue::from(port::Edge::LEFT)],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Place horizontally reflected (GDSII/Ledare: mirror about X-axis then rotate 180°,
    // i.e., `(x, y) -> (1000 - x, y)`, putting `b0` on the right and `b1` on the left).
    let mut children = BTreeMap::new();
    children.insert("X_mir".to_owned(), bank_iface);

    let placements = vec![Placement {
        name: "X_mir".to_owned(),
        cell: "bank".to_owned(),
        x: 1000,
        y: 0,
        rotation: 180,
        mirror: true,
        ..Default::default()
    }];
    let rows = vec![Row {
        name: "r0".to_owned(),
        envelope: MessageField::some(rect(0, 0, 1000, 600)),
        ..Default::default()
    }];
    let scene = build_parent_with_children(
        children,
        placements,
        rows,
        Graph::default(),
        Vec::new(),
        None,
        Vec::new(),
        None,
        None,
        None,
    );

    let cb = &scene.child_boundaries[0];
    assert!(cb.mirror);
    // Group order preserves authored schematic order ["b0", "b1"] even though b0 lands on the right!
    assert_eq!(cb.port_groups[0].port_names, vec!["b0", "b1"]);
    let b0 = &cb.ports[0];
    let b1 = &cb.ports[1];
    assert_eq!(b0.child_port, "b0");
    assert_eq!(b1.child_port, "b1");
    assert!(
        b0.sites[0].p_bounds.unwrap()[0] > b1.sites[0].p_bounds.unwrap()[0],
        "mirroring puts b0 physically to the right of b1"
    );
    // Stable selection keys survive reflection!
    assert_eq!(b0.selection_key, SelectionIdentity::port("X_mir", "b0"));
    assert_eq!(
        b0.sites[0].selection_key,
        SelectionIdentity::site("X_mir", "b0", "")
    );
    // Physical abutting edge moved from left -> right, but selection key stays "abut:left"!
    assert_eq!(cb.abutting_edges[0].edge, "right");
    assert_eq!(
        cb.abutting_edges[0].selection_key,
        SelectionIdentity::guarantee("X_mir", "abut:left")
    );
    // Physical mating end moved from left -> right, but selection key stays "...:left"!
    let m_end = &b0.sites[0].designated.as_ref().unwrap().mating_ends[0];
    assert_eq!(m_end.side, "right");
    assert_eq!(m_end.outward_direction, [1, 0]);
    assert_eq!(
        m_end.selection_key,
        SelectionIdentity::guarantee("X_mir", "guarantee:mating_offer:b0::left")
    );
}

#[test]
fn sites_on_opposite_ends_of_one_run_span_logical_outline() {
    let thru_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/rail:rail", "rail", false)),
        outline: MessageField::some(rect(0, 0, 1000, 600)),
        ports: vec![InterfacePort {
            name: "bus".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_owned(),
                region: MessageField::some(rect_region(0, 250, 1000, 350)),
                designated: MessageField::some(DesignatedConductor {
                    orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    x0: 0,
                    y0: 250,
                    x1: 1000,
                    y1: 350,
                    mating_ends: vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::LEFT),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::RIGHT),
                            continuable: true,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut children = BTreeMap::new();
    children.insert("X_thru".to_owned(), thru_iface);
    let placements = vec![Placement {
        name: "X_thru".to_owned(),
        cell: "rail".to_owned(),
        x: 0,
        y: 0,
        ..Default::default()
    }];
    let rows = vec![Row {
        name: "r0".to_owned(),
        envelope: MessageField::some(rect(0, 0, 1000, 600)),
        ..Default::default()
    }];

    let scene = build_parent_with_children(
        children,
        placements,
        rows,
        Graph::default(),
        Vec::new(),
        None,
        Vec::new(),
        None,
        None,
        None,
    );

    let cb = &scene.child_boundaries[0];
    let bus_site = &cb.ports[0].sites[0];
    assert!(
        (bus_site.l_box[0] - cb.l_outline[0]).abs() < 1e-6
            && (bus_site.l_box[2] - cb.l_outline[2]).abs() < 1e-6,
        "through-run with opposite left+right ends must span child Logical outline X"
    );
}

#[test]
fn two_aliases_on_single_wire_distinct_identities_and_label_deconfliction() {
    // Child exposes three aliased ports (`a`, `b`, `c`) all sharing the same physical site spot & wire.
    let alias_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/alias:alias", "alias", false)),
        outline: MessageField::some(rect(0, 0, 800, 600)),
        ports: vec!["a", "b", "c"]
            .into_iter()
            .map(|name| InterfacePort {
                name: name.to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(300, 200, 500, 400)),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };

    let mut children = BTreeMap::new();
    children.insert("X_alias".to_owned(), alias_iface);
    let placements = vec![Placement {
        name: "X_alias".to_owned(),
        cell: "alias".to_owned(),
        x: 0,
        y: 0,
        ..Default::default()
    }];
    let rows = vec![Row {
        name: "r0".to_owned(),
        envelope: MessageField::some(rect(0, 0, 800, 600)),
        contacts: vec![
            pin_contact(
                "r0.X_alias.a",
                "X_alias",
                "a",
                "",
                "shared_w",
                "m2",
                [300, 200, 500, 400],
            ),
            pin_contact(
                "r0.X_alias.b",
                "X_alias",
                "b",
                "",
                "shared_w",
                "m2",
                [300, 200, 500, 400],
            ),
            pin_contact(
                "r0.X_alias.c",
                "X_alias",
                "c",
                "",
                "shared_w",
                "m2",
                [300, 200, 500, 400],
            ),
        ],
        ..Default::default()
    }];
    let graph = Graph {
        nodes: vec![
            pin_node("pa", "r0.X_alias.a"),
            pin_node("pb", "r0.X_alias.b"),
            pin_node("pc", "r0.X_alias.c"),
        ],
        ..Default::default()
    };
    let circuit_instances = vec![Instance {
        name: "X_alias".to_owned(),
        module: "alias".to_owned(),
        connections: vec![
            Connection {
                port: "a".to_owned(),
                net: "shared_w".to_owned(),
                ..Default::default()
            },
            Connection {
                port: "b".to_owned(),
                net: "shared_w".to_owned(),
                ..Default::default()
            },
            Connection {
                port: "c".to_owned(),
                net: "shared_w".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }];

    let scene = build_parent_with_children(
        children,
        placements,
        rows,
        graph,
        Vec::new(),
        None,
        circuit_instances,
        None,
        None,
        None,
    );

    let cb = &scene.child_boundaries[0];
    assert_eq!(cb.ports.len(), 3);
    assert_ne!(cb.ports[0].selection_key, cb.ports[1].selection_key);
    assert_eq!(cb.ports[0].parent_net, "shared_w");
    assert_eq!(cb.ports[1].parent_net, "shared_w");
    assert_eq!(cb.ports[0].sites[0].label_text, "a (shared_w)");
    assert_eq!(cb.ports[1].sites[0].label_text, "b (shared_w)");
    // Competing labels on the same anchor cleanly escalate: inline -> leader -> inspector!
    assert_eq!(cb.ports[0].sites[0].label_placement, "inline");
    assert_eq!(cb.ports[1].sites[0].label_placement, "leader");
    assert!(cb.ports[1].sites[0].leader_l.is_some());
    assert_eq!(cb.ports[2].sites[0].label_placement, "inspector");
}

#[test]
fn hard_promised_axis_coincidence_vs_separable_incidental_equality() {
    // Two children in stacked rows `r_bot` and `r_top`.
    // Both have vertical landmark `mid` at x = 500 nm, AND `r_top` has two
    // unpromised features with incidental equal X = 500 nm while one attaches
    // to a column pushed right of another column!
    let make_child = |name: &str, with_incidental_pair: bool| {
        let mut ports = vec![InterfacePort {
            name: "p1".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m2".to_owned(),
                region: MessageField::some(rect_region(450, 100, 550, 200)),
                ..Default::default()
            }],
            ..Default::default()
        }];
        if with_incidental_pair {
            ports.push(InterfacePort {
                name: "p2".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m2".to_owned(),
                    region: MessageField::some(rect_region(450, 350, 550, 450)),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        PhysicalInterface {
            format_version: 1,
            semantics_version: 1,
            identity: MessageField::some(identity(name, name, false)),
            outline: MessageField::some(rect(0, 0, 1000, 600)),
            landmarks: vec![Landmark {
                name: "mid".to_owned(),
                axis: EnumValue::from(Axis::AXIS_VERTICAL),
                coordinate_quarter_nm: 2000, // 500 nm
                ..Default::default()
            }],
            ports,
            ..Default::default()
        }
    };

    let mut children = BTreeMap::new();
    children.insert("X_bot".to_owned(), make_child("bot_cell", false));
    children.insert("X_top".to_owned(), make_child("top_cell", true));

    let placements = vec![
        Placement {
            name: "X_bot".to_owned(),
            cell: "bot_cell".to_owned(),
            x: 0,
            y: 0,
            ..Default::default()
        },
        Placement {
            name: "X_top".to_owned(),
            cell: "top_cell".to_owned(),
            x: 0,
            y: 1000,
            ..Default::default()
        },
    ];
    let rows = vec![
        Row {
            name: "r_bot".to_owned(),
            envelope: MessageField::some(rect(0, 0, 1000, 600)),
            contacts: vec![pin_contact(
                "r_bot.X_bot.p1",
                "X_bot",
                "p1",
                "",
                "n_bot",
                "m2",
                [450, 100, 550, 200],
            )],
            ..Default::default()
        },
        Row {
            name: "r_top".to_owned(),
            envelope: MessageField::some(rect(0, 1000, 1000, 1600)),
            contacts: vec![
                pin_contact(
                    "r_top.X_top.p1",
                    "X_top",
                    "p1",
                    "",
                    "n_a",
                    "m2",
                    [450, 1100, 550, 1200],
                ),
                pin_contact(
                    "r_top.X_top.p2",
                    "X_top",
                    "p2",
                    "",
                    "n_b",
                    "m2",
                    [450, 1350, 550, 1450],
                ),
            ],
            ..Default::default()
        },
    ];

    // Add a horizontal segment from `p1` rightwards to `p2`'s column so the parent
    // routing asks `n_a` and `n_b` (which have incidental equal X = 500 nm!) to separate!
    let graph = Graph {
        nodes: vec![
            pin_node("nb", "r_bot.X_bot.p1"),
            pin_node("na", "r_top.X_top.p1"),
            via_node("va", "m2", "m3"),
            pin_node("nc", "r_top.X_top.p2"),
            via_node("vc", "m2", "m3"),
        ],
        segments: vec![
            seg("s1", "na", "va", "m3", segment::Direction::UP),
            seg("s2", "nc", "vc", "m3", segment::Direction::UP),
            seg("s_sep", "va", "vc", "m3", segment::Direction::RIGHT),
        ],
        ..Default::default()
    };

    // Parent promises `X_bot:mid` and `X_top:mid` share x = 500 nm!
    let authored_interface = AuthoredInterface {
        line_positions: vec![
            AuthoredLineAt {
                label: "X_bot.mid".to_owned(),
                axis: EnumValue::from(Axis::AXIS_VERTICAL),
                at_nm: 500,
                line: MessageField::some(AuthoredLine {
                    kind: Some(authored_line::Kind::Single(Box::new(AuthoredLineSource {
                        kind: Some(authored_line_source::Kind::ChildLandmark(Box::new(
                            AuthoredChildLandmark {
                                row: "r_bot".to_owned(),
                                instance: "X_bot".to_owned(),
                                landmark: "mid".to_owned(),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
            AuthoredLineAt {
                label: "X_top.mid".to_owned(),
                axis: EnumValue::from(Axis::AXIS_VERTICAL),
                at_nm: 500,
                line: MessageField::some(AuthoredLine {
                    kind: Some(authored_line::Kind::Single(Box::new(AuthoredLineSource {
                        kind: Some(authored_line_source::Kind::ChildLandmark(Box::new(
                            AuthoredChildLandmark {
                                row: "r_top".to_owned(),
                                instance: "X_top".to_owned(),
                                landmark: "mid".to_owned(),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let scene = build_parent_with_children(
        children,
        placements,
        rows,
        graph,
        Vec::new(),
        None,
        Vec::new(),
        Some(authored_interface),
        None,
        None,
    );

    let bot = scene
        .child_boundaries
        .iter()
        .find(|c| c.instance == "X_bot")
        .expect("X_bot");
    let top = scene
        .child_boundaries
        .iter()
        .find(|c| c.instance == "X_top")
        .expect("X_top");

    // Hard parent-promised axis coincidence holds exactly in Logical X!
    assert!(bot.landmarks[0].promised_coincident);
    assert!(top.landmarks[0].promised_coincident);
    assert!(
        (bot.landmarks[0].l_line[0] - top.landmarks[0].l_line[0]).abs() < 1e-6,
        "promised vertical landmarks must be exactly collinear in Logical ({} vs {})",
        bot.landmarks[0].l_line[0],
        top.landmarks[0].l_line[0]
    );

    // Incidental equal X between `X_top.p1` and `X_top.p2` separates cleanly without conflict!
    let p1_lx = top.ports[0].sites[0].l_anchor[0];
    let p2_lx = top.ports[1].sites[0].l_anchor[0];
    assert!(
        p2_lx > p1_lx + 1.0,
        "incidental equal X ({p1_lx} vs {p2_lx}) must be allowed to separate cleanly"
    );
}

// =============================================================================
// 8. Full JSON Serialization Round-Trip & Mask-Only Path Unchanged
// =============================================================================

#[test]
fn json_serialization_roundtrip_and_mask_only_unchanged() {
    let parent_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/top:top", "top", false)),
        outline: MessageField::some(rect(0, 0, 1200, 800)),
        port_groups: vec![PortGroup {
            name: "io".to_owned(),
            ports: vec!["sig_in".to_owned()],
            ..Default::default()
        }],
        landmarks: vec![Landmark {
            name: "center".to_owned(),
            axis: EnumValue::from(Axis::AXIS_VERTICAL),
            coordinate_quarter_nm: 2400,
            ..Default::default()
        }],
        ports: vec![InterfacePort {
            name: "sig_in".to_owned(),
            group: "io".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m2".to_owned(),
                region: MessageField::some(inverted_u_region()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let child_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/leaf:leaf", "leaf", false)),
        outline: MessageField::some(rect(0, 0, 600, 400)),
        ports: vec![InterfacePort {
            name: "a".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m2".to_owned(),
                region: MessageField::some(rect_region(100, 100, 300, 300)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut children = BTreeMap::new();
    children.insert("X0".to_owned(), child_iface);

    let scene = build_parent_with_children(
        children,
        vec![Placement {
            name: "X0".to_owned(),
            cell: "leaf".to_owned(),
            x: 100,
            y: 100,
            ..Default::default()
        }],
        vec![Row {
            name: "r0".to_owned(),
            envelope: MessageField::some(rect(100, 100, 700, 500)),
            ..Default::default()
        }],
        Graph::default(),
        Vec::new(),
        None,
        Vec::new(),
        None,
        Some(parent_iface),
        None,
    );

    let serialized = layout_view::json::json(&scene, None, None);
    let value: serde_json::Value = serde_json::from_str(&serialized).expect("valid JSON");
    assert_eq!(value["hasInterface"], true);
    assert_eq!(value["initialMode"], "logical");

    let roundtrip_iface: InterfaceScene =
        serde_json::from_value(value["interface"].clone()).expect("deserialize InterfaceScene");
    assert_eq!(
        Some(&roundtrip_iface),
        scene.interface.as_ref(),
        "InterfaceScene must round-trip losslessly through json::json"
    );

    let roundtrip_children: Vec<ChildBoundaryScene> =
        serde_json::from_value(value["childBoundaries"].clone())
            .expect("deserialize ChildBoundaryScene list");
    assert_eq!(
        roundtrip_children, scene.child_boundaries,
        "ChildBoundaryScene list must round-trip losslessly through json::json"
    );

    // Summary lists the modes in the mode bar's order, Interface last.
    let summary_text = layout_view::summary::render(&scene, false);
    assert!(summary_text.contains("Modes: Logical, Proportional, Interface\n"));
    assert!(summary_text.contains("Physical Interface:"));
    assert!(summary_text.contains("Child Interface Boundaries:"));

    // Mask-only path remains completely unchanged (`hasInterface == false`, no `interface` key).
    let mask_rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "mask_only",
            gds: Some(SQUARE_GDS),
            mask_only: true,
            ..Default::default()
        },
        Path::new("square.gds"),
        true,
        &layout_view::html::Options::default(),
    )
    .expect("mask-only renders");
    assert!(!mask_rendered.scene.has_interface);
    assert!(mask_rendered.scene.interface.is_none());
    let mask_json_str = layout_view::json::json(&mask_rendered.scene, None, None);
    let mask_json: serde_json::Value =
        serde_json::from_str(&mask_json_str).expect("valid mask JSON");
    assert_eq!(mask_json["hasInterface"], false);
    assert_eq!(mask_json["initialMode"], "mask");
    assert!(mask_json.get("interface").is_none());
    assert!(mask_json.get("childBoundaries").is_none());
}

#[test]
fn full_render_all_with_interface_bindings_report_and_child_interfaces() {
    let parent_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/top:top", "top", false)),
        outline: MessageField::some(rect(0, 0, 1000, 800)),
        landmarks: vec![Landmark {
            name: "bus_lm".to_owned(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm: 1600,
            ..Default::default()
        }],
        ports: vec![InterfacePort {
            name: "in_a".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m2".to_owned(),
                region: MessageField::some(rect_region(0, 300, 1000, 500)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let bindings = DrawingBindings {
        format_version: 1,
        source_handles: vec![SourceHandle {
            handle: "bus_lm".to_owned(),
            kind: "landmark".to_owned(),
            along_handle: "r_in_a".to_owned(),
            ..Default::default()
        }],
        run_contributions: vec![RunContribution {
            contribution_id: "rc_0".to_owned(),
            run_id: "r_in_a".to_owned(),
            layer: "m2".to_owned(),
            net: "in_a".to_owned(),
            rect: MessageField::some(rect(0, 300, 1000, 500)),
            shape_index: 0,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        }],
        site_backings: vec![SiteBacking {
            port: "in_a".to_owned(),
            site_key: String::new(),
            contribution_ids: vec!["rc_0".to_owned()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let report = InterfaceReport {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/top:top", "top", false)),
        checked: true,
        passed: true,
        ..Default::default()
    };
    let child_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/leaf:leaf", "leaf", false)),
        outline: MessageField::some(rect(0, 0, 400, 400)),
        ports: vec![InterfacePort {
            name: "x".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m2".to_owned(),
                region: MessageField::some(rect_region(100, 100, 300, 300)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![Row {
            name: "r0".to_owned(),
            envelope: MessageField::some(rect(0, 0, 1000, 800)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let cells = Library {
        top: "top".to_owned(),
        cells: vec![Cell {
            name: "top".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                placements: vec![Placement {
                    name: "X_leaf".to_owned(),
                    cell: "leaf".to_owned(),
                    x: 200,
                    y: 200,
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let exp_b = expanded.encode_to_vec();
    let rows_b = rows.encode_to_vec();
    let cells_b = cells.encode_to_vec();
    let pi_b = parent_iface.encode_to_vec();
    let db_b = bindings.encode_to_vec();
    let rep_b = report.encode_to_vec();
    let child_b = child_iface.encode_to_vec();
    let child_slices = [("X_leaf", child_b.as_slice())];

    let rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "top",
            pdk_name: "demo",
            expanded: Some(&exp_b),
            rows_initial: Some(&rows_b),
            rows_lowered: Some(&rows_b),
            cells: Some(&cells_b),
            physical_interface: Some(&pi_b),
            drawing_bindings: Some(&db_b),
            interface_report: Some(&rep_b),
            child_interfaces: &child_slices,
            ..Default::default()
        },
        Path::new("top.stk"),
        true,
        &layout_view::html::Options::default(),
    )
    .expect("full render_all succeeds");

    assert!(rendered.scene.has_interface);
    let iface = rendered.scene.interface.as_ref().expect("interface scene");
    assert!(iface.checked);
    assert_eq!(iface.passed, Some(true));
    assert_eq!(iface.landmarks[0].shared_sources.len(), 1);
    assert_eq!(rendered.scene.child_boundaries.len(), 1);
    assert_eq!(rendered.scene.child_boundaries[0].instance, "X_leaf");
    assert!(rendered.html.contains(r#""hasInterface":true"#));
    assert!(rendered.html.contains(r#""childBoundaries":["#));
    let modes_line = rendered
        .summary
        .lines()
        .find(|line| line.starts_with("Modes: "))
        .expect("summary lists the modes");
    assert!(modes_line.starts_with("Modes: Logical, Proportional"));
    assert!(modes_line.ends_with("Interface"));
    assert!(rendered.summary.contains("passed=true"));

    // Standalone private subcell render_all without expanded/rows/gds.
    let sub_rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "leaf_sub",
            pdk_name: "demo",
            physical_interface: Some(&child_b),
            private_subcell: Some("sub_call_2"),
            enclosing_wiring_check: Some("//blocks/top:wiring_check"),
            ..Default::default()
        },
        Path::new("leaf.binpb"),
        true,
        &layout_view::html::Options::default(),
    )
    .expect("standalone private subcell render_all succeeds");
    let sub_iface = sub_rendered
        .scene
        .interface
        .as_ref()
        .expect("subcell interface");
    assert!(sub_iface.is_private_subcell);
    assert_eq!(sub_iface.occurrence_path, "sub_call_2");
    assert_eq!(
        sub_iface.enclosing_wiring_check.as_deref(),
        Some("//blocks/top:wiring_check")
    );
    assert!(sub_iface.ports[0].policy_rows.is_empty());
}

#[test]
fn through_site_bounds_child_outline_and_attachment_logical_point() {
    // Child has a full-height vertical through-site `vdd` (bottom+top mating
    // ends -> `spans_y = true`) and a shorter non-spanning site `y`. Both
    // attach to parent horizontal tracks routed below the child's initial row.
    let child_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/inv:inv", "inv", false)),
        outline: MessageField::some(rect(0, 0, 2000, 4000)),
        ports: vec![
            InterfacePort {
                name: "vdd".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(rect_region(300, 0, 500, 4000)),
                    designated: MessageField::some(DesignatedConductor {
                        x0: 300,
                        y0: 0,
                        x1: 500,
                        y1: 4000,
                        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        mating_ends: vec![
                            MatingEnd {
                                side: EnumValue::from(port::Edge::BOTTOM),
                                continuable: true,
                                ..Default::default()
                            },
                            MatingEnd {
                                side: EnumValue::from(port::Edge::TOP),
                                continuable: true,
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(rect_region(1200, 1000, 1400, 4000)),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let rows = vec![Row {
        name: "stages".to_owned(),
        envelope: MessageField::some(rect(0, 0, 2000, 4000)),
        contacts: vec![
            pin_contact(
                "stages.X1.vdd",
                "X1",
                "vdd",
                "",
                "vdd",
                "m3",
                [300, 0, 500, 4000],
            ),
            pin_contact(
                "stages.X1.y",
                "X1",
                "y",
                "",
                "mid",
                "m3",
                [1200, 1000, 1400, 4000],
            ),
        ],
        ..Default::default()
    }];

    let graph = Graph {
        nodes: vec![
            pin_node("p_vdd", "stages.X1.vdd"),
            via_node("v_vdd", "m3", "m4"),
            pin_node("p_y", "stages.X1.y"),
            via_node("v_y", "m3", "m4"),
        ],
        segments: vec![
            seg("s_vdd_l", "p_vdd", "v_vdd", "m4", segment::Direction::RIGHT),
            seg("s_y_l", "p_y", "v_y", "m4", segment::Direction::RIGHT),
        ],
        ..Default::default()
    };

    let mut graph_with_at = graph;
    for n in &mut graph_with_at.nodes {
        if let Some(node::Kind::Via(v)) = &mut n.kind {
            if v.name == "v_vdd" {
                v.at = Some("p_vdd".to_owned());
            } else if v.name == "v_y" {
                v.at = Some("p_y".to_owned());
            }
        }
    }

    let drawn = Drawn {
        points: vec![
            DrawnPoint {
                name: "p_vdd".to_owned(),
                x: 400,
                y: 600,
                ..Default::default()
            },
            DrawnPoint {
                name: "v_vdd".to_owned(),
                x: 400,
                y: 600,
                ..Default::default()
            },
            DrawnPoint {
                name: "p_y".to_owned(),
                x: 1300,
                y: 1200,
                ..Default::default()
            },
            DrawnPoint {
                name: "v_y".to_owned(),
                x: 1300,
                y: 1200,
                ..Default::default()
            },
        ],
        shapes: vec![
            Owned {
                owner: "v_vdd@0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m3".to_owned(),
                    net: "vdd".to_owned(),
                    rect: MessageField::some(rect(320, 480, 480, 720)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "v_vdd@0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "via3".to_owned(),
                    net: "vdd".to_owned(),
                    rect: MessageField::some(rect(360, 560, 440, 640)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "v_y@0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m3".to_owned(),
                    net: "mid".to_owned(),
                    rect: MessageField::some(rect(1220, 1080, 1380, 1320)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "v_y@0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "via3".to_owned(),
                    net: "mid".to_owned(),
                    rect: MessageField::some(rect(1260, 1160, 1340, 1240)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let expanded = Expanded {
        graph: MessageField::some(graph_with_at),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            tracks: vec![
                TrackIndex {
                    label: "t_vdd".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_vdd".to_owned(),
                        net: "vdd".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_vdd".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                TrackIndex {
                    label: "t_mid".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_mid".to_owned(),
                        net: "mid".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_y".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let rows_proto = Rows {
        rows: rows.clone(),
        pins: rows[0]
            .contacts
            .iter()
            .map(|c| placed_rust_proto::ledare::rows::Pin {
                name: c.name.clone(),
                shape: c.shape.clone(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let cells = Library {
        top: "top".to_owned(),
        cells: vec![Cell {
            name: "top".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                placements: vec![Placement {
                    name: "X1".to_owned(),
                    cell: "inv".to_owned(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_owned(),
        modules: vec![Module {
            name: "top".to_owned(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Instance {
                    name: "X1".to_owned(),
                    module: "inv".to_owned(),
                    connections: vec![
                        Connection {
                            port: "vdd".to_owned(),
                            net: "vdd".to_owned(),
                            ..Default::default()
                        },
                        Connection {
                            port: "y".to_owned(),
                            net: "mid".to_owned(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut child_interfaces = BTreeMap::new();
    child_interfaces.insert("X1".to_owned(), child_iface);

    let scene = build_scene(&Inputs {
        title: "buf_test",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows_proto,
        rows_lowered: Some(&rows_proto),
        drawn: Some(&drawn),
        declarations: None,
        rows_statements: None,
        circuit: Some(&circuit),
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: Some(&child_interfaces),
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    let cb = &scene.child_boundaries[0];
    let vdd_site = &cb
        .ports
        .iter()
        .find(|p| p.child_port == "vdd")
        .unwrap()
        .sites[0];
    let y_site = &cb.ports.iter().find(|p| p.child_port == "y").unwrap().sites[0];

    // Both sites stay strictly inside the child's finalized logical outline, and
    // the through-site `vdd` spans the outline's full height while containing its via.
    for site in [vdd_site, y_site] {
        assert!(
            site.l_box[0] >= cb.l_outline[0] - 1e-6
                && site.l_box[1] >= cb.l_outline[1] - 1e-6
                && site.l_box[2] <= cb.l_outline[2] + 1e-6
                && site.l_box[3] <= cb.l_outline[3] + 1e-6,
            "site {} l_box {:?} must stay inside child l_outline {:?}",
            site.display_name,
            site.l_box,
            cb.l_outline
        );
    }
    assert!((vdd_site.l_box[1] - cb.l_outline[1]).abs() < 1e-6);
    assert!((vdd_site.l_box[3] - cb.l_outline[3]).abs() < 1e-6);

    // Attachment logical marker agrees with the parent via node's logical
    // coordinates instead of being pinned to the site centre.
    let v_vdd_ent = scene
        .entities
        .iter()
        .position(|e| e.name == "v_vdd")
        .unwrap();
    let v_vdd = scene.vias.iter().find(|v| v.entity == v_vdd_ent).unwrap();
    assert_eq!(vdd_site.attachments.len(), 1);
    let att_pt = vdd_site.attachments[0].l_point;
    assert!(
        (att_pt[0] - v_vdd.lx).abs() < 1e-6 && (att_pt[1] - v_vdd.ly).abs() < 1e-6,
        "vdd attachment l_point {att_pt:?} must match parent via ({}, {})",
        v_vdd.lx,
        v_vdd.ly
    );
    assert!(
        v_vdd.ly >= vdd_site.l_box[1] - 1e-6 && v_vdd.ly <= vdd_site.l_box[3] + 1e-6,
        "vdd through-site l_box {:?} must cover via ly {}",
        vdd_site.l_box,
        v_vdd.ly
    );
}

#[test]
fn deduplicates_via_cuts_and_excludes_forwarded_copy_attachments() {
    let child_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/inv:inv", "inv", false)),
        outline: MessageField::some(rect(0, 0, 2000, 3000)),
        ports: vec![
            InterfacePort {
                name: "vdd".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(rect_region(200, 0, 600, 3000)),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "a".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(rect_region(1200, 0, 1600, 3000)),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Real DrawingBindings emits every shape once in `run_contributions` and
    // once in `layer_ownership`, and marks forwarded copies with
    // `CONTRIBUTION_FORWARDED_COPY`.
    let bindings = DrawingBindings {
        format_version: 1,
        instances: vec![PlacedInstanceBinding {
            instance: "X1".to_owned(),
            child_field: "inv".to_owned(),
            child_top_cell: "inv".to_owned(),
            x: 0,
            y: 0,
            ..Default::default()
        }],
        run_contributions: vec![
            RunContribution {
                contribution_id: "c:pad".to_owned(),
                run_id: "w_vdd".to_owned(),
                layer: "m3".to_owned(),
                net: "vdd".to_owned(),
                rect: MessageField::some(rect(240, 1000, 560, 1600)),
                shape_index: 10,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_PAD),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c:cut0".to_owned(),
                run_id: "w_vdd".to_owned(),
                layer: "via3".to_owned(),
                net: "vdd".to_owned(),
                rect: MessageField::some(rect(320, 1100, 480, 1260)),
                shape_index: 11,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c:cut1".to_owned(),
                run_id: "w_vdd".to_owned(),
                layer: "via3".to_owned(),
                net: "vdd".to_owned(),
                rect: MessageField::some(rect(320, 1340, 480, 1500)),
                shape_index: 12,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c:fwd_a".to_owned(),
                run_id: "forward:X1.a".to_owned(),
                layer: "m3".to_owned(),
                net: "a".to_owned(),
                rect: MessageField::some(rect(1200, 0, 1600, 3000)),
                shape_index: 20,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_FORWARDED_COPY),
                ..Default::default()
            },
        ],
        layer_ownership: vec![
            LayerOwnership {
                layer: "m3".to_owned(),
                net: "vdd".to_owned(),
                owner_id: "w_vdd".to_owned(),
                rect: MessageField::some(rect(240, 1000, 560, 1600)),
                shape_index: 10,
                is_via_pad: true,
                ..Default::default()
            },
            LayerOwnership {
                layer: "via3".to_owned(),
                net: "vdd".to_owned(),
                owner_id: "w_vdd".to_owned(),
                rect: MessageField::some(rect(320, 1100, 480, 1260)),
                shape_index: 11,
                is_via_cut: true,
                ..Default::default()
            },
            LayerOwnership {
                layer: "via3".to_owned(),
                net: "vdd".to_owned(),
                owner_id: "w_vdd".to_owned(),
                rect: MessageField::some(rect(320, 1340, 480, 1500)),
                shape_index: 12,
                is_via_cut: true,
                ..Default::default()
            },
            LayerOwnership {
                layer: "m3".to_owned(),
                net: "a".to_owned(),
                owner_id: "forward:X1.a".to_owned(),
                rect: MessageField::some(rect(1200, 0, 1600, 3000)),
                shape_index: 20,
                ..Default::default()
            },
        ],
        forwarded_copies: vec![ForwardedCopy {
            instance: "X1".to_owned(),
            child_port: "a".to_owned(),
            parent_port: "a".to_owned(),
            layer: "m3".to_owned(),
            rect: MessageField::some(rect(1200, 0, 1600, 3000)),
            ..Default::default()
        }],
        ..Default::default()
    };

    let report = InterfaceReport {
        checked: true,
        passed: true,
        entries: vec![InterfaceCheckEntry {
            key: "external_wiring:net:vdd".to_owned(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
            status: EnumValue::from(
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
            ),
            port: "vdd".to_owned(),
            attachment_events: vec![AttachmentEvent {
                instance: "X1".to_owned(),
                port: "vdd".to_owned(),
                site_key: String::new(),
                layer: "m3".to_owned(),
                rect: MessageField::some(rect(240, 1000, 560, 1600)),
                cut_count: 2,
                parent_net: "vdd".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let rows = Rows {
        rows: vec![Row {
            name: "r0".to_owned(),
            envelope: MessageField::some(rect(0, 0, 2000, 3000)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_owned(),
        modules: vec![Module {
            name: "top".to_owned(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Instance {
                    name: "X1".to_owned(),
                    module: "inv".to_owned(),
                    connections: vec![
                        Connection {
                            port: "vdd".to_owned(),
                            net: "vdd".to_owned(),
                            ..Default::default()
                        },
                        Connection {
                            port: "a".to_owned(),
                            net: "a".to_owned(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut child_interfaces = BTreeMap::new();
    child_interfaces.insert("inv".to_owned(), child_iface);

    let scene = build_scene(&Inputs {
        title: "dedup_test",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: None,
        rows_statements: None,
        circuit: Some(&circuit),
        cells: None,
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: Some(&bindings),
        interface_report: Some(&report),
        child_interfaces: Some(&child_interfaces),
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    let cb = &scene.child_boundaries[0];
    let vdd = &cb
        .ports
        .iter()
        .find(|p| p.child_port == "vdd")
        .unwrap()
        .sites[0];
    assert_eq!(vdd.attachments.len(), 1);
    assert_eq!(vdd.attachments[0].kind, "via");
    assert_eq!(
        vdd.attachments[0].cut_count, 2,
        "via cuts must not double-count"
    );
    assert_eq!(vdd.attachments[0].cut_rects.len(), 2);
    assert_eq!(vdd.attachments[0].cut_layers, ["via3", "via3"]);
    assert_eq!(vdd.attachments[0].pad_rects.len(), 1);

    let a = &cb.ports.iter().find(|p| p.child_port == "a").unwrap().sites[0];
    assert!(
        a.attachments.is_empty(),
        "forwarded copy without parent routing must not create a wire_touch attachment: {:?}",
        a.attachments
    );
}

#[test]
fn checker_faithful_child_site_and_parent_policy_failure_attribution() {
    let buf_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/buf:buf", "buf", false)),
        outline: MessageField::some(rect(0, 0, 2000, 2000)),
        ports: vec![InterfacePort {
            name: "vdd".to_owned(),
            sites: vec![
                Site {
                    key: "left".to_owned(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(rect_region(100, 0, 300, 2000)),
                    ..Default::default()
                },
                Site {
                    key: "right".to_owned(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(rect_region(1700, 0, 1900, 2000)),
                    ..Default::default()
                },
                Site {
                    key: "bus".to_owned(),
                    layer: "m4".to_owned(),
                    optional_site: true,
                    region: MessageField::some(rect_region(100, 800, 1900, 1000)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        requirements: vec![Requirement {
            port: "vdd".to_owned(),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                site_keys: vec!["left".to_owned(), "right".to_owned()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Parent exposes `vdd` with a public site key `"top_rail"` differing from
    // the child site keys `"left"`/`"right"`, plus an unrelated second row `"aux"`.
    let parent_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/cmp:cmp", "cmp", false)),
        outline: MessageField::some(rect(0, 0, 5000, 2000)),
        ports: vec![InterfacePort {
            name: "vdd".to_owned(),
            sites: vec![
                Site {
                    key: "top_rail".to_owned(),
                    layer: "m4".to_owned(),
                    region: MessageField::some(rect_region(0, 1800, 5000, 2000)),
                    ..Default::default()
                },
                Site {
                    key: "aux".to_owned(),
                    layer: "m4".to_owned(),
                    region: MessageField::some(rect_region(0, 0, 5000, 200)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        requirements: vec![
            Requirement {
                port: "vdd".to_owned(),
                kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    site_keys: vec!["top_rail".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Requirement {
                port: "vdd".to_owned(),
                kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    site_keys: vec!["aux".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let shared_atts = vec![
        AttachmentEvent {
            instance: "XL".to_owned(),
            port: "vdd".to_owned(),
            site_key: "left".to_owned(),
            layer: "m3".to_owned(),
            rect: MessageField::some(rect(120, 900, 280, 1100)),
            cut_count: 2,
            parent_net: "vdd".to_owned(),
            ..Default::default()
        },
        AttachmentEvent {
            instance: "XR".to_owned(),
            port: "vdd".to_owned(),
            site_key: "right".to_owned(),
            layer: "m3".to_owned(),
            rect: MessageField::some(rect(4720, 900, 4880, 1100)),
            cut_count: 2,
            parent_net: "vdd".to_owned(),
            ..Default::default()
        },
    ];
    let report = InterfaceReport {
        checked: true,
        passed: false,
        entries: vec![
            InterfaceCheckEntry {
                key: "external_wiring:coverage:vdd:0".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                occurrence_path: "XL".to_owned(),
                port: "vdd".to_owned(),
                site_key: "right".to_owned(),
                attachment_events: shared_atts.clone(),
                counterexample: MessageField::some(Counterexample {
                    description: "XL.vdd:right unfed".to_owned(),
                    connected_sites: vec!["vdd:top_rail".to_owned()],
                    unfed_branches: vec!["XL.vdd:right".to_owned()],
                    ..Default::default()
                }),
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:coverage:vdd:1".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                occurrence_path: "XR".to_owned(),
                port: "vdd".to_owned(),
                site_key: "left".to_owned(),
                attachment_events: shared_atts,
                counterexample: MessageField::some(Counterexample {
                    description: "XR.vdd:left unfed".to_owned(),
                    connected_sites: vec!["vdd:top_rail".to_owned()],
                    unfed_branches: vec!["XR.vdd:left".to_owned()],
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let mut child_ifaces = BTreeMap::new();
    child_ifaces.insert("buf".to_owned(), buf_iface);
    let scene = build_parent_with_children(
        child_ifaces,
        vec![
            Placement {
                name: "XL".to_owned(),
                cell: "buf".to_owned(),
                x: 0,
                y: 0,
                ..Default::default()
            },
            Placement {
                name: "XR".to_owned(),
                cell: "buf".to_owned(),
                x: 3000,
                y: 0,
                ..Default::default()
            },
        ],
        vec![Row {
            name: "pair".to_owned(),
            envelope: MessageField::some(rect(0, 0, 5000, 2000)),
            ..Default::default()
        }],
        Graph::default(),
        vec![FrameIndex {
            label: "core".to_owned(),
            ..Default::default()
        }],
        None,
        vec![
            Instance {
                name: "XL".to_owned(),
                module: "buf".to_owned(),
                connections: vec![Connection {
                    port: "vdd".to_owned(),
                    net: "vdd".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Instance {
                name: "XR".to_owned(),
                module: "buf".to_owned(),
                connections: vec![Connection {
                    port: "vdd".to_owned(),
                    net: "vdd".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        None,
        Some(parent_iface),
        Some(report),
    );

    // Only XL.vdd:right and XR.vdd:left are marked violated; fed sites are
    // satisfied_locally with deduplicated attachments; optional bus sites are
    // passed (never violated).
    let mut violated: Vec<String> = Vec::new();
    for cb in &scene.child_boundaries {
        let p = &cb.ports[0];
        for s in &p.sites {
            if s.status == "violated" {
                violated.push(format!("{}.{}:{}", cb.instance, p.child_port, s.key));
            }
            if (cb.instance == "XL" && s.key == "left") || (cb.instance == "XR" && s.key == "right")
            {
                assert_eq!(s.status, "satisfied_locally");
                assert_eq!(
                    s.attachments.len(),
                    1,
                    "report attachments must deduplicate"
                );
            }
            if s.optional_site {
                assert_ne!(
                    s.status, "violated",
                    "optional bus site must not be violated"
                );
            }
        }
    }
    violated.sort();
    assert_eq!(violated, vec!["XL.vdd:right", "XR.vdd:left"]);

    // Parent policy row `top_rail` receives the violated status and merged
    // counterexample even though child site keys (`left`/`right`) differ from
    // `top_rail`, while the unrelated `aux` row is NOT falsely violated.
    let parent_vdd = &scene.interface.as_ref().unwrap().ports[0];
    let top_rail_row = parent_vdd
        .policy_rows
        .iter()
        .find(|r| r.site_keys == vec!["top_rail"])
        .expect("top_rail row");
    assert_eq!(top_rail_row.status, "violated");
    let ce = top_rail_row
        .counterexample
        .as_ref()
        .expect("top_rail row carries merged counterexample");
    assert_eq!(ce.connected_sites, vec!["vdd:top_rail"]);
    assert_eq!(ce.unfed_branches, vec!["XL.vdd:right", "XR.vdd:left"]);

    let aux_row = parent_vdd
        .policy_rows
        .iter()
        .find(|r| r.site_keys == vec!["aux"])
        .expect("aux row");
    assert_ne!(
        aux_row.status, "violated",
        "unrelated parent row must not inherit top_rail's coverage failure"
    );
}

#[test]
fn horizontal_alignment_promise_aligns_multi_frame_landmarks() {
    let buf_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/buf:buf", "buf", false)),
        outline: MessageField::some(rect(0, 0, 1500, 2000)),
        landmarks: vec![Landmark {
            name: "rails_mid".to_owned(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm: 4000,
            ..Default::default()
        }],
        ports: vec![InterfacePort {
            name: "vdd".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_owned(),
                region: MessageField::some(rect_region(200, 0, 400, 2000)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Frame left has an extra bottom row below `row_l` so without horizontal
    // alignment propagation, `XL.rails_mid` and `XR.rails_mid` sit at different
    // logical Y coordinates.
    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        frames: vec![
            FrameIndex {
                name: "left".to_owned(),
                label: "left".to_owned(),
                ..Default::default()
            },
            FrameIndex {
                name: "right".to_owned(),
                label: "right".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let rows = Rows {
        frames: vec![
            placed_rust_proto::ledare::rows::Frame {
                name: "left".to_owned(),
                rows: vec!["row_l".to_owned(), "row_l_extra".to_owned()],
                ..Default::default()
            },
            placed_rust_proto::ledare::rows::Frame {
                name: "right".to_owned(),
                rows: vec!["row_r".to_owned()],
                ..Default::default()
            },
        ],
        rows: vec![
            Row {
                name: "row_l".to_owned(),
                envelope: MessageField::some(rect(0, 1000, 1500, 3000)),
                ..Default::default()
            },
            Row {
                name: "row_l_extra".to_owned(),
                envelope: MessageField::some(rect(0, 0, 1500, 800)),
                ..Default::default()
            },
            Row {
                name: "row_r".to_owned(),
                envelope: MessageField::some(rect(3000, 1000, 4500, 3000)),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let declarations = Declarations {
        align_links: vec![AlignLink {
            anchor: MessageField::some(AlignAnchor {
                kind: EnumValue::from(align_anchor::Kind::LANDMARK),
                instance: "XR".to_owned(),
                landmark: "rails_mid".to_owned(),
                ..Default::default()
            }),
            ref_anchor: MessageField::some(AlignAnchor {
                kind: EnumValue::from(align_anchor::Kind::LANDMARK),
                instance: "XL".to_owned(),
                landmark: "rails_mid".to_owned(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let cells = Library {
        top: "top".to_owned(),
        cells: vec![Cell {
            name: "top".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                placements: vec![
                    Placement {
                        name: "XL".to_owned(),
                        cell: "buf".to_owned(),
                        x: 0,
                        y: 1000,
                        ..Default::default()
                    },
                    Placement {
                        name: "XR".to_owned(),
                        cell: "buf".to_owned(),
                        x: 3000,
                        y: 1000,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut child_ifaces = BTreeMap::new();
    child_ifaces.insert("buf".to_owned(), buf_iface);

    let scene = build_scene(&Inputs {
        title: "align_h_test",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: None,
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: Some(&child_ifaces),
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    let xl = scene
        .child_boundaries
        .iter()
        .find(|c| c.instance == "XL")
        .unwrap();
    let xr = scene
        .child_boundaries
        .iter()
        .find(|c| c.instance == "XR")
        .unwrap();
    let xl_lm = xl.landmarks.iter().find(|l| l.name == "rails_mid").unwrap();
    let xr_lm = xr.landmarks.iter().find(|l| l.name == "rails_mid").unwrap();
    assert!(
        xl_lm.promised_coincident,
        "XL.rails_mid must be promisedCoincident"
    );
    assert!(
        xr_lm.promised_coincident,
        "XR.rails_mid must be promisedCoincident"
    );
    assert!(
        (xl_lm.l_line[1] - xr_lm.l_line[1]).abs() < 1e-6,
        "horizontally aligned multi-frame landmarks must solve to equal logical Y: XL={}, XR={}",
        xl_lm.l_line[1],
        xr_lm.l_line[1]
    );
    assert!(
        !xl.detail_indicators
            .iter()
            .any(|d| d.kind == "collinearity_not_preserved")
            && !xr
                .detail_indicators
                .iter()
                .any(|d| d.kind == "collinearity_not_preserved"),
        "preserved horizontal alignment must not emit collinearity_not_preserved"
    );
}

#[test]
fn inverted_u_child_site_logical_morph_preserves_cavity() {
    let child_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/u:u", "u_cell", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        ports: vec![InterfacePort {
            name: "u_pin".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m2".to_owned(),
                region: MessageField::some(inverted_u_region()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut child_ifaces = BTreeMap::new();
    child_ifaces.insert("u_cell".to_owned(), child_iface);

    let rows = Rows {
        rows: vec![Row {
            name: "r0".to_owned(),
            envelope: MessageField::some(rect(0, 0, 1000, 1000)),
            ..Default::default()
        }],
        objects: vec![placed_rust_proto::ledare::rows::Object {
            name: "obj_r0".to_owned(),
            row: "r0".to_owned(),
            rect: MessageField::some(rect(0, 0, 1000, 1000)),
            cells: vec![placed_rust_proto::ledare::rows::RowCell {
                instance: "XU".to_owned(),
                rect: MessageField::some(rect(0, 0, 1000, 1000)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let cells = Library {
        top: "top".to_owned(),
        cells: vec![Cell {
            name: "top".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                placements: vec![Placement {
                    name: "XU".to_owned(),
                    cell: "u_cell".to_owned(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Instances(Box::new(Instances {
                    name: MessageField::some(Value {
                        value: Some(value::Value::Str("r0".to_owned())),
                        ..Default::default()
                    }),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let scene = build_scene(&Inputs {
        title: "u_cavity_test",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: None,
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: Some(&child_ifaces),
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    let site = &scene.child_boundaries[0].ports[0].sites[0];
    let m2_layer = *scene
        .palette
        .by_name
        .get("m2")
        .expect("m2 layer in palette");
    let site_morphs: Vec<&layout_view::scene::MorphRect> = scene
        .morph_rects
        .iter()
        .filter(|r| r.layer == m2_layer)
        .collect();
    assert!(
        site_morphs.len() >= 3,
        "inverted-U site must emit its individual slabs, got {}",
        site_morphs.len()
    );

    let [lx0, ly0, lx1, ly1] = site.l_box;
    let w = lx1 - lx0;
    let h = ly1 - ly0;
    let point_covered = |x: f64, y: f64| {
        site_morphs
            .iter()
            .any(|r| x >= r.l[0] && x <= r.l[2] && y >= r.l[1] && y <= r.l[3])
    };
    // Empty centre cavity of inverted-U ([200..800, 0..800] inside [0..1000, 0..1000])
    // must NOT be covered by any logical morph rectangle.
    assert!(
        !point_covered(lx0 + 0.5 * w, ly0 + 0.4 * h),
        "logical morph rectangles must not fill the inverted-U centre cavity: {:?}",
        site_morphs.iter().map(|r| r.l).collect::<Vec<_>>()
    );
    // Both vertical legs and the top bridge ARE covered in Logical space.
    assert!(
        point_covered(lx0 + 0.1 * w, ly0 + 0.4 * h),
        "left leg covered"
    );
    assert!(
        point_covered(lx0 + 0.9 * w, ly0 + 0.4 * h),
        "right leg covered"
    );
    assert!(
        point_covered(lx0 + 0.5 * w, ly0 + 0.9 * h),
        "top bridge covered"
    );
}

#[test]
fn shared_source_resolves_real_authored_interface_and_drawing_bindings() {
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/inv:inv", "inv", false)),
        outline: MessageField::some(rect(-500, 0, 500, 2000)),
        landmarks: vec![
            Landmark {
                name: "y_col".to_owned(),
                axis: EnumValue::from(Axis::AXIS_VERTICAL),
                coordinate_quarter_nm: 0,
                ..Default::default()
            },
            Landmark {
                name: "vdd_rail".to_owned(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: 7600,
                ..Default::default()
            },
        ],
        ports: vec![
            InterfacePort {
                name: "y".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(rect_region(-100, 0, 100, 2000)),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "vdd".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_owned(),
                    region: MessageField::some(rect_region(-400, 0, -200, 2000)),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let authored = AuthoredInterface {
        landmarks: vec![
            AuthoredLandmark {
                name: "y_col".to_owned(),
                line: MessageField::some(AuthoredLine {
                    kind: Some(authored_line::Kind::Single(Box::new(AuthoredLineSource {
                        label: "`y_pin`".to_owned(),
                        kind: Some(authored_line_source::Kind::Segments(Box::new(
                            AuthoredSegments {
                                segments: vec![
                                    "y_pin/t_y_nmos-t_y_pmos".to_owned(),
                                    "y_pin/t_y_pmos-top".to_owned(),
                                ],
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
            AuthoredLandmark {
                name: "vdd_rail".to_owned(),
                line: MessageField::some(AuthoredLine {
                    kind: Some(authored_line::Kind::Single(Box::new(AuthoredLineSource {
                        label: "rail `vdd`".to_owned(),
                        kind: Some(authored_line_source::Kind::RailRow("vdd".to_owned())),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Real Ledare DrawingBindings has NO synthetic `kind == "landmark"` SourceHandle;
    // it carries run_contributions (with segment_handles) and site_backings.
    let bindings = DrawingBindings {
        format_version: 1,
        run_contributions: vec![
            RunContribution {
                contribution_id: "c:45".to_owned(),
                run_id: "y_pin/t_y_nmos-t_y_pmos".to_owned(),
                layer: "m3".to_owned(),
                net: "y".to_owned(),
                shape_index: 130,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
                segment_handles: vec![
                    "y_pin/t_y_nmos-t_y_pmos".to_owned(),
                    "y_pin/t_y_pmos-top".to_owned(),
                ],
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c:10".to_owned(),
                run_id: "vdd".to_owned(),
                layer: "m1".to_owned(),
                net: "vdd".to_owned(),
                shape_index: 79,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
                ..Default::default()
            },
        ],
        site_backings: vec![
            SiteBacking {
                port: "y".to_owned(),
                site_key: String::new(),
                shape_indices: vec![130],
                contribution_ids: vec!["c:45".to_owned()],
                ..Default::default()
            },
            SiteBacking {
                port: "vdd".to_owned(),
                site_key: String::new(),
                shape_indices: vec![111],
                contribution_ids: vec!["c:38".to_owned()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Without DrawingBindings, AuthoredInterface alone MUST NOT infer links.
    let no_bindings = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: Some(&authored),
        report: None,
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "inv",
        pdk_fallback: "demo",
    });
    assert!(no_bindings.landmarks[0].shared_sources.is_empty());

    // With real DrawingBindings + AuthoredInterface, `y_col` resolves `y` via
    // `y_pin` while `vdd_rail` (M1 tap rail, not backing M3 port `vdd`) stays empty.
    let with_bindings = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: Some(&bindings),
        authored_interface: Some(&authored),
        report: None,
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "inv",
        pdk_fallback: "demo",
    });
    let y_col = with_bindings
        .landmarks
        .iter()
        .find(|l| l.name == "y_col")
        .unwrap();
    assert_eq!(y_col.shared_sources.len(), 1);
    assert_eq!(y_col.shared_sources[0].port, "y");
    assert_eq!(y_col.shared_sources[0].site_key, "");
    assert_eq!(y_col.shared_sources[0].handle, "y_pin");
    assert_eq!(
        y_col.shared_sources[0].selection_key,
        SelectionIdentity::site("", "y", "")
    );
    let vdd_rail = with_bindings
        .landmarks
        .iter()
        .find(|l| l.name == "vdd_rail")
        .unwrap();
    assert!(vdd_rail.shared_sources.is_empty());
}

#[test]
fn root_site_attachments_bind_by_site_origin_and_exclude_unrelated_children() {
    // Models an abutted two-inverter buffer (`buf_adj_stick` pattern):
    // - `vss` exports ONLY `X1.vss` (unnamed site), while the report records
    //   parent attachments on BOTH `X1.vss` and `X2.vss`.
    // - `vdd` exports `left` (`X1.vdd`) and `right` (`X2.vdd`) meeting at a
    //   zero-width vertical mating seam `[0, 6120, 0, 6440]`, plus an optional
    //   own-metal `bus` on `m4` with no child origin.
    // - `clipped` exports only the left half of `X1.aux`, while `X1.aux` has an
    //   attachment strictly outside the clipped region.
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/buf_adj:buf_adj", "buf_adj", false)),
        outline: MessageField::some(rect(-2000, 0, 2000, 6600)),
        ports: vec![
            InterfacePort {
                name: "vss".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m1".to_owned(),
                    region: MessageField::some(rect_region(-2000, 0, 0, 320)),
                    origins: vec![SiteOrigin {
                        instance: "X1".to_owned(),
                        port: "vss".to_owned(),
                        site_key: String::new(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "vdd".to_owned(),
                sites: vec![
                    Site {
                        key: "left".to_owned(),
                        layer: "m1".to_owned(),
                        region: MessageField::some(rect_region(-2000, 6120, 0, 6440)),
                        origins: vec![SiteOrigin {
                            instance: "X1".to_owned(),
                            port: "vdd".to_owned(),
                            site_key: String::new(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    Site {
                        key: "right".to_owned(),
                        layer: "m1".to_owned(),
                        region: MessageField::some(rect_region(0, 6120, 2000, 6440)),
                        origins: vec![SiteOrigin {
                            instance: "X2".to_owned(),
                            port: "vdd".to_owned(),
                            site_key: String::new(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    Site {
                        key: "bus".to_owned(),
                        layer: "m4".to_owned(),
                        optional_site: true,
                        region: MessageField::some(rect_region(-2000, 5000, 2000, 5400)),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "clipped".to_owned(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m1".to_owned(),
                    region: MessageField::some(rect_region(-2000, 1000, -1000, 1400)),
                    origins: vec![SiteOrigin {
                        instance: "X1".to_owned(),
                        port: "aux".to_owned(),
                        site_key: String::new(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let report = InterfaceReport {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/buf_adj:buf_adj", "buf_adj", false)),
        checked: true,
        passed: true,
        entries: vec![
            InterfaceCheckEntry {
                key: "external_wiring:net:vss".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                ),
                port: "vss".to_owned(),
                attachment_events: vec![
                    AttachmentEvent {
                        instance: "X1".to_owned(),
                        port: "vss".to_owned(),
                        site_key: String::new(),
                        layer: "m1".to_owned(),
                        rect: MessageField::some(rect(-1400, 40, -1000, 280)),
                        cut_count: 2,
                        parent_net: "vss".to_owned(),
                        ..Default::default()
                    },
                    AttachmentEvent {
                        instance: "X2".to_owned(),
                        port: "vss".to_owned(),
                        site_key: String::new(),
                        layer: "m1".to_owned(),
                        rect: MessageField::some(rect(1000, 40, 1400, 280)),
                        cut_count: 2,
                        parent_net: "vss".to_owned(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:net:vdd".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                ),
                port: "vdd".to_owned(),
                attachment_events: vec![
                    AttachmentEvent {
                        instance: "X1".to_owned(),
                        port: "vdd".to_owned(),
                        site_key: String::new(),
                        layer: "m1".to_owned(),
                        rect: MessageField::some(rect(0, 6120, 0, 6440)),
                        cut_count: 0,
                        parent_net: "vdd".to_owned(),
                        ..Default::default()
                    },
                    AttachmentEvent {
                        instance: "X2".to_owned(),
                        port: "vdd".to_owned(),
                        site_key: String::new(),
                        layer: "m1".to_owned(),
                        rect: MessageField::some(rect(0, 6120, 0, 6440)),
                        cut_count: 0,
                        parent_net: "vdd".to_owned(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:net:clipped".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                ),
                port: "clipped".to_owned(),
                attachment_events: vec![AttachmentEvent {
                    instance: "X1".to_owned(),
                    port: "aux".to_owned(),
                    site_key: String::new(),
                    layer: "m1".to_owned(),
                    rect: MessageField::some(rect(-600, 1080, -300, 1320)),
                    cut_count: 1,
                    parent_net: "clipped".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let scene = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: None,
        authored_interface: None,
        report: Some(&report),
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "buf_adj",
        pdk_fallback: "sky130A",
    });

    // `vss` exports only `X1.vss`: must receive ONLY X1's attachment, never X2's.
    let vss_site = &scene.ports.iter().find(|p| p.name == "vss").unwrap().sites[0];
    assert_eq!(vss_site.attachments.len(), 1);
    assert_eq!(vss_site.attachments[0].instance, "X1");
    assert_eq!(
        vss_site.attachments[0].rect,
        [-1400.0, 40.0, -1000.0, 280.0]
    );

    // `vdd:left` and `vdd:right` bind their own child-origin mating seams; `vdd:bus`
    // (own metal, no child origin) receives no child attachments.
    let vdd_port = scene.ports.iter().find(|p| p.name == "vdd").unwrap();
    let vdd_left = vdd_port.sites.iter().find(|s| s.key == "left").unwrap();
    let vdd_right = vdd_port.sites.iter().find(|s| s.key == "right").unwrap();
    let vdd_bus = vdd_port.sites.iter().find(|s| s.key == "bus").unwrap();
    assert_eq!(vdd_left.attachments.len(), 1);
    assert_eq!(vdd_left.attachments[0].instance, "X1");
    assert_eq!(vdd_left.attachments[0].rect, [0.0, 6120.0, 0.0, 6440.0]);
    assert_eq!(vdd_right.attachments.len(), 1);
    assert_eq!(vdd_right.attachments[0].instance, "X2");
    assert_eq!(vdd_right.attachments[0].rect, [0.0, 6120.0, 0.0, 6440.0]);
    assert!(
        vdd_bus.attachments.is_empty(),
        "own-metal root site must not inherit child attachments"
    );

    // Clipped forwarded site excludes an attachment outside its exported geometry.
    let clipped_site = &scene
        .ports
        .iter()
        .find(|p| p.name == "clipped")
        .unwrap()
        .sites[0];
    assert!(
        clipped_site.attachments.is_empty(),
        "attachment outside clipped exported region must be excluded"
    );
}

#[test]
fn report_only_mode_does_not_fabricate_public_ports_or_sites_from_internal_or_child_entries() {
    // 1. Report containing an internal-net check (`mid`) alongside ordinary
    //    root wiring entries and a guarantee (like `buf_stick` report-only).
    let internal_report = InterfaceReport {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/buf:buf", "buf", false)),
        checked: true,
        passed: false,
        summary: "internal net check failed".to_owned(),
        entries: vec![
            InterfaceCheckEntry {
                key: "external_wiring:net:vdd".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                ),
                port: "vdd".to_owned(),
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:internal:mid".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                port: "mid".to_owned(),
                diagnostics: vec![InterfaceDiagnostic {
                    rule: "internal_net_connectivity".to_owned(),
                    message: "internal net `mid` has no single component".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "guarantee:line_at:rails_mid".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let internal_scene = build_interface_scene(&InterfaceBuildOptions {
        interface: None,
        drawing_bindings: None,
        authored_interface: None,
        report: Some(&internal_report),
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "buf",
        pdk_fallback: "sky130A",
    });
    assert!(internal_scene.declaration_only);
    assert!(!internal_scene.has_geometry);
    assert!(
        internal_scene.ports.is_empty(),
        "report-only mode must not turn internal net `mid` into a public port: {:?}",
        internal_scene.ports
    );
    assert!(internal_scene.port_groups.is_empty());
    assert_eq!(internal_scene.internal_checks.len(), 1);
    assert_eq!(internal_scene.internal_checks[0].net, "mid");
    assert_eq!(internal_scene.internal_checks[0].status, "violated");
    assert_eq!(internal_scene.guarantees.len(), 1);
    assert_eq!(
        internal_scene.guarantees[0].key,
        "guarantee:line_at:rails_mid"
    );
    assert_eq!(internal_scene.diagnostics.len(), 1);
    assert_eq!(
        internal_scene.diagnostics[0].rule,
        "internal_net_connectivity"
    );

    // 2. Unfed comparator report with child diagnostics (`child:...` and
    //    coverage diagnostics referencing child sites `right` and `left`).
    let child_report = InterfaceReport {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/cmp:cmp", "cmp", false)),
        checked: true,
        passed: false,
        summary: "child branches unfed".to_owned(),
        entries: vec![
            InterfaceCheckEntry {
                key: "child:XL".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                occurrence_path: "XL".to_owned(),
                port: "VDD".to_owned(),
                site_key: "right".to_owned(),
                diagnostics: vec![InterfaceDiagnostic {
                    rule: "child_interface".to_owned(),
                    message: "XL.VDD:right left unfed".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:coverage:VDD:0".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                occurrence_path: "XR".to_owned(),
                port: "VDD".to_owned(),
                site_key: "left".to_owned(),
                diagnostics: vec![InterfaceDiagnostic {
                    rule: "connect_coverage".to_owned(),
                    message: "XR.VDD:left left unfed".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let child_scene = build_interface_scene(&InterfaceBuildOptions {
        interface: None,
        drawing_bindings: None,
        authored_interface: None,
        report: Some(&child_report),
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "cmp",
        pdk_fallback: "sky130A",
    });
    assert!(child_scene.declaration_only);
    assert!(!child_scene.has_geometry);
    assert!(
        child_scene.ports.is_empty(),
        "report-only mode must not invent root VDD sites `right`/`left` from child diagnostics: {:?}",
        child_scene.ports
    );
    assert_eq!(child_scene.diagnostics.len(), 2);
    assert_eq!(child_scene.diagnostics[0].occurrence_path, "XL");
    assert_eq!(child_scene.diagnostics[0].port, "VDD");
    assert_eq!(child_scene.diagnostics[0].site_key, "right");
    assert_eq!(child_scene.diagnostics[1].occurrence_path, "XR");
    assert_eq!(child_scene.diagnostics[1].port, "VDD");
    assert_eq!(child_scene.diagnostics[1].site_key, "left");

    // End-to-end report-only render produces valid JSON with empty `ports` and
    // intact diagnostics.
    let report_bytes = child_report.encode_to_vec();
    let rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "cmp",
            pdk_name: "sky130A",
            interface_report: Some(&report_bytes),
            ..Default::default()
        },
        Path::new("cmp_report.binpb"),
        true,
        &layout_view::html::Options::default(),
    )
    .expect("report-only render succeeds");
    let data_json = layout_view::json::json(&rendered.scene, None, None);
    let parsed: serde_json::Value = serde_json::from_str(&data_json).expect("valid JSON");
    assert_eq!(parsed["interface"]["declarationOnly"], true);
    assert_eq!(parsed["interface"]["ports"].as_array().unwrap().len(), 0);
    assert_eq!(
        parsed["interface"]["diagnostics"].as_array().unwrap().len(),
        2
    );
}

// =============================================================================
// 9. A Child Drawn From Its Interface Draws Each Site Once
// =============================================================================

#[test]
fn child_drawn_from_its_interface_draws_each_site_once_beside_a_legacy_cell() {
    // Row `cells` places `XC`, whose interface is supplied, beside `XU`, whose
    // is not. `XC` has a vertical site on `m3` from its bottom edge to its top
    // (`a`), a horizontal one on `m4` from its left edge to its right
    // (`vdd.bus`), and a vertical one on `m3` over part of its height (`y`),
    // whose contact names no `device` (legacy `<row>.<inst>.<port>` naming).
    // Row `caps` is no row of cells; its contact names a device.
    let site = |key: &str, layer: &str, r: [i64; 4]| Site {
        key: key.to_owned(),
        layer: layer.to_owned(),
        region: MessageField::some(rect_region(r[0], r[1], r[2], r[3])),
        ..Default::default()
    };
    const A: [i64; 4] = [100, 0, 200, 1000];
    const BUS: [i64; 4] = [0, 400, 1000, 500];
    const Y: [i64; 4] = [800, 200, 900, 1000];
    const XU_A: [i64; 4] = [1300, 0, 1400, 1000];
    const CAP_A: [i64; 4] = [100, 1300, 300, 1700];
    let leaf = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/leaf:leaf", "leaf", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        ports: vec![
            InterfacePort {
                name: "a".to_owned(),
                single_unnamed_site: true,
                sites: vec![site("", "m3", A)],
                ..Default::default()
            },
            InterfacePort {
                name: "vdd".to_owned(),
                sites: vec![site("bus", "m4", BUS)],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_owned(),
                single_unnamed_site: true,
                sites: vec![site("", "m3", Y)],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut child_ifaces = BTreeMap::new();
    child_ifaces.insert("leaf".to_owned(), leaf);

    let mut bus_contact = pin_contact("cells.XC.vdd.bus", "XC", "vdd", "bus", "vdd", "m4", BUS);
    bus_contact.kind = EnumValue::from(contact::Kind::RAIL);
    let rows = Rows {
        rows: vec![
            Row {
                name: "cells".to_owned(),
                envelope: MessageField::some(rect(0, 0, 2200, 1000)),
                contacts: vec![
                    pin_contact("cells.XC.a", "XC", "a", "", "in", "m3", A),
                    bus_contact,
                    pin_contact("cells.XC.y", "", "", "", "out", "m3", Y),
                    pin_contact("cells.XU.a", "XU", "a", "", "in", "m3", XU_A),
                ],
                ..Default::default()
            },
            Row {
                name: "caps".to_owned(),
                envelope: MessageField::some(rect(0, 1200, 2200, 1800)),
                contacts: vec![pin_contact("caps.C1.a", "C1", "a", "", "in", "m3", CAP_A)],
                ..Default::default()
            },
        ],
        objects: vec![placed_rust_proto::ledare::rows::Object {
            name: "obj_cells".to_owned(),
            row: "cells".to_owned(),
            rect: MessageField::some(rect(0, 0, 2200, 1000)),
            cells: vec![
                placed_rust_proto::ledare::rows::RowCell {
                    instance: "XC".to_owned(),
                    rect: MessageField::some(rect(0, 0, 1000, 1000)),
                    ..Default::default()
                },
                placed_rust_proto::ledare::rows::RowCell {
                    instance: "XU".to_owned(),
                    rect: MessageField::some(rect(1200, 0, 2200, 1000)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let placement = |name: &str, cell: &str, x: i64| Placement {
        name: name.to_owned(),
        cell: cell.to_owned(),
        x,
        y: 0,
        ..Default::default()
    };
    let cells = Library {
        top: "top".to_owned(),
        cells: vec![Cell {
            name: "top".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                placements: vec![placement("XC", "leaf", 0), placement("XU", "legacy", 1200)],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let instance = |name: &str, module: &str, connections: &[(&str, &str)]| Instance {
        name: name.to_owned(),
        module: module.to_owned(),
        connections: connections
            .iter()
            .map(|(port, net)| Connection {
                port: (*port).to_owned(),
                net: (*net).to_owned(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_owned(),
        modules: vec![Module {
            name: "top".to_owned(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![
                    instance("XC", "leaf", &[("a", "in"), ("vdd", "vdd"), ("y", "out")]),
                    instance("XU", "legacy", &[("a", "in")]),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Instances(Box::new(Instances {
                    name: MessageField::some(Value {
                        value: Some(value::Value::Str("cells".to_owned())),
                        ..Default::default()
                    }),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let scene = build_scene(&Inputs {
        title: "child_sites_once",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: Some(&circuit),
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: Some(&child_ifaces),
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    let layer = |name: &str| *scene.palette.by_name.get(name).expect("layer in palette");
    let device = |name: &str| {
        scene
            .devices
            .iter()
            .position(|d| d.name == name)
            .expect("device in scene")
    };
    let as_f64 = |r: [i64; 4]| r.map(|v| v as f64);
    let pads = |layer_name: &str, r: [i64; 4]| -> Vec<&layout_view::scene::MorphRect> {
        scene
            .morph_rects
            .iter()
            .filter(|m| m.layer == layer(layer_name) && m.p == as_f64(r))
            .collect()
    };
    let xc = device("XC");
    assert_eq!(scene.child_boundaries.len(), 1, "only XC has an interface");
    let boundary = &scene.child_boundaries[0];
    assert_eq!(boundary.instance, "XC");

    // Each of XC's sites is one rectangle, XC's own, at the site's solved
    // Logical box: its contact adds no second one at the row's mapping.
    for (port, layer_name, r) in [("a", "m3", A), ("vdd", "m4", BUS), ("y", "m3", Y)] {
        let site_l_box = boundary
            .ports
            .iter()
            .find(|p| p.child_port == port)
            .expect("child port in scene")
            .sites[0]
            .l_box;
        let drawn = pads(layer_name, r);
        assert_eq!(
            drawn.len(),
            1,
            "XC.{port} drawn once, got {:?}",
            drawn.iter().map(|m| (m.l, m.device)).collect::<Vec<_>>()
        );
        assert_eq!(drawn[0].device, Some(xc), "XC.{port} is XC's");
        assert_eq!(
            drawn[0].l, site_l_box,
            "XC.{port} at its solved Logical box"
        );
    }
    let inside_xc = |p: [f64; 2]| p[0] >= 0.0 && p[0] <= 1000.0 && p[1] >= 0.0 && p[1] <= 1000.0;
    for m in &scene.morph_rects {
        let centre = [(m.p[0] + m.p[2]) * 0.5, (m.p[1] + m.p[3]) * 0.5];
        if inside_xc(centre) && [layer("m3"), layer("m4")].contains(&m.layer) {
            assert_eq!(m.device, Some(xc), "metal inside XC is XC's: {m:?}");
        }
    }
    let contact_labels: Vec<&layout_view::scene::LabelItem> = scene
        .labels
        .iter()
        .filter(|l| l.kind == "contact")
        .collect();
    assert!(
        contact_labels.iter().all(|l| !inside_xc(l.p)),
        "XC's contacts get no row contact label: {contact_labels:?}"
    );

    // XU has no interface: its box and its contact's pad and label stay.
    let xu = device("XU");
    assert!(
        scene.morph_rects.iter().any(|m| m.layer == layer("cell")
            && m.device == Some(xu)
            && m.p == [1200.0, 0.0, 2200.0, 1000.0]),
        "XU keeps its cell box"
    );
    assert_eq!(pads("m3", XU_A).len(), 1, "XU's contact keeps its pad");
    assert!(
        contact_labels
            .iter()
            .any(|l| l.text == "in" && l.p == [1350.0, 500.0]),
        "XU's contact keeps its label: {contact_labels:?}"
    );

    // A contact of a row that places no cells stays, though it names a device.
    assert_eq!(
        pads("m3", CAP_A).len(),
        1,
        "the caps row's contact keeps its pad"
    );
    assert!(
        contact_labels
            .iter()
            .any(|l| l.text == "in" && l.p == [200.0, 1500.0]),
        "the caps row's contact keeps its label: {contact_labels:?}"
    );
}

// =============================================================================
// Attachment cuts by layer, child interfaces by field, and site sources
// =============================================================================

/// A parent that places `instance` at its origin in row `r0`, wired by
/// `connections` (child port, parent net), drawn as `bindings` record it.
fn build_bound_child_scene(
    instance: &str,
    child_interfaces: &BTreeMap<String, PhysicalInterface>,
    bindings: &DrawingBindings,
    report: Option<&InterfaceReport>,
    connections: &[(&str, &str)],
) -> layout_view::scene::Scene {
    let rows = Rows {
        rows: vec![Row {
            name: "r0".to_owned(),
            envelope: MessageField::some(rect(0, 0, 2000, 3000)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_owned(),
        modules: vec![Module {
            name: "top".to_owned(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Instance {
                    name: instance.to_owned(),
                    connections: connections
                        .iter()
                        .map(|&(port, net)| Connection {
                            port: port.to_owned(),
                            net: net.to_owned(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    build_scene(&Inputs {
        title: "bound_child",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: None,
        rows_statements: None,
        circuit: Some(&circuit),
        cells: None,
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: Some(bindings),
        interface_report: report,
        child_interfaces: Some(child_interfaces),
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds")
}

/// A child interface of one port, `vdd`, whose unnamed site is a strip on
/// `layer`.
fn single_site_interface(top_cell: &str, layer: &str) -> PhysicalInterface {
    PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity(
            &format!("@@//blocks/{top_cell}:{top_cell}"),
            top_cell,
            false,
        )),
        outline: MessageField::some(rect(0, 0, 2000, 3000)),
        ports: vec![InterfacePort {
            name: "vdd".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: layer.to_owned(),
                region: MessageField::some(rect_region(200, 0, 600, 3000)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A parent via cut on `layer` and net `vdd`, in the run's contributions and
/// in the layers' ownership as a draw records each shape.
fn vdd_cut(layer: &str, shape_index: u32, r: [i64; 4]) -> (RunContribution, LayerOwnership) {
    (
        RunContribution {
            contribution_id: format!("c:{layer}"),
            run_id: "w_vdd".to_owned(),
            layer: layer.to_owned(),
            net: "vdd".to_owned(),
            rect: MessageField::some(rect(r[0], r[1], r[2], r[3])),
            shape_index,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT),
            ..Default::default()
        },
        LayerOwnership {
            layer: layer.to_owned(),
            net: "vdd".to_owned(),
            owner_id: "w_vdd".to_owned(),
            rect: MessageField::some(rect(r[0], r[1], r[2], r[3])),
            shape_index,
            is_via_cut: true,
            ..Default::default()
        },
    )
}

fn bindings_with_cuts(cuts: &[(&str, u32, [i64; 4])]) -> DrawingBindings {
    let (run_contributions, layer_ownership) = cuts
        .iter()
        .map(|&(layer, shape_index, r)| vdd_cut(layer, shape_index, r))
        .unzip();
    DrawingBindings {
        format_version: 1,
        instances: vec![PlacedInstanceBinding {
            instance: "X1".to_owned(),
            child_field: "inv".to_owned(),
            child_top_cell: "inv".to_owned(),
            ..Default::default()
        }],
        run_contributions,
        layer_ownership,
        ..Default::default()
    }
}

fn vdd_site(scene: &layout_view::scene::Scene) -> &layout_view::scene::ChildSiteItem {
    &scene.child_boundaries[0]
        .ports
        .iter()
        .find(|p| p.child_port == "vdd")
        .expect("the child's vdd port")
        .sites[0]
}

#[test]
fn cut_between_lower_layers_attaches_nothing_to_a_site_above_them() {
    // A `via1` cut of the site's net lies under the child's `m3` site. It
    // joins `m1` to `m2`, so nothing attaches to the site.
    let mut child_interfaces = BTreeMap::new();
    child_interfaces.insert("inv".to_owned(), single_site_interface("inv", "m3"));
    let bindings = bindings_with_cuts(&[("via1", 11, [320, 1100, 480, 1260])]);

    let scene =
        build_bound_child_scene("X1", &child_interfaces, &bindings, None, &[("vdd", "vdd")]);
    let site = vdd_site(&scene);
    assert_eq!(site.layer, "m3");
    assert!(
        site.attachments.is_empty(),
        "a via1 cut is no attachment on m3: {:?}",
        site.attachments
    );

    // The same cut does attach to a site on a layer that it joins.
    let mut on_m2 = BTreeMap::new();
    on_m2.insert("inv".to_owned(), single_site_interface("inv", "m2"));
    let scene = build_bound_child_scene("X1", &on_m2, &bindings, None, &[("vdd", "vdd")]);
    let site = vdd_site(&scene);
    assert_eq!(site.attachments.len(), 1);
    assert_eq!(site.attachments[0].kind, "via");
    assert_eq!(site.attachments[0].cut_count, 1);
    assert_eq!(site.attachments[0].cut_layers, ["via1"]);
}

#[test]
fn coincident_cuts_attach_only_the_one_that_lands_on_the_site_layer() {
    // A stacked via from `m1` to `m3` has a `via1` cut and a `via2` cut at the
    // same coordinates. Only `via2` lands on the `m3` site.
    const CUT: [i64; 4] = [320, 1100, 480, 1260];
    let mut child_interfaces = BTreeMap::new();
    child_interfaces.insert("inv".to_owned(), single_site_interface("inv", "m3"));
    let bindings = bindings_with_cuts(&[("via1", 11, CUT), ("via2", 12, CUT)]);
    let cut_f = [320.0, 1100.0, 480.0, 1260.0];

    // Drawn shapes alone.
    let scene =
        build_bound_child_scene("X1", &child_interfaces, &bindings, None, &[("vdd", "vdd")]);
    let site = vdd_site(&scene);
    assert_eq!(site.attachments.len(), 1);
    assert_eq!(site.attachments[0].cut_count, 1);
    assert_eq!(site.attachments[0].cut_rects, [cut_f]);
    assert_eq!(site.attachments[0].cut_layers, ["via2"]);

    // With the checker's report, whose count of one cut stands.
    let report = InterfaceReport {
        checked: true,
        passed: true,
        entries: vec![InterfaceCheckEntry {
            key: "external_wiring:net:vdd".to_owned(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
            status: EnumValue::from(
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
            ),
            port: "vdd".to_owned(),
            attachment_events: vec![AttachmentEvent {
                instance: "X1".to_owned(),
                port: "vdd".to_owned(),
                layer: "m3".to_owned(),
                rect: MessageField::some(rect(CUT[0], CUT[1], CUT[2], CUT[3])),
                cut_count: 1,
                parent_net: "vdd".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let scene = build_bound_child_scene(
        "X1",
        &child_interfaces,
        &bindings,
        Some(&report),
        &[("vdd", "vdd")],
    );
    let site = vdd_site(&scene);
    assert_eq!(site.attachments.len(), 1);
    assert_eq!(site.attachments[0].kind, "via");
    assert_eq!(
        site.attachments[0].cut_count, 1,
        "the report's count stands"
    );
    assert_eq!(site.attachments[0].cut_rects, [cut_f]);
    assert_eq!(site.attachments[0].cut_layers, ["via2"]);

    // Each cut rectangle's layer is serialized beside it.
    let json = layout_view::json::json(&scene, None, None);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    let att = &parsed["childBoundaries"][0]["ports"][0]["sites"][0]["attachments"][0];
    assert_eq!(att["cutCount"], 1);
    assert_eq!(att["cutLayers"], serde_json::json!(["via2"]));
    assert_eq!(att["cutRects"].as_array().unwrap().len(), 1);
}

#[test]
fn report_wire_join_takes_no_cuts_from_a_via_that_overlaps_it() {
    // The checker reports a same-layer join (no cuts) and, apart from it, a
    // landing of one `via2` cut. The join stays a wire touch, and the site's
    // cuts sum to the report's one.
    const CUT: [i64; 4] = [320, 1100, 480, 1260];
    let mut child_interfaces = BTreeMap::new();
    child_interfaces.insert("inv".to_owned(), single_site_interface("inv", "m3"));
    let bindings = bindings_with_cuts(&[("via2", 12, CUT)]);
    let event = |r: [i64; 4], cut_count: u32| AttachmentEvent {
        instance: "X1".to_owned(),
        port: "vdd".to_owned(),
        layer: "m3".to_owned(),
        rect: MessageField::some(rect(r[0], r[1], r[2], r[3])),
        cut_count,
        parent_net: "vdd".to_owned(),
        ..Default::default()
    };
    let report = InterfaceReport {
        checked: true,
        passed: true,
        entries: vec![InterfaceCheckEntry {
            key: "external_wiring:net:vdd".to_owned(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
            status: EnumValue::from(
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
            ),
            port: "vdd".to_owned(),
            attachment_events: vec![event([200, 1000, 600, 1400], 0), event(CUT, 1)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let scene = build_bound_child_scene(
        "X1",
        &child_interfaces,
        &bindings,
        Some(&report),
        &[("vdd", "vdd")],
    );
    let site = vdd_site(&scene);
    let summary: Vec<(&str, u32, usize)> = site
        .attachments
        .iter()
        .map(|a| (a.kind.as_str(), a.cut_count, a.cut_rects.len()))
        .collect();
    assert_eq!(summary, [("wire_touch", 0, 0), ("via", 1, 1)]);
}

#[test]
fn child_interface_resolves_by_bound_field_before_instance_name() {
    // Instance `x1` is bound to child field `buf`. Another child's field is
    // named `x1`, and its interface is not this instance's.
    let mut child_interfaces = BTreeMap::new();
    child_interfaces.insert("buf".to_owned(), single_site_interface("buf_cell", "m3"));
    child_interfaces.insert("x1".to_owned(), single_site_interface("other_cell", "m1"));
    let bindings = DrawingBindings {
        format_version: 1,
        instances: vec![PlacedInstanceBinding {
            instance: "x1".to_owned(),
            child_field: "buf".to_owned(),
            child_top_cell: "buf_cell".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };

    let scene =
        build_bound_child_scene("x1", &child_interfaces, &bindings, None, &[("vdd", "vdd")]);
    assert_eq!(scene.child_boundaries.len(), 1);
    let cb = &scene.child_boundaries[0];
    assert_eq!(cb.instance, "x1");
    assert_eq!(cb.top_cell, "buf_cell");
    assert_eq!(cb.target_label, "@@//blocks/buf_cell:buf_cell");
    assert_eq!(vdd_site(&scene).layer, "m3");

    // With no binding, the instance's own name still finds its interface.
    let unbound = DrawingBindings {
        format_version: 1,
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![Row {
            name: "r0".to_owned(),
            envelope: MessageField::some(rect(0, 0, 2000, 3000)),
            placed_instances: vec![placed_rust_proto::ledare::rows::PlacedInstance {
                instance: "x1".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };
    let scene = build_scene(&Inputs {
        title: "unbound_child",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: None,
        rows_statements: None,
        circuit: None,
        cells: None,
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: Some(&unbound),
        interface_report: None,
        child_interfaces: Some(&child_interfaces),
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");
    assert_eq!(scene.child_boundaries[0].top_cell, "other_cell");
}

#[test]
fn site_sources_resolve_by_port_and_site_handles() {
    // A draw records a site's authored span under `port:site`, or under the
    // bare port for its single unnamed site, and a forwarded port's under the
    // kind `forward`.
    let site = |key: &str, x0: i64| Site {
        key: key.to_owned(),
        layer: "m2".to_owned(),
        region: MessageField::some(rect_region(x0, 0, x0 + 200, 1000)),
        ..Default::default()
    };
    let iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/ota:ota", "ota", false)),
        outline: MessageField::some(rect(0, 0, 3000, 1000)),
        ports: vec![
            InterfacePort {
                name: "vdd".to_owned(),
                sites: vec![site("left", 0), site("right", 400)],
                ..Default::default()
            },
            InterfacePort {
                name: "inp".to_owned(),
                single_unnamed_site: true,
                sites: vec![site("", 800)],
                ..Default::default()
            },
            // A port whose name is another port's site key.
            InterfacePort {
                name: "left".to_owned(),
                single_unnamed_site: true,
                sites: vec![site("", 1200)],
                ..Default::default()
            },
            InterfacePort {
                name: "bias".to_owned(),
                single_unnamed_site: true,
                sites: vec![site("", 1600)],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let handle = |handle: &str, kind: &str, line: u32| SourceHandle {
        handle: handle.to_owned(),
        kind: kind.to_owned(),
        location: MessageField::some(SourceLocation {
            file: "ota.stk".to_owned(),
            line,
            ..Default::default()
        }),
        ..Default::default()
    };
    let bindings = DrawingBindings {
        format_version: 1,
        source_handles: vec![
            handle("vdd", "port", 10),
            handle("vdd:left", "site", 11),
            handle("inp", "port", 13),
            handle("inp", "site", 13),
            handle("left", "port", 14),
            handle("left", "site", 15),
            handle("bias", "forward", 16),
        ],
        ..Default::default()
    };
    let scene = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&iface),
        drawing_bindings: Some(&bindings),
        authored_interface: None,
        report: None,
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "ota",
        pdk_fallback: "demo",
    });
    let port = |name: &str| scene.ports.iter().find(|p| p.name == name).unwrap();
    let site_source = |name: &str, key: &str| {
        port(name)
            .sites
            .iter()
            .find(|s| s.key == key)
            .unwrap()
            .inspector
            .source
            .as_str()
    };
    assert_eq!(site_source("vdd", "left"), "ota.stk:11");
    assert_eq!(site_source("inp", ""), "ota.stk:13");
    assert_eq!(site_source("left", ""), "ota.stk:15");
    // `vdd:right` has no span of its own, and takes none from port `left`.
    assert_eq!(site_source("vdd", "right"), "");
    assert_eq!(port("vdd").inspector.source, "ota.stk:10");
    assert_eq!(port("bias").inspector.source, "ota.stk:16");
}

// =============================================================================
// A checked report's attachments, a join beside a via, and a site's two ends
// =============================================================================

/// A parent via pad on `layer` and net `vdd`, as [`vdd_cut`] records a cut.
fn vdd_pad(layer: &str, shape_index: u32, r: [i64; 4]) -> (RunContribution, LayerOwnership) {
    let (mut contribution, mut ownership) = vdd_cut(layer, shape_index, r);
    contribution.kind = EnumValue::from(ContributionKind::CONTRIBUTION_VIA_PAD);
    ownership.is_via_cut = false;
    ownership.is_via_pad = true;
    (contribution, ownership)
}

/// An attachment event of the report on the unnamed `m3` site of `X1.vdd`.
fn vdd_event(r: [i64; 4], cut_count: u32) -> AttachmentEvent {
    AttachmentEvent {
        instance: "X1".to_owned(),
        port: "vdd".to_owned(),
        layer: "m3".to_owned(),
        rect: MessageField::some(rect(r[0], r[1], r[2], r[3])),
        cut_count,
        parent_net: "vdd".to_owned(),
        ..Default::default()
    }
}

#[test]
fn checked_report_that_rejects_a_landing_attaches_nothing_to_its_site() {
    // A `via2` cut of the site's net straddles the right edge of the child's
    // `m3` site (x 200..600). The checker rejects the landing, so its report
    // holds a `via_landing` violation and no attachment event for the site.
    const CUT: [i64; 4] = [520, 1100, 680, 1260];
    let mut child_interfaces = BTreeMap::new();
    child_interfaces.insert("inv".to_owned(), single_site_interface("inv", "m3"));
    let bindings = bindings_with_cuts(&[("via2", 12, CUT)]);
    let report = |checked: bool| InterfaceReport {
        checked,
        passed: false,
        entries: vec![
            InterfaceCheckEntry {
                key: "external_wiring:via_landing:vdd:m3:w_vdd".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                occurrence_path: "X1".to_owned(),
                port: "vdd".to_owned(),
                diagnostics: vec![InterfaceDiagnostic {
                    message: "parent via `w_vdd` on `m3` (net `vdd`) overlaps child site \
                              `X1.vdd` but its required pads or cut enclosures do not lie \
                              wholly within that site's exact region"
                        .to_owned(),
                    rule: "via_landing".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // The net's own entry lists every attachment that the checker
            // accepted on it: none.
            InterfaceCheckEntry {
                key: "external_wiring:internal:vdd".to_owned(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                port: "vdd".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let checked = report(true);
    let scene = build_bound_child_scene(
        "X1",
        &child_interfaces,
        &bindings,
        Some(&checked),
        &[("vdd", "vdd")],
    );
    let site = vdd_site(&scene);
    assert!(
        site.attachments.is_empty(),
        "the checker accepted no attachment on the site: {:?}",
        site.attachments
    );
    assert_eq!(site.status, "violated");
    let json = layout_view::json::json(&scene, None, None);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        parsed["childBoundaries"][0]["ports"][0]["sites"][0]["attachments"],
        serde_json::json!([])
    );

    // Without a checked report, the drawn shapes are all that there is to go
    // by, and the overlapping cut is inferred as before: with no report, and
    // with the report of an unchecked projection.
    let unchecked = report(false);
    for report in [None, Some(&unchecked)] {
        let scene = build_bound_child_scene(
            "X1",
            &child_interfaces,
            &bindings,
            report,
            &[("vdd", "vdd")],
        );
        let site = vdd_site(&scene);
        assert_eq!(
            site.attachments.len(),
            1,
            "inferred without a checked report (report: {})",
            report.is_some()
        );
        assert_eq!(site.attachments[0].kind, "via");
        assert_eq!(site.attachments[0].cut_count, 1);
        assert_eq!(site.attachments[0].cut_layers, ["via2"]);
    }
}

#[test]
fn report_join_beside_a_via_takes_neither_its_pad_nor_its_cut() {
    // The checker reports a same-layer join (a wire touch or a mating seam,
    // no cuts) and a landing of one `via2` cut whose `m3` pad overlaps the
    // join. The join keeps its own rectangle and takes neither the pad nor
    // the cut, which are the landing's alone.
    const JOIN: [i64; 4] = [200, 1200, 600, 1400];
    const PAD: [i64; 4] = [280, 1060, 520, 1300];
    const CUT: [i64; 4] = [320, 1100, 480, 1260];
    let mut child_interfaces = BTreeMap::new();
    child_interfaces.insert("inv".to_owned(), single_site_interface("inv", "m3"));
    let mut bindings = bindings_with_cuts(&[("via2", 12, CUT)]);
    let (pad_contribution, pad_ownership) = vdd_pad("m3", 13, PAD);
    bindings.run_contributions.push(pad_contribution);
    bindings.layer_ownership.push(pad_ownership);
    let report = InterfaceReport {
        checked: true,
        passed: true,
        entries: vec![InterfaceCheckEntry {
            key: "external_wiring:net:vdd".to_owned(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
            status: EnumValue::from(
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
            ),
            port: "vdd".to_owned(),
            attachment_events: vec![vdd_event(JOIN, 0), vdd_event(PAD, 1)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let scene = build_bound_child_scene(
        "X1",
        &child_interfaces,
        &bindings,
        Some(&report),
        &[("vdd", "vdd")],
    );
    let site = vdd_site(&scene);
    assert_eq!(site.attachments.len(), 2, "{:?}", site.attachments);
    let pad_f = [280.0, 1060.0, 520.0, 1300.0];
    let cut_f = [320.0, 1100.0, 480.0, 1260.0];

    let join = &site.attachments[0];
    assert_eq!(join.kind, "wire_touch");
    assert_eq!(join.cut_count, 0);
    assert_eq!(join.p_rect, [200.0, 1200.0, 600.0, 1400.0]);
    assert!(join.pad_rects.is_empty(), "{:?}", join.pad_rects);
    assert!(join.cut_rects.is_empty(), "{:?}", join.cut_rects);
    assert!(join.cut_layers.is_empty(), "{:?}", join.cut_layers);

    let landing = &site.attachments[1];
    assert_eq!(landing.kind, "via");
    assert_eq!(landing.cut_count, 1);
    assert_eq!(landing.p_rect, pad_f);
    assert_eq!(landing.pad_rects, [pad_f]);
    assert_eq!(landing.cut_rects, [cut_f]);
    assert_eq!(landing.cut_layers, ["via2"]);

    // The pad is serialized once, on the landing.
    let json = layout_view::json::json(&scene, None, None);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    let atts = &parsed["childBoundaries"][0]["ports"][0]["sites"][0]["attachments"];
    assert_eq!(atts[0]["padRects"], serde_json::json!([]));
    assert_eq!(atts[0]["cutRects"], serde_json::json!([]));
    assert_eq!(atts[1]["padRects"].as_array().unwrap().len(), 1);
}

/// A parent of child X1, whose `vss` rail site on m1 spans the child and is
/// continuable at both ends, as a row of cells' rail is. X1 stands at
/// `[1000, 2000]`, and the rail's row contact is `r0.X1.vss`. `stops` are the
/// nodes of the rail's wire, left to right, each drawn at its `x` on the
/// rail's line, and `wires` are the wire's drawn pieces by their owners.
fn build_rail_child_scene(
    graph: Graph,
    stops: &[(&str, i64)],
    wires: &[(&str, [i64; 4])],
) -> layout_view::scene::Scene {
    let x1_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/leaf:leaf", "leaf", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        ports: vec![InterfacePort {
            name: "vss".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m1".to_owned(),
                region: MessageField::some(rect_region(0, 400, 1000, 600)),
                designated: MessageField::some(DesignatedConductor {
                    orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    x0: 0,
                    y0: 400,
                    x1: 1000,
                    y1: 600,
                    mating_ends: vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::LEFT),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::RIGHT),
                            continuable: true,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut children = BTreeMap::new();
    children.insert("X1".to_owned(), x1_iface);
    let placements = vec![Placement {
        name: "X1".to_owned(),
        cell: "leaf".to_owned(),
        x: 1000,
        y: 0,
        ..Default::default()
    }];
    let rows = vec![Row {
        name: "r0".to_owned(),
        envelope: MessageField::some(rect(1000, 0, 2000, 1000)),
        contacts: vec![pin_contact(
            "r0.X1.vss",
            "X1",
            "vss",
            "",
            "vss",
            "m1",
            [1000, 400, 2000, 600],
        )],
        ..Default::default()
    }];
    let frames = vec![FrameIndex {
        label: "core".to_owned(),
        tracks: vec![TrackIndex {
            label: "t_vss".to_owned(),
            wires: vec![WireIndex {
                name: "t_vss.vss".to_owned(),
                net: "vss".to_owned(),
                layer: "m1".to_owned(),
                stops: stops.iter().map(|&(name, _)| name.to_owned()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }];
    let drawn = Drawn {
        points: stops
            .iter()
            .map(|&(name, x)| DrawnPoint {
                name: name.to_owned(),
                x,
                y: 500,
                ..Default::default()
            })
            .collect(),
        shapes: wires
            .iter()
            .map(|&(owner, r)| Owned {
                owner: owner.to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m1".to_owned(),
                    net: "vss".to_owned(),
                    rect: MessageField::some(rect(r[0], r[1], r[2], r[3])),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let circuit_instances = vec![Instance {
        name: "X1".to_owned(),
        module: "leaf".to_owned(),
        connections: vec![Connection {
            port: "vss".to_owned(),
            net: "vss".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    }];

    build_parent_with_children(
        children,
        placements,
        rows,
        graph,
        frames,
        Some(drawn),
        circuit_instances,
        None,
        None,
        None,
    )
}

const LEFT_END: &str = "run/r0.X1.vss.left_end";
const RIGHT_END: &str = "run/r0.X1.vss.right_end";

#[test]
fn site_continued_at_both_ends_traces_each_end_from_its_own_pin() {
    // The rail's run has a pin at each end, of one source, and each asks for
    // a continuation: the left end's route runs left to via `v_left`, where
    // the run ends, and the right end's runs right to via `v_right`.
    let graph = Graph {
        nodes: vec![
            via_node("v_left", "m1", "m2"),
            via_node("v_right", "m1", "m2"),
            continuing_pin_node(LEFT_END, "r0.X1.vss"),
            continuing_pin_node(RIGHT_END, "r0.X1.vss"),
        ],
        segments: vec![
            seg(
                "run/left_end-v_left",
                LEFT_END,
                "v_left",
                "m1",
                segment::Direction::LEFT,
            ),
            seg(
                "run/right_end-v_right",
                RIGHT_END,
                "v_right",
                "m1",
                segment::Direction::RIGHT,
            ),
        ],
        ..Default::default()
    };
    let scene = build_rail_child_scene(
        graph,
        &[
            ("v_left", 200),
            (LEFT_END, 1000),
            (RIGHT_END, 2000),
            ("v_right", 2800),
        ],
        &[
            ("run/left_end-v_left", [200, 400, 1000, 600]),
            ("run/right_end-v_right", [2000, 400, 2800, 600]),
        ],
    );
    let cb = &scene.child_boundaries[0];
    let route = |side: &str| {
        cb.continued_routes
            .iter()
            .find(|c| c.child_port == "vss" && c.side == side)
            .unwrap_or_else(|| panic!("the {side} end's continued route"))
    };
    assert_eq!(cb.continued_routes.len(), 2, "{:?}", cb.continued_routes);

    let left = route("left");
    assert_eq!(left.stopping_terminal, "via `v_left`");
    assert_eq!(left.pieces.len(), 1);
    assert_eq!(left.pieces[0].segment_name, "run/left_end-v_left");
    assert_eq!(left.pieces[0].p_rect, [200.0, 400.0, 1000.0, 600.0]);

    let right = route("right");
    assert_eq!(right.stopping_terminal, "via `v_right`");
    assert_eq!(right.pieces.len(), 1);
    assert_eq!(right.pieces[0].segment_name, "run/right_end-v_right");
    assert_eq!(right.pieces[0].p_rect, [2000.0, 400.0, 2800.0, 600.0]);

    // Each end's piece has its own Logical rectangle, on its own side.
    let (l, r) = (left.pieces[0].l_rect, right.pieces[0].l_rect);
    for rect in [l, r] {
        assert!(
            rect[2] > rect[0] && rect[3] > rect[1],
            "a continued piece has a Logical rectangle: {rect:?}"
        );
    }
    assert!(
        l[2] <= r[0],
        "the left end's piece stands left of the right end's: {l:?} and {r:?}"
    );

    // Both ends are in the parent's use.
    let ends = &cb.ports[0].sites[0]
        .designated
        .as_ref()
        .expect("the designated strip")
        .mating_ends;
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|e| e.continuable && e.used_by_parent));
}

#[test]
fn wire_that_leaves_a_site_without_asking_continues_nothing() {
    // The same wires leave both ends of the rail, drawn as wide as the rail
    // and in line with it, but neither pin asks for a continuation
    // (`Pin.continues`) and neither segment continues a rail
    // (`Segment.continues`): the lowering continues nothing, so no route is
    // a continued one.
    let graph = Graph {
        nodes: vec![
            via_node("v_left", "m1", "m2"),
            via_node("v_right", "m1", "m2"),
            pin_node(LEFT_END, "r0.X1.vss"),
            pin_node(RIGHT_END, "r0.X1.vss"),
        ],
        segments: vec![
            seg(
                "run/left_end-v_left",
                LEFT_END,
                "v_left",
                "m1",
                segment::Direction::LEFT,
            ),
            seg(
                "run/right_end-v_right",
                RIGHT_END,
                "v_right",
                "m1",
                segment::Direction::RIGHT,
            ),
        ],
        ..Default::default()
    };
    let scene = build_rail_child_scene(
        graph,
        &[
            ("v_left", 200),
            (LEFT_END, 1000),
            (RIGHT_END, 2000),
            ("v_right", 2800),
        ],
        &[
            ("run/left_end-v_left", [200, 400, 1000, 600]),
            ("run/right_end-v_right", [2000, 400, 2800, 600]),
        ],
    );
    let cb = &scene.child_boundaries[0];
    assert_eq!(cb.continued_routes, Vec::new());

    // The ends are still the parent's to use: its wires stand on them.
    let ends = &cb.ports[0].sites[0]
        .designated
        .as_ref()
        .expect("the designated strip")
        .mating_ends;
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|e| e.continuable && e.used_by_parent));

    let json = layout_view::json::json(&scene, None, None);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        parsed["childBoundaries"][0]["continuedRoutes"],
        serde_json::json!([])
    );
}

#[test]
fn continued_route_runs_past_a_via_to_where_the_lowering_stops_it() {
    // Each end's route passes a via on its way to the cell's edge, as the
    // comparator's ground run passes its columns' vias. The right end's pin
    // asks for its continuation (`Pin.continues`), which runs straight on
    // m1 past via `v_right` to the boundary. The left end's is a rail's
    // (`Segment.continues`): each of its pieces is marked, the second from
    // the end of the first, past via `v_left`. A turn up from `v_right` on
    // m2 is no part of the route.
    let graph = Graph {
        nodes: vec![
            boundary_node("run.left", "m1", boundary::Side::LEFT),
            via_node("v_left", "m1", "m2"),
            pin_node(LEFT_END, "r0.X1.vss"),
            continuing_pin_node(RIGHT_END, "r0.X1.vss"),
            via_node("v_right", "m1", "m2"),
            boundary_node("run.right", "m1", boundary::Side::RIGHT),
            via_node("v_up", "m2", "m3"),
        ],
        segments: vec![
            continuing_seg(
                "run/left_end-v_left",
                LEFT_END,
                "v_left",
                "m1",
                segment::Direction::LEFT,
            ),
            continuing_seg(
                "run/v_left-left",
                "v_left",
                "run.left",
                "m1",
                segment::Direction::LEFT,
            ),
            seg(
                "run/right_end-v_right",
                RIGHT_END,
                "v_right",
                "m1",
                segment::Direction::RIGHT,
            ),
            seg(
                "run/v_right-right",
                "v_right",
                "run.right",
                "m1",
                segment::Direction::RIGHT,
            ),
            seg(
                "col/v_right-v_up",
                "v_right",
                "v_up",
                "m2",
                segment::Direction::UP,
            ),
        ],
        ..Default::default()
    };
    let scene = build_rail_child_scene(
        graph,
        &[
            ("run.left", 0),
            ("v_left", 400),
            (LEFT_END, 1000),
            (RIGHT_END, 2000),
            ("v_right", 2600),
            ("run.right", 3000),
        ],
        &[
            ("run/left_end-v_left", [400, 400, 1000, 600]),
            ("run/v_left-left", [0, 400, 400, 600]),
            ("run/right_end-v_right", [2000, 400, 2600, 600]),
            ("run/v_right-right", [2600, 400, 3000, 600]),
        ],
    );
    let cb = &scene.child_boundaries[0];
    assert_eq!(cb.continued_routes.len(), 2, "{:?}", cb.continued_routes);
    let route = |side: &str| {
        cb.continued_routes
            .iter()
            .find(|c| c.side == side)
            .unwrap_or_else(|| panic!("the {side} end's continued route"))
    };
    let pieces = |side: &str| -> Vec<(&str, [f64; 4])> {
        route(side)
            .pieces
            .iter()
            .map(|p| (p.segment_name.as_str(), p.p_rect))
            .collect()
    };

    assert_eq!(route("right").stopping_terminal, "boundary `run.right`");
    assert_eq!(
        pieces("right"),
        [
            ("run/right_end-v_right", [2000.0, 400.0, 2600.0, 600.0]),
            ("run/v_right-right", [2600.0, 400.0, 3000.0, 600.0]),
        ]
    );
    assert_eq!(route("left").stopping_terminal, "boundary `run.left`");
    assert_eq!(
        pieces("left"),
        [
            ("run/left_end-v_left", [400.0, 400.0, 1000.0, 600.0]),
            ("run/v_left-left", [0.0, 400.0, 400.0, 600.0]),
        ]
    );
}

#[test]
fn rail_continuation_ends_where_its_marked_segments_do() {
    // A rail's continuation (`Segment.continues`) runs through the segments
    // that are marked so. The piece past via `v_left` is not, so the route
    // ends at the via, though the wire runs on in line with it.
    let graph = Graph {
        nodes: vec![
            boundary_node("run.left", "m1", boundary::Side::LEFT),
            via_node("v_left", "m1", "m2"),
            pin_node(LEFT_END, "r0.X1.vss"),
        ],
        segments: vec![
            continuing_seg(
                "run/left_end-v_left",
                LEFT_END,
                "v_left",
                "m1",
                segment::Direction::LEFT,
            ),
            seg(
                "run/v_left-left",
                "v_left",
                "run.left",
                "m1",
                segment::Direction::LEFT,
            ),
        ],
        ..Default::default()
    };
    let scene = build_rail_child_scene(
        graph,
        &[("run.left", 0), ("v_left", 400), (LEFT_END, 1000)],
        &[
            ("run/left_end-v_left", [400, 400, 1000, 600]),
            ("run/v_left-left", [0, 400, 400, 600]),
        ],
    );
    let cb = &scene.child_boundaries[0];
    assert_eq!(cb.continued_routes.len(), 1, "{:?}", cb.continued_routes);
    let left = &cb.continued_routes[0];
    assert_eq!(left.side, "left");
    assert_eq!(left.stopping_terminal, "via `v_left`");
    assert_eq!(left.pieces.len(), 1);
    assert_eq!(left.pieces[0].segment_name, "run/left_end-v_left");
}

/// A parent of comparator XC, whose outputs it swaps: the parent's net
/// `outp` is XC's port `outn`, and its `outn` is XC's `outp`. `entry` is the
/// one entry of the parent's checked report.
fn build_swapped_pair_scene(entry: InterfaceCheckEntry) -> layout_view::scene::Scene {
    let output = |name: &str, x0: i64| InterfacePort {
        name: name.to_owned(),
        single_unnamed_site: true,
        sites: vec![Site {
            key: String::new(),
            layer: "m2".to_owned(),
            region: MessageField::some(rect_region(x0, 800, x0 + 200, 1000)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let cmp_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/cmp:cmp", "cmp", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        ports: vec![output("outp", 100), output("outn", 700)],
        ..Default::default()
    };
    let mut children = BTreeMap::new();
    children.insert("XC".to_owned(), cmp_iface);
    let connection = |port: &str, net: &str| Connection {
        port: port.to_owned(),
        net: net.to_owned(),
        ..Default::default()
    };
    build_parent_with_children(
        children,
        vec![Placement {
            name: "XC".to_owned(),
            cell: "cmp".to_owned(),
            x: 0,
            y: 0,
            ..Default::default()
        }],
        vec![Row {
            name: "r0".to_owned(),
            envelope: MessageField::some(rect(0, 0, 1000, 1000)),
            ..Default::default()
        }],
        Graph::default(),
        vec![FrameIndex {
            label: "core".to_owned(),
            ..Default::default()
        }],
        None,
        vec![Instance {
            name: "XC".to_owned(),
            module: "cmp".to_owned(),
            connections: vec![connection("outn", "outp"), connection("outp", "outn")],
            ..Default::default()
        }],
        None,
        None,
        Some(InterfaceReport {
            checked: true,
            passed: false,
            entries: vec![entry],
            ..Default::default()
        }),
    )
}

#[test]
fn failure_on_a_parent_net_marks_the_child_port_bound_to_it_not_the_one_named_like_it() {
    // The wiring check's entries of one internal choice name the parent's
    // net in `port` and the choice's child in `occurrence_path`. A failure
    // on the parent's `outp` is XC.outn's, which the parent binds to it, and
    // never XC.outp's, which only carries the net's name.
    let violated = |key: &str, rule: &str| InterfaceCheckEntry {
        key: key.to_owned(),
        kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
        status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        occurrence_path: "XC".to_owned(),
        port: "outp".to_owned(),
        diagnostics: vec![InterfaceDiagnostic {
            rule: rule.to_owned(),
            message: "XC.outn requires connection: unfed".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let declared = |entry: InterfaceCheckEntry| InterfaceCheckEntry {
        required_declaration: "XC.outn requires connection".to_owned(),
        counterexample: MessageField::some(Counterexample {
            description: "XC.outn requires connection: unfed".to_owned(),
            unfed_branches: vec!["XC.outn".to_owned()],
            ..Default::default()
        }),
        ..entry
    };
    let cases = [
        // An exported net's choice that no public choice covers.
        (
            "coverage",
            declared(violated(
                "external_wiring:coverage:outp:0",
                "connect_coverage",
            )),
        ),
        // An internal net's choice that the main component does not reach.
        (
            "internal choice",
            declared(violated(
                "external_wiring:internal_choice:outp:0",
                "internal_net_connectivity",
            )),
        ),
        // The same without the choice's declaration or its unfed branches,
        // which leaves the net alone to tell the port.
        (
            "coverage by its net alone",
            violated("external_wiring:coverage:outp:0", "connect_coverage"),
        ),
    ];
    for (case, entry) in cases {
        let scene = build_swapped_pair_scene(entry);
        let cb = &scene.child_boundaries[0];
        assert_eq!(cb.instance, "XC", "{case}");
        let port = |name: &str| {
            cb.ports
                .iter()
                .find(|p| p.child_port == name)
                .unwrap_or_else(|| panic!("{case}: XC.{name}"))
        };

        let outn = port("outn");
        assert_eq!(outn.parent_net, "outp", "{case}");
        assert_eq!(outn.obligation_status, "violated", "{case}");
        assert_eq!(outn.sites[0].status, "violated", "{case}");
        assert_eq!(outn.policy_rows.len(), 1, "{case}");
        assert_eq!(outn.policy_rows[0].status, "violated", "{case}");

        let outp = port("outp");
        assert_eq!(outp.parent_net, "outn", "{case}");
        assert_eq!(outp.obligation_status, "satisfied_locally", "{case}");
        assert_eq!(outp.sites[0].status, "satisfied_locally", "{case}");
        assert_eq!(outp.policy_rows.len(), 1, "{case}");
        assert_eq!(outp.policy_rows[0].status, "satisfied_locally", "{case}");
        assert_eq!(outp.policy_rows[0].counterexample, None, "{case}");
    }
}

#[test]
fn entry_at_a_child_port_is_that_port_s_whatever_net_carries_its_name() {
    // A rejected landing names the child's own port in `port`: one on
    // XC.outp is XC.outp's, though the parent's net `outp` is XC.outn's.
    let scene = build_swapped_pair_scene(InterfaceCheckEntry {
        key: "external_wiring:via_landing:outn:m2:w_out".to_owned(),
        kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE),
        status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        occurrence_path: "XC".to_owned(),
        port: "outp".to_owned(),
        diagnostics: vec![InterfaceDiagnostic {
            rule: "via_landing".to_owned(),
            message: "a via lands partly on XC.outp".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let cb = &scene.child_boundaries[0];
    let status = |name: &str| {
        cb.ports
            .iter()
            .find(|p| p.child_port == name)
            .unwrap_or_else(|| panic!("XC.{name}"))
            .obligation_status
            .as_str()
    };
    assert_eq!(status("outp"), "violated");
    assert_eq!(status("outn"), "satisfied_locally");
}

#[test]
fn child_local_occurrence_entry_does_not_taint_same_named_parent_port() {
    let parent_iface = PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        identity: MessageField::some(identity("@@//blocks/top:top", "top", false)),
        outline: MessageField::some(rect(0, 0, 1000, 1000)),
        ports: vec![InterfacePort {
            name: "outp".to_owned(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_owned(),
                region: MessageField::some(rect_region(100, 0, 300, 1000)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let report = InterfaceReport {
        checked: true,
        passed: false,
        entries: vec![InterfaceCheckEntry {
            key: "external_wiring:via_landing:outn:m2:w_out".to_owned(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            occurrence_path: "XC".to_owned(),
            port: "outp".to_owned(),
            diagnostics: vec![InterfaceDiagnostic {
                rule: "via_landing".to_owned(),
                message: "a via lands partly on XC.outp".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let item = build_interface_scene(&InterfaceBuildOptions {
        interface: Some(&parent_iface),
        drawing_bindings: None,
        authored_interface: None,
        report: Some(&report),
        occurrence_path: "",
        is_private_subcell: false,
        enclosing_wiring_check: None,
        title_fallback: "top",
        pdk_fallback: "demo",
    });
    assert_eq!(item.ports.len(), 1);
    assert_eq!(item.ports[0].name, "outp");
    assert_ne!(
        item.ports[0].status, "violated",
        "child-local XC.outp via_landing must not mark parent port outp violated"
    );
    assert!(
        item.ports[0].unfed_internal_branches.is_empty(),
        "child-local XC.outp via_landing must not populate parent port outp unfed branches"
    );
}
