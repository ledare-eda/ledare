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
    AuthoredChildLandmark, AuthoredInterface, AuthoredLine, AuthoredLineAt, AuthoredLineSource,
    Expanded, FrameIndex, TrackIndex, WireIndex, authored_line, authored_line_source,
};
use graph_rust_proto::ledare::routing::{
    Correspondence, Graph, Node, Pair, Pin, Segment, Via, correspondence, node, segment,
};
use layout_view::scene::{
    ChildBoundaryScene, Inputs, InterfaceBuildOptions, InterfaceScene, SelectionIdentity,
    build as build_scene, build_interface_scene, hit_test_loops, hit_test_site,
};
use lowering_rust_proto::ledare::lowering::{Drawn, DrawnPoint, Owned};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, AttachmentEvent, Axis, CanonicalRegion, ChildRequirementOrigin,
    ComponentPath, ConnectForm, ConnectRequirement, ContributionKind, Counterexample,
    DesignatedConductor, DrawingBindings, Guarantee, InterfaceCheckEntry, InterfaceCheckEntryKind,
    InterfaceCheckStatus, InterfaceDiagnostic, InterfaceIdentity, InterfacePort, InterfaceReport,
    Landmark, MatingEnd, MeasuredWitness, PhysicalInterface, PortGroup, PublishedPositionGuarantee,
    RegionSlab, Requirement, RequirementOrigin, RunContribution, Site, SiteBacking, SiteOrigin,
    SourceHandle, SourceLocation, WholeForwardRequirement, YInterval, guarantee, requirement,
    requirement_origin,
};
use placed_rust_proto::ledare::rows::{Contact, Row, Rows, contact};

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
            pin_node("p_out", "r0.X1.out_p"),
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

    // Summary lists Interface before Logical, Proportional, Mask.
    let summary_text = layout_view::summary::render(&scene, false);
    assert!(summary_text.contains("Modes: Interface, Logical, Proportional"));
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
    assert!(
        rendered
            .summary
            .contains("Modes: Interface, Logical, Proportional")
    );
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
