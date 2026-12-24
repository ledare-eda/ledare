// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for `physical_interface_tool`'s separate `emit` and `validate` gates:
//! policy-only changes on identical cells, parent-only wire edits reusing child
//! contracts, producer-generated `ExpectedInterfaceIdentity` files, post-emit
//! mutation detection (`candidate_digest`), per-PDK rules digest verification,
//! `SchematicBindings.instances` cross-checking, authored outline/port/group
//! verification, invalid-region inspection output, distinct child variants with
//! identical drawings, cross-repo canonical labels, external-GDS rejection, and
//! unconditional refusal of unchecked legacy projections at publication.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    Cell, ExternalGds, Geometry, Library, Pin, Placement, Rect as ProtoRect, Shape, cell,
};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, Port as CircuitPort, device,
    module, port,
};
use declarations_rust_proto::ledare::procedural::{
    InstanceBinding, OpenPort, PortBinding, SchematicBindings,
};
use geometry::Rect;
use physical_interface::{
    FORMAT_VERSION, Region, SEMANTICS_VERSION, canonical_bytes, expected_identity_of,
    interface_digest, proto_rect, sha256_hex,
};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, Axis, CanonicalRegion, ConnectForm, ConnectRequirement, DesignatedConductor,
    Guarantee, InterfaceCheckStatus, InterfaceIdentity, InterfacePin, InterfacePort,
    InterfaceReport, Landmark, MatingEnd, MatingOfferGuarantee, PhysicalInterface, PortGroup,
    PublishedPositionGuarantee, RegionSlab, Requirement, RequirementOrigin,
    WholeForwardRequirement, YInterval as ProtoYInterval, guarantee, requirement,
    requirement_origin,
};

use crate::circuit::{build_ports_and_groups, find_top_module};
use crate::declarations::canonical_bindings_bytes;
use crate::run;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: std::path::PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ledare_pi_tool_test_{tag}_{}_{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> String {
        let p = self.path.join(name);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    }

    fn path_of(&self, name: &str) -> String {
        self.path.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn pdk_descriptor_bytes(name: &str, grid_nm: i64) -> Vec<u8> {
    pdk_rust_proto::ledare::Pdk {
        name: name.to_string(),
        grid_nm,
        layout: MessageField::some(pdk_rust_proto::ledare::LayoutRules {
            metals: vec![
                "m1".to_string(),
                "m2".to_string(),
                "m3".to_string(),
                "m4".to_string(),
                "m5".to_string(),
            ],
            ..Default::default()
        }),
        ..Default::default()
    }
    .encode_to_vec()
}

fn rect_msg(x0: i64, y0: i64, x1: i64, y1: i64) -> ProtoRect {
    ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn simple_library(top: &str, pdk: &str, extra_wire: bool, abutting: Vec<port::Edge>) -> Vec<u8> {
    let mut shapes = vec![
        Shape {
            layer: "m1".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 500, 500)),
            net: "a".to_string(),
            ..Default::default()
        },
        Shape {
            layer: "m1".to_string(),
            rect: MessageField::some(rect_msg(500, 0, 1000, 500)),
            net: "y".to_string(),
            ..Default::default()
        },
    ];
    if extra_wire {
        shapes.push(Shape {
            layer: "m2".to_string(),
            rect: MessageField::some(rect_msg(200, 100, 800, 300)),
            net: "mid".to_string(),
            ..Default::default()
        });
    }
    let lib = Library {
        pdk: pdk.to_string(),
        top: top.to_string(),
        cells: vec![Cell {
            name: top.to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                pins: vec![
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                abutting: abutting.into_iter().map(EnumValue::from).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    lib.encode_to_vec()
}

fn parent_library_with_children(
    top: &str,
    pdk: &str,
    extra_wire: bool,
    child_libs: &[&[u8]],
    placements: &[(&str, &str)],
) -> Vec<u8> {
    let mut shapes = vec![
        Shape {
            layer: "m1".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 500, 500)),
            net: "a".to_string(),
            ..Default::default()
        },
        Shape {
            layer: "m1".to_string(),
            rect: MessageField::some(rect_msg(500, 0, 1000, 500)),
            net: "y".to_string(),
            ..Default::default()
        },
    ];
    if extra_wire {
        shapes.push(Shape {
            layer: "m2".to_string(),
            rect: MessageField::some(rect_msg(200, 100, 800, 300)),
            net: "mid".to_string(),
            ..Default::default()
        });
    }
    let placed_msgs: Vec<Placement> = placements
        .iter()
        .enumerate()
        .map(|(idx, (inst_name, cell_name))| Placement {
            name: (*inst_name).to_string(),
            cell: (*cell_name).to_string(),
            x: (idx as i64) * 2000,
            y: 0,
            ..Default::default()
        })
        .collect();
    let mut cells_by_name: BTreeMap<String, Cell> = BTreeMap::new();
    for raw in child_libs {
        let lib: Library = build_decode::decode(raw).unwrap();
        for c in lib.cells {
            cells_by_name.insert(c.name.clone(), c);
        }
    }
    cells_by_name.insert(
        top.to_string(),
        Cell {
            name: top.to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                placements: placed_msgs,
                pins: vec![
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        },
    );
    Library {
        pdk: pdk.to_string(),
        top: top.to_string(),
        cells: cells_by_name.into_values().collect(),
        ..Default::default()
    }
    .encode_to_vec()
}

fn simple_package(top: &str, groups: &[(&str, &str)]) -> Vec<u8> {
    package_with_instances(top, groups, &[])
}

fn package_with_instances(
    top: &str,
    groups: &[(&str, &str)],
    instances: &[(&str, &str)],
) -> Vec<u8> {
    let ports = groups
        .iter()
        .map(|(name, group)| CircuitPort {
            name: (*name).to_string(),
            group: (*group).to_string(),
            ..Default::default()
        })
        .collect();
    let netlist_instances = instances
        .iter()
        .map(|(name, module_name)| Instance {
            name: (*name).to_string(),
            module: (*module_name).to_string(),
            connections: groups
                .iter()
                .map(|(port_name, _)| Connection {
                    port: (*port_name).to_string(),
                    net: (*port_name).to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    Package {
        top: top.to_string(),
        modules: vec![Module {
            name: top.to_string(),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: netlist_instances,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec()
}

fn simple_bindings(
    module: &str,
    ports: &[(&str, bool, &str)],
    instances: &[(&str, &str)],
) -> Vec<u8> {
    let mut group_order = Vec::new();
    for &(_, _, g) in ports {
        if !g.is_empty() && !group_order.iter().any(|x: &String| x == g) {
            group_order.push(g.to_string());
        }
    }
    SchematicBindings {
        module: module.to_string(),
        ports: ports
            .iter()
            .map(|(name, nc, g)| PortBinding {
                name: (*name).to_string(),
                no_connect: *nc,
                group: (*g).to_string(),
                ..Default::default()
            })
            .collect(),
        port_group_order: group_order,
        instances: instances
            .iter()
            .map(|(name, field)| InstanceBinding {
                name: (*name).to_string(),
                child_field: (*field).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec()
}

fn authored_policy_msg(
    can_leave_open_y: bool,
    abutment: bool,
    landmark_x: Option<i64>,
) -> PhysicalInterface {
    let mut guarantees = Vec::new();
    let mut landmarks = Vec::new();
    if abutment {
        guarantees.push(Guarantee {
            kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                edges: vec![EnumValue::from(port::Edge::LEFT)],
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    if let Some(x_nm) = landmark_x {
        landmarks.push(Landmark {
            name: "mid_x".to_string(),
            axis: EnumValue::from(Axis::AXIS_VERTICAL),
            coordinate_quarter_nm: x_nm * 4,
            ..Default::default()
        });
        guarantees.push(Guarantee {
            kind: Some(guarantee::Kind::PublishedPosition(Box::new(
                PublishedPositionGuarantee {
                    landmark: "mid_x".to_string(),
                    axis: EnumValue::from(Axis::AXIS_VERTICAL),
                    coordinate_nm: x_nm,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
    }
    let reg_a = Region::from_rects([Rect {
        x0: 0,
        y0: 0,
        x1: 200,
        y1: 200,
    }])
    .unwrap();
    let reg_y = Region::from_rects([Rect {
        x0: 800,
        y0: 0,
        x1: 1000,
        y1: 200,
    }])
    .unwrap();
    PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        landmarks,
        ports: vec![
            InterfacePort {
                name: "a".to_string(),
                group: "sig".to_string(),
                can_leave_open: false,
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(reg_a.to_proto()),
                    designated: MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        x0: 0,
                        y0: 0,
                        x1: 200,
                        y1: 200,
                        mating_ends: vec![MatingEnd {
                            side: EnumValue::from(port::Edge::LEFT),
                            continuable: true,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_string(),
                group: "sig".to_string(),
                can_leave_open: can_leave_open_y,
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(reg_y.to_proto()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        port_groups: vec![PortGroup {
            name: "sig".to_string(),
            ports: vec!["a".to_string(), "y".to_string()],
            ..Default::default()
        }],
        guarantees,
        requirements: vec![Requirement {
            port: "a".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                pin_keys: vec![String::new()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn authored_policy(can_leave_open_y: bool, abutment: bool, landmark_x: Option<i64>) -> Vec<u8> {
    authored_policy_msg(can_leave_open_y, abutment, landmark_x).encode_to_vec()
}

fn authored_from_cells(cells_path: &str, circuit_path: &str) -> Vec<u8> {
    let tree = Tree::read(std::fs::read(cells_path).unwrap()).unwrap();
    let pkg: Package = build_decode::decode(&std::fs::read(circuit_path).unwrap()).unwrap();
    let top_mod = find_top_module(&pkg).unwrap();
    let (_, mut ports) = build_ports_and_groups(top_mod, &tree).unwrap();
    for port in &mut ports {
        port.group.clear();
    }
    PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports,
        ..Default::default()
    }
    .encode_to_vec()
}

fn s(val: impl Into<String>) -> String {
    val.into()
}

#[test]
fn policy_only_change_on_identical_cells_invalidates_child_and_parent_digests() {
    let dir = TempDir::new("policy_change");
    let child_lib_bytes = simple_library("child_cell", "sky130A", false, vec![port::Edge::LEFT]);
    let child_cells = dir.write("child_cells.binpb", &child_lib_bytes);
    let child_circuit = dir.write(
        "child_circuit.binpb",
        &simple_package("child_cell", &[("a", "sig"), ("y", "sig")]),
    );
    let child_bindings = dir.write(
        "child_bindings.binpb",
        &simple_bindings(
            "child_cell",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[],
        ),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    let policy_a = dir.write("policy_a.binpb", &authored_policy(false, true, Some(500)));
    let policy_b = dir.write("policy_b.binpb", &authored_policy(true, true, Some(500)));

    let child_cand_a = dir.path_of("child_cand_a.binpb");
    let child_rep_a = dir.path_of("child_rep_a.binpb");
    let child_pub_a = dir.path_of("child_pub_a.binpb");
    let child_id_a = dir.path_of("child_id_a.binpb");
    run(&[
        s("emit"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--bindings={child_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/child:child"),
        s("--pdk=sky130A"),
        format!("--authored-interface={policy_a}"),
        format!("--candidate={child_cand_a}"),
        format!("--report={child_rep_a}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={child_cand_a}"),
        format!("--report={child_rep_a}"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--authored-interface={policy_a}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={child_bindings}"),
        s("--target-label=@@//blocks/child:child"),
        s("--pdk=sky130A"),
        format!("--output={child_pub_a}"),
        format!("--output-identity={child_id_a}"),
    ])
    .unwrap();

    let child_cand_b = dir.path_of("child_cand_b.binpb");
    let child_rep_b = dir.path_of("child_rep_b.binpb");
    let child_pub_b = dir.path_of("child_pub_b.binpb");
    let child_id_b = dir.path_of("child_id_b.binpb");
    run(&[
        s("emit"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--bindings={child_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/child:child"),
        s("--pdk=sky130A"),
        format!("--authored-interface={policy_b}"),
        format!("--candidate={child_cand_b}"),
        format!("--report={child_rep_b}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={child_cand_b}"),
        format!("--report={child_rep_b}"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--authored-interface={policy_b}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={child_bindings}"),
        s("--target-label=@@//blocks/child:child"),
        s("--pdk=sky130A"),
        format!("--output={child_pub_b}"),
        format!("--output-identity={child_id_b}"),
    ])
    .unwrap();

    let iface_a: PhysicalInterface =
        build_decode::decode(&std::fs::read(&child_pub_a).unwrap()).unwrap();
    let iface_b: PhysicalInterface =
        build_decode::decode(&std::fs::read(&child_pub_b).unwrap()).unwrap();
    assert_eq!(
        iface_a.identity.as_option().unwrap().cell_fingerprint,
        iface_b.identity.as_option().unwrap().cell_fingerprint,
        "cells are identical"
    );
    assert_ne!(
        interface_digest(&iface_a),
        interface_digest(&iface_b),
        "policy-only change must change child interface_digest"
    );

    // Emit & validate parent against Policy A vs Policy B using producer-generated
    // ExpectedInterfaceIdentity files: parent digest must change.
    let parent_cells = dir.write(
        "parent_cells.binpb",
        &parent_library_with_children(
            "parent_cell",
            "sky130A",
            false,
            &[&child_lib_bytes],
            &[("XA", "child_cell"), ("XB", "child_cell")],
        ),
    );
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances(
            "parent_cell",
            &[("a", "sig"), ("y", "sig")],
            &[("XA", "child_cell"), ("XB", "child_cell")],
        ),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent_cell",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[("XA", "stage"), ("XB", "stage")],
        ),
    );

    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );

    let parent_pub_a = dir.path_of("parent_pub_a.binpb");
    let parent_id_a = dir.path_of("parent_id_a.binpb");
    let parent_cand_a = dir.path_of("parent_cand_a.binpb");
    let parent_rep_a = dir.path_of("parent_rep_a.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|{child_cells}|{child_pub_a}|{child_id_a}|@@//blocks/child:child"),
        format!("--candidate={parent_cand_a}"),
        format!("--report={parent_rep_a}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={parent_cand_a}"),
        format!("--report={parent_rep_a}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        format!("--child=stage|{child_cells}|{child_pub_a}|{child_id_a}|@@//blocks/child:child"),
        format!("--output={parent_pub_a}"),
        format!("--output-identity={parent_id_a}"),
    ])
    .unwrap();

    let parent_pub_b = dir.path_of("parent_pub_b.binpb");
    let parent_cand_b = dir.path_of("parent_cand_b.binpb");
    let parent_rep_b = dir.path_of("parent_rep_b.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|{child_cells}|{child_pub_b}|{child_id_b}|@@//blocks/child:child"),
        format!("--candidate={parent_cand_b}"),
        format!("--report={parent_rep_b}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={parent_cand_b}"),
        format!("--report={parent_rep_b}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        format!("--child=stage|{child_cells}|{child_pub_b}|{child_id_b}|@@//blocks/child:child"),
        format!("--output={parent_pub_b}"),
    ])
    .unwrap();

    let p_a: PhysicalInterface =
        build_decode::decode(&std::fs::read(&parent_pub_a).unwrap()).unwrap();
    let p_b: PhysicalInterface =
        build_decode::decode(&std::fs::read(&parent_pub_b).unwrap()).unwrap();
    assert_ne!(
        interface_digest(&p_a),
        interface_digest(&p_b),
        "policy-only child change must invalidate parent interface_digest"
    );

    // Swapped contract detection: passing Policy B's interface with Policy A's
    // producer ExpectedInterfaceIdentity fails emit report & validate.
    let swap_cand = dir.path_of("swap_cand.binpb");
    let swap_rep = dir.path_of("swap_rep.binpb");
    let swap_pub = dir.path_of("swap_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|{child_cells}|{child_pub_b}|{child_id_a}|@@//blocks/child:child"),
        format!("--candidate={swap_cand}"),
        format!("--report={swap_rep}"),
    ])
    .unwrap();
    let swap_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&swap_rep).unwrap()).unwrap();
    assert!(!swap_report.passed);
    assert!(swap_report.checked);
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={swap_cand}"),
            format!("--report={swap_rep}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            format!(
                "--child=stage|{child_cells}|{child_pub_b}|{child_id_a}|@@//blocks/child:child"
            ),
            format!("--output={swap_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&swap_pub).exists());

    // Parent-only wire edit reuses child's cells and published interface unchanged.
    let parent_cells_wired = dir.write(
        "parent_cells_wired.binpb",
        &parent_library_with_children(
            "parent_cell",
            "sky130A",
            true,
            &[&child_lib_bytes],
            &[("XA", "child_cell"), ("XB", "child_cell")],
        ),
    );
    let child_bytes_before = std::fs::read(&child_pub_a).unwrap();
    let wired_cand = dir.path_of("wired_cand.binpb");
    let wired_rep = dir.path_of("wired_rep.binpb");
    let wired_pub = dir.path_of("wired_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells_wired}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|{child_cells}|{child_pub_a}|{child_id_a}|@@//blocks/child:child"),
        format!("--candidate={wired_cand}"),
        format!("--report={wired_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={wired_cand}"),
        format!("--report={wired_rep}"),
        format!("--cells={parent_cells_wired}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        format!("--child=stage|{child_cells}|{child_pub_a}|{child_id_a}|@@//blocks/child:child"),
        format!("--output={wired_pub}"),
    ])
    .unwrap();
    let p_wired: PhysicalInterface =
        build_decode::decode(&std::fs::read(&wired_pub).unwrap()).unwrap();
    assert_eq!(std::fs::read(&child_pub_a).unwrap(), child_bytes_before);
    assert_eq!(
        p_wired.identity.as_option().unwrap().child_interfaces,
        p_a.identity.as_option().unwrap().child_interfaces,
        "parent-only wire edit reuses identical child interface binding"
    );
    assert_ne!(
        p_wired.identity.as_option().unwrap().cell_fingerprint,
        p_a.identity.as_option().unwrap().cell_fingerprint
    );
}

#[test]
fn mutating_candidate_after_emit_or_mismatched_child_pdk_rules_fails_validation() {
    let dir = TempDir::new("mutate_and_pdk_rules");
    let child_lib_bytes = simple_library("child_cell", "sky130A", false, vec![port::Edge::LEFT]);
    let child_cells = dir.write("child_cells.binpb", &child_lib_bytes);
    let child_circuit = dir.write(
        "child_circuit.binpb",
        &simple_package("child_cell", &[("a", "sig"), ("y", "sig")]),
    );
    let child_bindings = dir.write(
        "child_bindings.binpb",
        &simple_bindings(
            "child_cell",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[],
        ),
    );
    let pdk_v1 = dir.write("pdk_v1.binpb", &pdk_descriptor_bytes("sky130A", 5));
    let pdk_v2 = dir.write("pdk_v2.binpb", &pdk_descriptor_bytes("sky130A", 10));
    let policy = dir.write("policy.binpb", &authored_policy(false, true, Some(500)));

    let child_cand = dir.path_of("child_cand.binpb");
    let child_rep = dir.path_of("child_rep.binpb");
    let child_pub = dir.path_of("child_pub.binpb");
    let child_id = dir.path_of("child_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--bindings={child_bindings}"),
        format!("--pdk-descriptor={pdk_v1}"),
        s("--target-label=@@//blocks/child:child"),
        s("--pdk=sky130A"),
        format!("--authored-interface={policy}"),
        format!("--candidate={child_cand}"),
        format!("--report={child_rep}"),
    ])
    .unwrap();

    // (a) Mutating `can_leave_open` after emission fails validation via candidate_digest!
    let mut mutated: PhysicalInterface =
        build_decode::decode(&std::fs::read(&child_cand).unwrap()).unwrap();
    mutated.ports[1].can_leave_open = !mutated.ports[1].can_leave_open;
    let mutated_cand = dir.write("mutated_cand.binpb", &mutated.encode_to_vec());
    let mutated_pub = dir.path_of("mutated_pub.binpb");
    let err = run(&[
        s("validate"),
        format!("--candidate={mutated_cand}"),
        format!("--report={child_rep}"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--pdk-descriptor={pdk_v1}"),
        format!("--bindings={child_bindings}"),
        format!("--output={mutated_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("candidate_digest"), "unexpected error: {err}");
    assert!(!Path::new(&mutated_pub).exists());

    // Validating unmodified candidate against pdk_v1 succeeds and writes child_id.
    run(&[
        s("validate"),
        format!("--candidate={child_cand}"),
        format!("--report={child_rep}"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--authored-interface={policy}"),
        format!("--pdk-descriptor={pdk_v1}"),
        format!("--bindings={child_bindings}"),
        format!("--output={child_pub}"),
        format!("--output-identity={child_id}"),
    ])
    .unwrap();

    // Validating child_cand against different PDK rules (pdk_v2) for the same PDK name fails!
    let wrong_pdk_pub = dir.path_of("wrong_pdk_pub.binpb");
    let err = run(&[
        s("validate"),
        format!("--candidate={child_cand}"),
        format!("--report={child_rep}"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--authored-interface={policy}"),
        format!("--pdk-descriptor={pdk_v2}"),
        format!("--bindings={child_bindings}"),
        format!("--output={wrong_pdk_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("pdk_rules_digest"), "unexpected error: {err}");

    // (b) A parent built against pdk_v2 consuming a child built against pdk_v1 (same PDK name!)
    // fails checked parent emission (`passed = false`) and validation!
    let parent_cells = dir.write(
        "parent_cells.binpb",
        &parent_library_with_children(
            "parent_cell",
            "sky130A",
            false,
            &[&child_lib_bytes],
            &[("X1", "child_cell")],
        ),
    );
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances(
            "parent_cell",
            &[("a", "sig"), ("y", "sig")],
            &[("X1", "child_cell")],
        ),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent_cell",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[("X1", "stage")],
        ),
    );
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );
    let parent_cand = dir.path_of("parent_cand.binpb");
    let parent_rep = dir.path_of("parent_rep.binpb");
    let parent_pub = dir.path_of("parent_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_v2}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|{child_cells}|{child_pub}|{child_id}|@@//blocks/child:child"),
        format!("--candidate={parent_cand}"),
        format!("--report={parent_rep}"),
    ])
    .unwrap();
    let rep: InterfaceReport = build_decode::decode(&std::fs::read(&parent_rep).unwrap()).unwrap();
    assert!(rep.checked);
    assert!(!rep.passed);
    assert!(rep.entries.iter().any(|e| {
        e.diagnostics
            .iter()
            .any(|d| d.message.contains("pdk_rules_digest"))
    }));
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={parent_cand}"),
            format!("--report={parent_rep}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_v2}"),
            format!("--bindings={parent_bindings}"),
            format!("--child=stage|{child_cells}|{child_pub}|{child_id}|@@//blocks/child:child"),
            format!("--output={parent_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&parent_pub).exists());
}

#[test]
fn checked_emit_and_validate_fail_when_placed_child_is_omitted_or_wrong_field() {
    let dir = TempDir::new("missing_child");
    let child_lib_bytes = simple_library("child_cell", "sky130A", false, vec![]);
    let child_cells = dir.write("child_cells.binpb", &child_lib_bytes);
    let child_circuit = dir.write(
        "child_circuit.binpb",
        &simple_package("child_cell", &[("a", ""), ("y", "")]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    let child_auth = dir.write(
        "child_auth.binpb",
        &authored_from_cells(&child_cells, &child_circuit),
    );
    let c_cand = dir.path_of("c_cand.binpb");
    let c_rep = dir.path_of("c_rep.binpb");
    let c_pub = dir.path_of("c_pub.binpb");
    let c_id = dir.path_of("c_id.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--authored-interface={child_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/child:child"),
        s("--pdk=sky130A"),
        format!("--candidate={c_cand}"),
        format!("--report={c_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={c_cand}"),
        format!("--report={c_rep}"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--authored-interface={child_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={c_pub}"),
        format!("--output-identity={c_id}"),
    ])
    .unwrap();

    let parent_cells = dir.write(
        "parent_cells.binpb",
        &parent_library_with_children(
            "parent_cell",
            "sky130A",
            false,
            &[&child_lib_bytes],
            &[("X1", "child_cell")],
        ),
    );
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances(
            "parent_cell",
            &[("a", ""), ("y", "")],
            &[("X1", "child_cell")],
        ),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent_cell",
            &[("a", false, ""), ("y", false, "")],
            &[("X1", "stage")],
        ),
    );
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );

    // 1. Omitting the placed child entirely fails checked emission & validation!
    let omit_cand = dir.path_of("omit_cand.binpb");
    let omit_rep = dir.path_of("omit_rep.binpb");
    let omit_pub = dir.path_of("omit_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--candidate={omit_cand}"),
        format!("--report={omit_rep}"),
    ])
    .unwrap();
    let rep: InterfaceReport = build_decode::decode(&std::fs::read(&omit_rep).unwrap()).unwrap();
    assert!(rep.checked);
    assert!(!rep.passed);
    assert!(rep.entries.iter().any(|e| e.key == "child:missing:stage"
        && e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)));
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={omit_cand}"),
            format!("--report={omit_rep}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            format!("--output={omit_pub}"),
        ])
        .is_err()
    );

    // 2. Supplying a wrong field name fails checked emission & validation!
    let wrong_cand = dir.path_of("wrong_cand.binpb");
    let wrong_rep = dir.path_of("wrong_rep.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=wrong_field|{child_cells}|{c_pub}|{c_id}|@@//blocks/child:child"),
        format!("--candidate={wrong_cand}"),
        format!("--report={wrong_rep}"),
    ])
    .unwrap();
    let rep: InterfaceReport = build_decode::decode(&std::fs::read(&wrong_rep).unwrap()).unwrap();
    assert!(rep.checked);
    assert!(!rep.passed);
    assert!(rep.entries.iter().any(|e| e.key == "child:missing:stage"));
    assert!(
        !rep.entries
            .iter()
            .any(|e| e.key == "child:unexpected:wrong_field"),
        "unused child fields must not produce child:unexpected entries"
    );
}

#[test]
fn checked_emit_cross_checks_authored_ports_groups_and_outline() {
    let dir = TempDir::new("authored_boundary");
    let cells = dir.write(
        "cells.binpb",
        &simple_library("leaf", "sky130A", false, vec![port::Edge::LEFT]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    let run_case = |tag: &str, authored: &PhysicalInterface| -> InterfaceReport {
        let authored_path = dir.write(&format!("{tag}_in.binpb"), &authored.encode_to_vec());
        let cand = dir.path_of(&format!("{tag}_cand.binpb"));
        let rep = dir.path_of(&format!("{tag}_rep.binpb"));
        let pub_out = dir.path_of(&format!("{tag}_pub.binpb"));
        run(&[
            s("emit"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--bindings={bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/leaf:leaf"),
            s("--pdk=sky130A"),
            format!("--authored-interface={authored_path}"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
        ])
        .unwrap();
        let report: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
        assert!(report.checked);
        assert!(!report.passed, "{tag} must fail checked emission");
        assert!(
            run(&[
                s("validate"),
                format!("--candidate={cand}"),
                format!("--report={rep}"),
                format!("--cells={cells}"),
                format!("--circuit={circuit}"),
                format!("--authored-interface={authored_path}"),
                format!("--pdk-descriptor={pdk_desc}"),
                format!("--bindings={bindings}"),
                format!("--output={pub_out}"),
            ])
            .is_err(),
            "{tag} must fail validate"
        );
        report
    };

    // 1. Renamed / nonexistent port.
    let mut renamed = authored_policy_msg(false, true, Some(500));
    renamed.ports[1].name = "nonexistent".to_string();
    renamed.port_groups[0].ports = vec!["a".to_string(), "nonexistent".to_string()];
    let rep = run_case("renamed_port", &renamed);
    assert!(rep.entries.iter().any(|e| e.key == "declaration:ports"));

    // 2. Reordered ports.
    let mut reordered = authored_policy_msg(false, true, Some(500));
    reordered.ports.reverse();
    reordered.port_groups[0].ports.reverse();
    let rep = run_case("reordered_ports", &reordered);
    assert!(rep.entries.iter().any(|e| e.key == "declaration:ports"));

    // 3. Wrong group membership.
    let mut wrong_group = authored_policy_msg(false, true, Some(500));
    wrong_group.ports[1].group = "other".to_string();
    wrong_group.port_groups = vec![
        PortGroup {
            name: "sig".to_string(),
            ports: vec!["a".to_string()],
            ..Default::default()
        },
        PortGroup {
            name: "other".to_string(),
            ports: vec!["y".to_string()],
            ..Default::default()
        },
    ];
    let rep = run_case("wrong_group", &wrong_group);
    assert!(
        rep.entries
            .iter()
            .any(|e| e.key == "declaration:port_group:y")
    );
    assert!(
        rep.entries
            .iter()
            .any(|e| e.key == "declaration:port_groups")
    );

    // 4. Wrong authored outline (actual cell bbox is 0..1000 x 0..500).
    let mut wrong_outline = authored_policy_msg(false, true, Some(500));
    wrong_outline.outline = MessageField::some(rect_msg(0, 0, 999, 500));
    let rep = run_case("wrong_outline", &wrong_outline);
    assert!(rep.entries.iter().any(|e| e.key == "declaration:outline"));
}

#[test]
fn invalid_zero_width_slab_still_writes_inspection_candidate_and_report() {
    let dir = TempDir::new("zero_width_slab");
    let cells = dir.write(
        "cells.binpb",
        &simple_library("leaf", "sky130A", false, vec![port::Edge::LEFT]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    // Author a zero-width slab (x0 == x1 == 100) on port `a`.
    let mut invalid = authored_policy_msg(false, true, Some(500));
    invalid.ports[0].pins[0].region = MessageField::some(CanonicalRegion {
        slabs: vec![RegionSlab {
            x0: 100,
            x1: 100,
            y_intervals: vec![ProtoYInterval {
                y0: 0,
                y1: 200,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    let invalid_path = dir.write("invalid_slab.binpb", &invalid.encode_to_vec());

    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");

    // `emit` MUST succeed (exit 0) and write non-empty candidate + report for inspection!
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--authored-interface={invalid_path}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .expect("emit must write inspection artifacts even on invalid zero-width slab");

    let cand_bytes = std::fs::read(&cand).unwrap();
    let rep_bytes = std::fs::read(&rep).unwrap();
    assert!(!cand_bytes.is_empty());
    assert!(!rep_bytes.is_empty());

    let report: InterfaceReport = build_decode::decode(&rep_bytes).unwrap();
    assert!(report.checked);
    assert!(!report.passed);
    assert!(
        report.entries.iter().any(|e| {
            e.key == "structure:normalize"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                && e.diagnostics
                    .iter()
                    .any(|d| d.message.contains("slab") || d.message.contains("100"))
        }),
        "expected invalid slab diagnostic, got: {:?}",
        report.entries
    );

    // `validate` subsequently fails and writes nothing.
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={invalid_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--output={pub_out}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&pub_out).exists());
}

#[test]
fn failed_checked_emit_writes_report_and_validate_refuses_publication() {
    let dir = TempDir::new("failed_check");
    // Draw cell WITHOUT LEFT abutment, but author a LEFT abutment guarantee + bad mating offer.
    let cells = dir.write(
        "cells.binpb",
        &simple_library("leaf", "sky130A", false, vec![]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    let mut bad_iface = authored_policy_msg(false, true, Some(500));
    bad_iface.guarantees.push(Guarantee {
        kind: Some(guarantee::Kind::MatingOffer(Box::new(
            MatingOfferGuarantee {
                port: "y".to_string(),
                pin_key: String::new(),
                side: EnumValue::from(port::Edge::RIGHT),
                continuable: true,
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let bad_policy = dir.write("bad_policy.binpb", &bad_iface.encode_to_vec());

    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");

    // Emit succeeds even when checks fail so viewers can inspect candidate & report.
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--authored-interface={bad_policy}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();
    assert!(Path::new(&cand).exists());
    assert!(Path::new(&rep).exists());
    let report: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(report.checked);
    assert!(!report.passed);
    assert!(report.entries.iter().any(|e| {
        e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            && e.key.contains("abutment")
    }));
    assert!(report.entries.iter().any(|e| {
        e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            && e.key.contains("mating_offer")
    }));

    // Separate validate gate refuses publication and writes nothing.
    let err = run(&[
        s("validate"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={bad_policy}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={pub_out}"),
    ])
    .unwrap_err();
    assert!(err.contains("failed"), "unexpected error: {err}");
    assert!(!Path::new(&pub_out).exists());
}

#[test]
fn distinct_child_variants_identical_drawings_and_cross_repo_labels() {
    let dir = TempDir::new("distinct_variants");
    let shared_lib_bytes = simple_library("stage", "sky130A", false, vec![port::Edge::LEFT]);
    let shared_cells = dir.write("shared_cells.binpb", &shared_lib_bytes);
    let circuit = dir.write(
        "stage_circuit.binpb",
        &simple_package("stage", &[("a", "sig"), ("y", "sig")]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));
    let policy_1 = dir.write("p1.binpb", &authored_policy(false, true, Some(500)));
    let policy_2 = dir.write("p2.binpb", &authored_policy(true, true, Some(500)));

    let c1_cand = dir.path_of("c1_cand.binpb");
    let c1_rep = dir.path_of("c1_rep.binpb");
    let c1_pub = dir.path_of("c1_pub.binpb");
    let c1_id = dir.path_of("c1_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={shared_cells}"),
        format!("--circuit={circuit}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/stage:stage_a"),
        s("--pdk=sky130A"),
        format!("--authored-interface={policy_1}"),
        format!("--candidate={c1_cand}"),
        format!("--report={c1_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={c1_cand}"),
        format!("--report={c1_rep}"),
        format!("--cells={shared_cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={policy_1}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={c1_pub}"),
        format!("--output-identity={c1_id}"),
    ])
    .unwrap();

    // Cross-repo canonical target label on identical drawn cells with different policy.
    let c2_cand = dir.path_of("c2_cand.binpb");
    let c2_rep = dir.path_of("c2_rep.binpb");
    let c2_pub = dir.path_of("c2_pub.binpb");
    let c2_id = dir.path_of("c2_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={shared_cells}"),
        format!("--circuit={circuit}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@ext_repo+//blocks/stage:stage_a"),
        s("--pdk=sky130A"),
        format!("--authored-interface={policy_2}"),
        format!("--candidate={c2_cand}"),
        format!("--report={c2_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={c2_cand}"),
        format!("--report={c2_rep}"),
        format!("--cells={shared_cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={policy_2}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={c2_pub}"),
        format!("--output-identity={c2_id}"),
    ])
    .unwrap();

    let parent_cells = dir.write(
        "parent_cells.binpb",
        &parent_library_with_children(
            "parent",
            "sky130A",
            false,
            &[&shared_lib_bytes],
            &[("X1", "stage"), ("X2", "stage")],
        ),
    );
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances(
            "parent",
            &[("a", "sig"), ("y", "sig")],
            &[("X1", "stage"), ("X2", "stage")],
        ),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[("X1", "first"), ("X2", "second")],
        ),
    );
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );
    let p_cand = dir.path_of("p_cand.binpb");
    let p_rep = dir.path_of("p_rep.binpb");
    let p_pub = dir.path_of("p_pub.binpb");

    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=second|{shared_cells}|{c2_pub}|{c2_id}|@@ext_repo+//blocks/stage:stage_a"),
        format!("--child=first|{shared_cells}|{c1_pub}|{c1_id}|@@//blocks/stage:stage_a"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        format!("--child=first|{shared_cells}|{c1_pub}|{c1_id}|@@//blocks/stage:stage_a"),
        format!("--child=second|{shared_cells}|{c2_pub}|{c2_id}|@@ext_repo+//blocks/stage:stage_a"),
        format!("--output={p_pub}"),
    ])
    .unwrap();

    let published: PhysicalInterface =
        build_decode::decode(&std::fs::read(&p_pub).unwrap()).unwrap();
    let children = &published.identity.as_option().unwrap().child_interfaces;
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].field, "first");
    assert_eq!(children[0].target_label, "@@//blocks/stage:stage_a");
    assert_eq!(children[1].field, "second");
    assert_eq!(
        children[1].target_label,
        "@@ext_repo+//blocks/stage:stage_a"
    );
    assert_ne!(children[0].interface_digest, children[1].interface_digest);
}

#[test]
fn stale_fingerprint_stale_descriptor_and_group_order_change_detected() {
    let dir = TempDir::new("stale_and_groups");
    let cells_v1 = dir.write(
        "cells_v1.binpb",
        &simple_library("leaf", "sky130A", false, vec![]),
    );
    let cells_v2 = dir.write(
        "cells_v2.binpb",
        &simple_library("leaf", "sky130A", true, vec![]),
    );
    let circuit_g1 = dir.write(
        "circuit_g1.binpb",
        &simple_package("leaf", &[("a", "in_grp"), ("y", "out_grp")]),
    );
    let circuit_g2 = dir.write(
        "circuit_g2.binpb",
        &simple_package("leaf", &[("y", "out_grp"), ("a", "in_grp")]),
    );
    let pdk_v1 = dir.write("pdk_v1.binpb", &pdk_descriptor_bytes("sky130A", 5));
    let pdk_v2 = dir.write("pdk_v2.binpb", &pdk_descriptor_bytes("sky130A", 10));

    let leaf_auth = dir.write(
        "leaf_auth.binpb",
        &authored_from_cells(&cells_v1, &circuit_g1),
    );
    let cand1 = dir.path_of("cand1.binpb");
    let rep1 = dir.path_of("rep1.binpb");
    let pub1 = dir.path_of("pub1.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={cells_v1}"),
        format!("--circuit={circuit_g1}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_v1}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--candidate={cand1}"),
        format!("--report={rep1}"),
    ])
    .unwrap();

    // Validating cand1 against modified cells_v2 fails (stale cell_fingerprint).
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand1}"),
            format!("--report={rep1}"),
            format!("--cells={cells_v2}"),
            format!("--circuit={circuit_g1}"),
            format!("--authored-interface={leaf_auth}"),
            format!("--pdk-descriptor={pdk_v1}"),
            format!("--output={pub1}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&pub1).exists());

    // Validating cand1 against matching cells_v1 and pdk_v1 succeeds.
    run(&[
        s("validate"),
        format!("--candidate={cand1}"),
        format!("--report={rep1}"),
        format!("--cells={cells_v1}"),
        format!("--circuit={circuit_g1}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_v1}"),
        format!("--output={pub1}"),
    ])
    .unwrap();

    // Changing PDK descriptor invalidates pdk_rules_digest and interface_digest.
    let cand_pdk2 = dir.path_of("cand_pdk2.binpb");
    let rep_pdk2 = dir.path_of("rep_pdk2.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={cells_v1}"),
        format!("--circuit={circuit_g1}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_v2}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--candidate={cand_pdk2}"),
        format!("--report={rep_pdk2}"),
    ])
    .unwrap();
    let i1: PhysicalInterface = build_decode::decode(&std::fs::read(&cand1).unwrap()).unwrap();
    let i_pdk2: PhysicalInterface =
        build_decode::decode(&std::fs::read(&cand_pdk2).unwrap()).unwrap();
    assert_ne!(
        i1.identity.as_option().unwrap().pdk_rules_digest,
        i_pdk2.identity.as_option().unwrap().pdk_rules_digest
    );
    assert_ne!(interface_digest(&i1), interface_digest(&i_pdk2));

    // Changing port group order invalidates interface_digest.
    let cand_g2 = dir.path_of("cand_g2.binpb");
    let rep_g2 = dir.path_of("rep_g2.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={cells_v1}"),
        format!("--circuit={circuit_g2}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_v1}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--candidate={cand_g2}"),
        format!("--report={rep_g2}"),
    ])
    .unwrap();
    let i_g2: PhysicalInterface = build_decode::decode(&std::fs::read(&cand_g2).unwrap()).unwrap();
    assert_ne!(interface_digest(&i1), interface_digest(&i_g2));
}

#[test]
fn external_gds_and_legacy_unchecked_projections_are_unconditionally_refused_by_validate() {
    let dir = TempDir::new("ext_and_legacy");
    let ext_lib = Library {
        pdk: "sky130A".to_string(),
        top: "ext_macro".to_string(),
        cells: vec![Cell {
            name: "ext_macro".to_string(),
            body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                gds: b"EXTERNAL_GDS_BYTES".to_vec(),
                cell: "ext_macro".to_string(),
                pins: vec![Pin {
                    layer: "m1".to_string(),
                    rect: MessageField::some(rect_msg(0, 0, 400, 400)),
                    net: "a".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let ext_lib_bytes = ext_lib.encode_to_vec();
    let ext_cells = dir.write("ext_cells.binpb", &ext_lib_bytes);
    let ext_circuit = dir.write(
        "ext_circuit.binpb",
        &simple_package("ext_macro", &[("a", "")]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    let ext_cand = dir.path_of("ext_cand.binpb");
    let ext_rep = dir.path_of("ext_rep.binpb");
    let ext_pub = dir.path_of("ext_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={ext_cells}"),
        format!("--circuit={ext_circuit}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//ext:macro"),
        s("--pdk=sky130A"),
        format!("--candidate={ext_cand}"),
        format!("--report={ext_rep}"),
    ])
    .unwrap();
    let ext_iface: PhysicalInterface =
        build_decode::decode(&std::fs::read(&ext_cand).unwrap()).unwrap();
    let ext_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&ext_rep).unwrap()).unwrap();
    assert!(ext_iface.identity.as_option().unwrap().unchecked);
    assert!(
        ext_iface
            .identity
            .as_option()
            .unwrap()
            .external_gds
            .as_option()
            .is_some()
    );
    assert!(!ext_report.checked);
    assert!(!ext_report.passed);
    assert_eq!(ext_report.candidate_digest, interface_digest(&ext_iface));

    // Publishing gate ALWAYS refuses ExternalGds projections.
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={ext_cand}"),
            format!("--report={ext_rep}"),
            format!("--cells={ext_cells}"),
            format!("--circuit={ext_circuit}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--output={ext_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&ext_pub).exists());

    // Checked parent referencing an ExternalGds child gets a violated child entry and validate refuses.
    let ext_exp = dir.write(
        "ext_exp.binpb",
        &expected_identity_of(&ext_iface).unwrap().encode_to_vec(),
    );
    let parent_cells = dir.write(
        "parent_cells.binpb",
        &parent_library_with_children(
            "parent",
            "sky130A",
            false,
            &[&ext_lib_bytes],
            &[("XE", "ext_macro")],
        ),
    );
    let legacy_leaf_cells = dir.write(
        "legacy_leaf_cells.binpb",
        &simple_library("parent", "sky130A", false, vec![]),
    );
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances("parent", &[("a", "")], &[("XE", "ext_macro")]),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings("parent", &[("a", false, "")], &[("XE", "ext")]),
    );
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );
    let p_cand = dir.path_of("p_cand.binpb");
    let p_rep = dir.path_of("p_rep.binpb");
    let p_pub = dir.path_of("p_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=ext|{ext_cells}|{ext_cand}|{ext_exp}|@@//ext:macro"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
    ])
    .unwrap();
    let p_report: InterfaceReport = build_decode::decode(&std::fs::read(&p_rep).unwrap()).unwrap();
    assert!(!p_report.passed);
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={p_cand}"),
            format!("--report={p_rep}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            format!("--child=ext|{ext_cells}|{ext_cand}|{ext_exp}|@@//ext:macro"),
            format!("--output={p_pub}"),
        ])
        .is_err()
    );

    // Legacy unmigrated block: emit writes unchecked candidate + report for inspection,
    // and validate UNCONDITIONALLY refuses publishing it!
    let leg_circuit = dir.write("leg_circuit.binpb", &simple_package("parent", &[("a", "")]));
    let leg_cand = dir.path_of("leg_cand.binpb");
    let leg_rep = dir.path_of("leg_rep.binpb");
    let leg_pub = dir.path_of("leg_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={legacy_leaf_cells}"),
        format!("--circuit={leg_circuit}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/legacy:legacy"),
        s("--pdk=sky130A"),
        format!("--candidate={leg_cand}"),
        format!("--report={leg_rep}"),
    ])
    .unwrap();
    let leg_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&leg_rep).unwrap()).unwrap();
    assert!(!leg_report.checked);
    assert!(!leg_report.passed);
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={leg_cand}"),
            format!("--report={leg_rep}"),
            format!("--cells={legacy_leaf_cells}"),
            format!("--circuit={leg_circuit}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--output={leg_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&leg_pub).exists());
}

#[test]
fn mutating_embedded_child_contact_in_parent_tree_fails_emit_and_validate() {
    let dir = TempDir::new("embedded_child_tamper");
    let leaf_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "checked_leaf".to_string(),
        cells: vec![Cell {
            name: "checked_leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    Shape {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 500, 500)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(500, 0, 1000, 500)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "contact".to_string(),
                        rect: MessageField::some(rect_msg(100, 100, 220, 220)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                ],
                pins: vec![
                    Pin {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_bytes = leaf_lib.encode_to_vec();
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_bytes);
    let leaf_circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("checked_leaf", &[("a", ""), ("y", "")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("checked_leaf", &[("a", false, ""), ("y", false, "")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    let leaf_auth = dir.write(
        "leaf_auth.binpb",
        &authored_from_cells(&leaf_cells, &leaf_circuit),
    );
    let leaf_cand = dir.path_of("leaf_cand.binpb");
    let leaf_rep = dir.path_of("leaf_rep.binpb");
    let leaf_pub = dir.path_of("leaf_pub.binpb");
    let leaf_id = dir.path_of("leaf_id.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/checked_leaf:checked_leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={leaf_cand}"),
        format!("--report={leaf_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={leaf_cand}"),
        format!("--report={leaf_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={leaf_bindings}"),
        format!("--output={leaf_pub}"),
        format!("--output-identity={leaf_id}"),
    ])
    .unwrap();

    let parent_lib_bytes = parent_library_with_children(
        "checked_parent",
        "gf180mcuD",
        false,
        &[&leaf_bytes],
        &[("X1", "checked_leaf")],
    );
    let parent_cells = dir.write("parent_cells.binpb", &parent_lib_bytes);
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances(
            "checked_parent",
            &[("a", ""), ("y", "")],
            &[("X1", "checked_leaf")],
        ),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "checked_parent",
            &[("a", false, ""), ("y", false, "")],
            &[("X1", "drawn")],
        ),
    );
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );
    let child_arg = format!(
        "--child=drawn|{leaf_cells}|{leaf_pub}|{leaf_id}|@@//blocks/checked_leaf:checked_leaf"
    );

    // Baseline unmodified parent publishes cleanly.
    let ok_cand = dir.path_of("ok_cand.binpb");
    let ok_rep = dir.path_of("ok_rep.binpb");
    let ok_pub = dir.path_of("ok_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/checked_parent:checked_parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--candidate={ok_cand}"),
        format!("--report={ok_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={ok_cand}"),
        format!("--report={ok_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        child_arg.clone(),
        format!("--output={ok_pub}"),
    ])
    .unwrap();

    // Mutate the contact rectangle inside the leaf embedded in `checked_parent`
    // while retaining the original child producer inputs (`leaf_cells`, `leaf_pub`, `leaf_id`).
    let mut mutated_parent: Library = build_decode::decode(&parent_lib_bytes).unwrap();
    let embedded_leaf = mutated_parent
        .cells
        .iter_mut()
        .find(|c| c.name == "checked_leaf")
        .unwrap();
    let Some(cell::Body::Geometry(geom)) = &mut embedded_leaf.body else {
        panic!("expected Geometry body");
    };
    let contact = geom
        .shapes
        .iter_mut()
        .find(|sh| sh.layer == "contact")
        .unwrap();
    contact.rect = MessageField::some(rect_msg(105, 100, 225, 220));
    let mutated_parent_cells = dir.write(
        "mutated_parent_cells.binpb",
        &mutated_parent.encode_to_vec(),
    );

    let bad_cand = dir.path_of("bad_cand.binpb");
    let bad_rep = dir.path_of("bad_rep.binpb");
    let bad_pub = dir.path_of("bad_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={mutated_parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/checked_parent:checked_parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--candidate={bad_cand}"),
        format!("--report={bad_rep}"),
    ])
    .unwrap();
    let rep: InterfaceReport = build_decode::decode(&std::fs::read(&bad_rep).unwrap()).unwrap();
    assert!(rep.checked);
    assert!(!rep.passed);
    assert!(
        rep.entries.iter().any(|e| {
            e.key == "child:embedded_fingerprint:X1"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                && e.diagnostics
                    .iter()
                    .any(|d| d.message.contains("cell_fingerprint"))
        }),
        "expected embedded child fingerprint violation, got: {:?}",
        rep.entries
    );

    // `validate` rejects the failed emit outputs.
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={bad_cand}"),
            format!("--report={bad_rep}"),
            format!("--cells={mutated_parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            child_arg.clone(),
            format!("--output={bad_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&bad_pub).exists());

    // Even if a forged report claims `passed = true` with cleared entries for
    // the mutated parent, `validate` independently rejects the embedded child
    // fingerprint mismatch.
    let mut forged_rep = rep;
    forged_rep.passed = true;
    forged_rep.entries.clear();
    let forged_rep_path = dir.write("forged_rep.binpb", &forged_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={bad_cand}"),
        format!("--report={forged_rep_path}"),
        format!("--cells={mutated_parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        child_arg.clone(),
        format!("--output={bad_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("cell_fingerprint"), "unexpected error: {err}");
    assert!(!Path::new(&bad_pub).exists());

    // Subcell traversal: placing the mutated leaf inside a `subcell = true`
    // cell is caught by both `emit` and `validate`.
    let subcell_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "checked_parent".to_string(),
        cells: vec![
            mutated_parent
                .cells
                .iter()
                .find(|c| c.name == "checked_leaf")
                .unwrap()
                .clone(),
            Cell {
                name: "sub_holder".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    subcell: true,
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "checked_leaf".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "checked_parent".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![
                        Shape {
                            layer: "m1".to_string(),
                            rect: MessageField::some(rect_msg(0, 0, 500, 500)),
                            net: "a".to_string(),
                            ..Default::default()
                        },
                        Shape {
                            layer: "m1".to_string(),
                            rect: MessageField::some(rect_msg(500, 0, 1000, 500)),
                            net: "y".to_string(),
                            ..Default::default()
                        },
                    ],
                    placements: vec![Placement {
                        name: "S1".to_string(),
                        cell: "sub_holder".to_string(),
                        ..Default::default()
                    }],
                    pins: vec![
                        Pin {
                            layer: "m1".to_string(),
                            rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                            net: "a".to_string(),
                            ..Default::default()
                        },
                        Pin {
                            layer: "m1".to_string(),
                            rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                            net: "y".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let sub_cells = dir.write("sub_cells.binpb", &subcell_lib.encode_to_vec());
    let sub_cand = dir.path_of("sub_cand.binpb");
    let sub_rep = dir.path_of("sub_rep.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={sub_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/checked_parent:checked_parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--candidate={sub_cand}"),
        format!("--report={sub_rep}"),
    ])
    .unwrap();
    let sub_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&sub_rep).unwrap()).unwrap();
    assert!(!sub_report.passed);
    assert!(
        sub_report
            .entries
            .iter()
            .any(|e| e.key == "child:embedded_fingerprint:X1")
    );

    // Duplicate non-subcell instance names placed across two subcells fail
    // both `emit` and `validate`.
    let dup_subcell_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "checked_parent".to_string(),
        cells: vec![
            leaf_lib.cells[0].clone(),
            Cell {
                name: "sub_a".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    subcell: true,
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "checked_leaf".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "sub_b".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    subcell: true,
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "checked_leaf".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "checked_parent".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![
                        Shape {
                            layer: "m1".to_string(),
                            rect: MessageField::some(rect_msg(0, 0, 500, 500)),
                            net: "a".to_string(),
                            ..Default::default()
                        },
                        Shape {
                            layer: "m1".to_string(),
                            rect: MessageField::some(rect_msg(500, 0, 1000, 500)),
                            net: "y".to_string(),
                            ..Default::default()
                        },
                    ],
                    placements: vec![
                        Placement {
                            name: "SA".to_string(),
                            cell: "sub_a".to_string(),
                            ..Default::default()
                        },
                        Placement {
                            name: "SB".to_string(),
                            cell: "sub_b".to_string(),
                            x: 2000,
                            ..Default::default()
                        },
                    ],
                    pins: vec![
                        Pin {
                            layer: "m1".to_string(),
                            rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                            net: "a".to_string(),
                            ..Default::default()
                        },
                        Pin {
                            layer: "m1".to_string(),
                            rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                            net: "y".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let dup_sub_cells = dir.write("dup_sub_cells.binpb", &dup_subcell_lib.encode_to_vec());
    let dup_sub_cand = dir.path_of("dup_sub_cand.binpb");
    let dup_sub_rep = dir.path_of("dup_sub_rep.binpb");
    let dup_sub_pub = dir.path_of("dup_sub_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={dup_sub_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/checked_parent:checked_parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--candidate={dup_sub_cand}"),
        format!("--report={dup_sub_rep}"),
    ])
    .unwrap();
    let dup_sub_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&dup_sub_rep).unwrap()).unwrap();
    assert!(!dup_sub_report.passed);
    assert!(
        dup_sub_report
            .entries
            .iter()
            .any(|e| e.key == "child:duplicate_placed:X1")
    );
    let mut forged_dup_sub = dup_sub_report;
    forged_dup_sub.passed = true;
    forged_dup_sub.entries.clear();
    let forged_dup_sub_rep = dir.write("forged_dup_sub.binpb", &forged_dup_sub.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={dup_sub_cand}"),
        format!("--report={forged_dup_sub_rep}"),
        format!("--cells={dup_sub_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        child_arg,
        format!("--output={dup_sub_pub}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("duplicate non-subcell"),
        "unexpected error: {err}"
    );
}

#[test]
fn occurrence_bindings_reject_duplicates_phantoms_renames_and_swapped_fields() {
    let dir = TempDir::new("occurrence_bindings");
    let leaf_bytes = simple_library("stage", "sky130A", false, vec![port::Edge::LEFT]);
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_bytes);
    let leaf_circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("stage", &[("a", "sig"), ("y", "sig")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("stage", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    // Two distinct checked policies on identical geometry for swap testing.
    let p1 = dir.write("p1.binpb", &authored_policy(false, true, Some(500)));
    let p2 = dir.write("p2.binpb", &authored_policy(true, true, Some(500)));
    let (c1_cand, c1_rep, c1_pub, c1_id) = (
        dir.path_of("c1_cand.binpb"),
        dir.path_of("c1_rep.binpb"),
        dir.path_of("c1_pub.binpb"),
        dir.path_of("c1_id.binpb"),
    );
    let (c2_cand, c2_rep, c2_pub, c2_id) = (
        dir.path_of("c2_cand.binpb"),
        dir.path_of("c2_rep.binpb"),
        dir.path_of("c2_pub.binpb"),
        dir.path_of("c2_id.binpb"),
    );
    for (label, policy, cand, rep, pub_out, id_out) in [
        (
            "@@//blocks/stage:strict",
            &p1,
            &c1_cand,
            &c1_rep,
            &c1_pub,
            &c1_id,
        ),
        (
            "@@//blocks/stage:relaxed",
            &p2,
            &c2_cand,
            &c2_rep,
            &c2_pub,
            &c2_id,
        ),
    ] {
        run(&[
            s("emit"),
            format!("--cells={leaf_cells}"),
            format!("--circuit={leaf_circuit}"),
            format!("--bindings={leaf_bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--target-label={label}"),
            s("--pdk=sky130A"),
            format!("--authored-interface={policy}"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
        ])
        .unwrap();
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={leaf_cells}"),
            format!("--circuit={leaf_circuit}"),
            format!("--authored-interface={policy}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={leaf_bindings}"),
            format!("--output={pub_out}"),
            format!("--output-identity={id_out}"),
        ])
        .unwrap();
    }

    let parent_cells = dir.write(
        "parent_cells.binpb",
        &parent_library_with_children(
            "parent",
            "sky130A",
            false,
            &[&leaf_bytes],
            &[("X1", "stage"), ("X2", "stage")],
        ),
    );
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances(
            "parent",
            &[("a", "sig"), ("y", "sig")],
            &[("X1", "stage"), ("X2", "stage")],
        ),
    );
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );
    let child_first =
        format!("--child=first|{leaf_cells}|{c1_pub}|{c1_id}|@@//blocks/stage:strict");
    let child_second =
        format!("--child=second|{leaf_cells}|{c2_pub}|{c2_id}|@@//blocks/stage:relaxed");

    // 1. Duplicate instance entries in SchematicBindings fail both emit and validate.
    let dup_bindings = dir.write(
        "dup_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[("X1", "first"), ("X1", "first"), ("X2", "second")],
        ),
    );
    let dup_cand = dir.path_of("dup_cand.binpb");
    let dup_rep = dir.path_of("dup_rep.binpb");
    let dup_pub = dir.path_of("dup_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={dup_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        child_first.clone(),
        child_second.clone(),
        format!("--candidate={dup_cand}"),
        format!("--report={dup_rep}"),
    ])
    .unwrap();
    let dup_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&dup_rep).unwrap()).unwrap();
    assert!(!dup_report.passed);
    assert!(
        dup_report
            .entries
            .iter()
            .any(|e| e.key == "bindings:duplicate_instance:X1")
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={dup_cand}"),
            format!("--report={dup_rep}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={dup_bindings}"),
            child_first.clone(),
            child_second.clone(),
            format!("--output={dup_pub}"),
        ])
        .is_err()
    );
    let mut forged_dup = dup_report;
    forged_dup.passed = true;
    forged_dup.entries.clear();
    let forged_dup_rep = dir.write("forged_dup_rep.binpb", &forged_dup.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={dup_cand}"),
        format!("--report={forged_dup_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={dup_bindings}"),
        child_first.clone(),
        child_second.clone(),
        format!("--output={dup_pub}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("duplicate instance"),
        "unexpected error: {err}"
    );

    // 2. Phantom instance entries in SchematicBindings fail both emit and validate.
    let phantom_bindings = dir.write(
        "phantom_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[("X1", "first"), ("X2", "second"), ("X_PHANTOM", "first")],
        ),
    );
    let ph_cand = dir.path_of("ph_cand.binpb");
    let ph_rep = dir.path_of("ph_rep.binpb");
    let ph_pub = dir.path_of("ph_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={phantom_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        child_first.clone(),
        child_second.clone(),
        format!("--candidate={ph_cand}"),
        format!("--report={ph_rep}"),
    ])
    .unwrap();
    let ph_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&ph_rep).unwrap()).unwrap();
    assert!(!ph_report.passed);
    assert!(
        ph_report
            .entries
            .iter()
            .any(|e| e.key == "bindings:phantom_instance:X_PHANTOM")
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={ph_cand}"),
            format!("--report={ph_rep}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={phantom_bindings}"),
            child_first.clone(),
            child_second.clone(),
            format!("--output={ph_pub}"),
        ])
        .is_err()
    );
    let mut forged_ph = ph_report;
    forged_ph.passed = true;
    let forged_ph_rep = dir.write("forged_ph_rep.binpb", &forged_ph.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={ph_cand}"),
        format!("--report={forged_ph_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={phantom_bindings}"),
        child_first.clone(),
        child_second.clone(),
        format!("--output={ph_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("X_PHANTOM"), "unexpected error: {err}");

    // 3. Emit cleanly with exact bindings, then verify validate rejects:
    //    (a) renaming X1 -> never_existed in --bindings,
    //    (b) swapping X1/X2 field assignments on identical geometry via bindings_digest,
    //    (c) omitting --bindings altogether.
    let good_bindings = dir.write(
        "good_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[("X1", "first"), ("X2", "second")],
        ),
    );
    let good_cand = dir.path_of("good_cand.binpb");
    let good_rep = dir.path_of("good_rep.binpb");
    let good_pub = dir.path_of("good_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={good_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        child_first.clone(),
        child_second.clone(),
        format!("--candidate={good_cand}"),
        format!("--report={good_rep}"),
    ])
    .unwrap();
    let good_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&good_rep).unwrap()).unwrap();
    assert!(good_report.passed);
    assert_eq!(good_report.bindings_digest.len(), 64);

    // (a) Renaming X1 -> never_existed is rejected by validate (both via
    // bindings_digest AND via 1-to-1 placed-instance cross-check if forged).
    let renamed_bytes = simple_bindings(
        "parent",
        &[("a", false, "sig"), ("y", false, "sig")],
        &[("never_existed", "first"), ("X2", "second")],
    );
    let renamed_bindings = dir.write("renamed_bindings.binpb", &renamed_bytes);
    let err = run(&[
        s("validate"),
        format!("--candidate={good_cand}"),
        format!("--report={good_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={renamed_bindings}"),
        child_first.clone(),
        child_second.clone(),
        format!("--output={good_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("bindings_digest"), "unexpected error: {err}");

    let mut forged_renamed = good_report.clone();
    forged_renamed.bindings_digest = sha256_hex(&renamed_bytes);
    let forged_renamed_rep = dir.write("forged_renamed_rep.binpb", &forged_renamed.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={good_cand}"),
        format!("--report={forged_renamed_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={renamed_bindings}"),
        child_first.clone(),
        child_second.clone(),
        format!("--output={good_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("never_existed"), "unexpected error: {err}");

    // (b) Swapping occurrence field assignments on identical geometry is
    // rejected via `bindings_digest`.
    let swapped_bindings = dir.write(
        "swapped_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[("X1", "second"), ("X2", "first")],
        ),
    );
    let err = run(&[
        s("validate"),
        format!("--candidate={good_cand}"),
        format!("--report={good_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={swapped_bindings}"),
        child_first.clone(),
        child_second.clone(),
        format!("--output={good_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("bindings_digest"), "unexpected error: {err}");

    // (c) Omitting --bindings in validate is rejected.
    let err = run(&[
        s("validate"),
        format!("--candidate={good_cand}"),
        format!("--report={good_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        child_first,
        child_second,
        format!("--output={good_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("--bindings"), "unexpected error: {err}");
    assert!(!Path::new(&good_pub).exists());
}

#[test]
fn declarations_digest_and_interface_digest_invariant_under_region_subdivision() {
    let dir = TempDir::new("region_subdivision_invariance");
    // Leaf matching checked_leaf's `d`, `g`, `s` ports with first slab [400, 680].
    let leaf_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "checked_leaf".to_string(),
        cells: vec![Cell {
            name: "checked_leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    Shape {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(400, 565, 680, 1770)),
                        net: "d".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(-135, -1045, 145, -455)),
                        net: "g".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(1080, -1045, 1360, 1770)),
                        net: "s".to_string(),
                        ..Default::default()
                    },
                ],
                pins: vec![
                    Pin {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(400, 565, 680, 1770)),
                        net: "d".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(-135, -1045, 145, -455)),
                        net: "g".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m3".to_string(),
                        rect: MessageField::some(rect_msg(1080, -1045, 1360, 1770)),
                        net: "s".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_lib.encode_to_vec());
    let leaf_circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("checked_leaf", &[("d", ""), ("g", ""), ("s", "")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings(
            "checked_leaf",
            &[("d", false, ""), ("g", false, ""), ("s", false, "")],
            &[],
        ),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    let build_authored = |d_slabs: Vec<RegionSlab>| -> PhysicalInterface {
        PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            ports: vec![
                InterfacePort {
                    name: "d".to_string(),
                    single_unnamed_pin: true,
                    pins: vec![InterfacePin {
                        key: String::new(),
                        layer: "m3".to_string(),
                        region: MessageField::some(CanonicalRegion {
                            slabs: d_slabs,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                InterfacePort {
                    name: "g".to_string(),
                    single_unnamed_pin: true,
                    pins: vec![InterfacePin {
                        key: String::new(),
                        layer: "m3".to_string(),
                        region: MessageField::some(CanonicalRegion {
                            slabs: vec![RegionSlab {
                                x0: -135,
                                x1: 145,
                                y_intervals: vec![ProtoYInterval {
                                    y0: -1045,
                                    y1: -455,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                InterfacePort {
                    name: "s".to_string(),
                    single_unnamed_pin: true,
                    pins: vec![InterfacePin {
                        key: String::new(),
                        layer: "m3".to_string(),
                        region: MessageField::some(CanonicalRegion {
                            slabs: vec![RegionSlab {
                                x0: 1080,
                                x1: 1360,
                                y_intervals: vec![ProtoYInterval {
                                    y0: -1045,
                                    y1: 1770,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    };

    let unsplit = build_authored(vec![RegionSlab {
        x0: 400,
        x1: 680,
        y_intervals: vec![ProtoYInterval {
            y0: 565,
            y1: 1770,
            ..Default::default()
        }],
        ..Default::default()
    }]);
    let split_at_540 = build_authored(vec![
        RegionSlab {
            x0: 400,
            x1: 540,
            y_intervals: vec![ProtoYInterval {
                y0: 565,
                y1: 1770,
                ..Default::default()
            }],
            ..Default::default()
        },
        RegionSlab {
            x0: 540,
            x1: 680,
            y_intervals: vec![ProtoYInterval {
                y0: 565,
                y1: 1770,
                ..Default::default()
            }],
            ..Default::default()
        },
    ]);

    let run_both = |tag: &str, authored: &PhysicalInterface| -> PhysicalInterface {
        let authored_path = dir.write(&format!("{tag}_in.binpb"), &authored.encode_to_vec());
        let cand = dir.path_of(&format!("{tag}_cand.binpb"));
        let rep = dir.path_of(&format!("{tag}_rep.binpb"));
        let pub_out = dir.path_of(&format!("{tag}_pub.binpb"));
        run(&[
            s("emit"),
            format!("--cells={leaf_cells}"),
            format!("--circuit={leaf_circuit}"),
            format!("--bindings={leaf_bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/checked_leaf:checked_leaf"),
            s("--pdk=gf180mcuD"),
            format!("--authored-interface={authored_path}"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
        ])
        .unwrap();
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={leaf_cells}"),
            format!("--circuit={leaf_circuit}"),
            format!("--authored-interface={authored_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={leaf_bindings}"),
            format!("--output={pub_out}"),
        ])
        .unwrap();
        build_decode::decode(&std::fs::read(&pub_out).unwrap()).unwrap()
    };

    let pub_unsplit = run_both("unsplit", &unsplit);
    let pub_split = run_both("split", &split_at_540);
    assert_eq!(
        pub_unsplit
            .identity
            .as_option()
            .unwrap()
            .declarations_digest,
        pub_split.identity.as_option().unwrap().declarations_digest,
        "equivalent region subdivision must preserve declarations_digest"
    );
    assert_eq!(
        interface_digest(&pub_unsplit),
        interface_digest(&pub_split),
        "equivalent region subdivision must preserve interface_digest"
    );
    assert!(physical_interface::same_public_interface(&pub_unsplit, &pub_split).unwrap());
}

#[test]
fn unused_checked_child_binding_publishes_cleanly_and_is_omitted_from_identity() {
    let dir = TempDir::new("unused_child_binding");
    let used_bytes = simple_library("used_leaf", "sky130A", false, vec![]);
    let unused_bytes = simple_library("unused_leaf", "sky130A", true, vec![]);
    let used_cells = dir.write("used_cells.binpb", &used_bytes);
    let unused_cells = dir.write("unused_cells.binpb", &unused_bytes);
    let used_circuit = dir.write(
        "used_circuit.binpb",
        &simple_package("used_leaf", &[("a", ""), ("y", "")]),
    );
    let unused_circuit = dir.write(
        "unused_circuit.binpb",
        &simple_package("unused_leaf", &[("a", ""), ("y", "")]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    let (u_cand, u_rep, u_pub, u_id) = (
        dir.path_of("u_cand.binpb"),
        dir.path_of("u_rep.binpb"),
        dir.path_of("u_pub.binpb"),
        dir.path_of("u_id.binpb"),
    );
    let (x_cand, x_rep, x_pub, x_id) = (
        dir.path_of("x_cand.binpb"),
        dir.path_of("x_rep.binpb"),
        dir.path_of("x_pub.binpb"),
        dir.path_of("x_id.binpb"),
    );
    let used_auth = dir.write(
        "used_auth.binpb",
        &authored_from_cells(&used_cells, &used_circuit),
    );
    let unused_auth = dir.write(
        "unused_auth.binpb",
        &authored_from_cells(&unused_cells, &unused_circuit),
    );
    for (cells, circuit, auth, label, cand, rep, pub_out, id_out) in [
        (
            &used_cells,
            &used_circuit,
            &used_auth,
            "@@//blocks/leaf:used",
            &u_cand,
            &u_rep,
            &u_pub,
            &u_id,
        ),
        (
            &unused_cells,
            &unused_circuit,
            &unused_auth,
            "@@//blocks/leaf:unused",
            &x_cand,
            &x_rep,
            &x_pub,
            &x_id,
        ),
    ] {
        run(&[
            s("emit"),
            s("--checked"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--target-label={label}"),
            s("--pdk=sky130A"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
        ])
        .unwrap();
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--output={pub_out}"),
            format!("--output-identity={id_out}"),
        ])
        .unwrap();
    }

    let parent_cells = dir.write(
        "parent_cells.binpb",
        &parent_library_with_children(
            "parent",
            "sky130A",
            false,
            &[&used_bytes],
            &[("X1", "used_leaf")],
        ),
    );
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances("parent", &[("a", ""), ("y", "")], &[("X1", "used_leaf")]),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, ""), ("y", false, "")],
            &[("X1", "used")],
        ),
    );
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );

    let used_arg = format!("--child=used|{used_cells}|{u_pub}|{u_id}|@@//blocks/leaf:used");
    let unused_arg = format!("--child=unused|{unused_cells}|{x_pub}|{x_id}|@@//blocks/leaf:unused");

    let p_cand = dir.path_of("p_cand.binpb");
    let p_rep = dir.path_of("p_rep.binpb");
    let p_pub = dir.path_of("p_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        used_arg.clone(),
        unused_arg.clone(),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
    ])
    .unwrap();
    let rep: InterfaceReport = build_decode::decode(&std::fs::read(&p_rep).unwrap()).unwrap();
    assert!(rep.checked);
    assert!(
        rep.passed,
        "unused child must not fail emit: {:?}",
        rep.entries
    );

    run(&[
        s("validate"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        used_arg.clone(),
        unused_arg.clone(),
        format!("--output={p_pub}"),
    ])
    .unwrap();
    let published: PhysicalInterface =
        build_decode::decode(&std::fs::read(&p_pub).unwrap()).unwrap();
    let child_ifaces = &published.identity.as_option().unwrap().child_interfaces;
    assert_eq!(child_ifaces.len(), 1);
    assert_eq!(child_ifaces[0].field, "used");
    assert_eq!(child_ifaces[0].target_label, "@@//blocks/leaf:used");

    // Duplicate --child flags for the same unused field are still rejected.
    assert!(
        run(&[
            s("emit"),
            s("--checked"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--bindings={parent_bindings}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/parent:parent"),
            s("--pdk=sky130A"),
            used_arg,
            unused_arg.clone(),
            unused_arg,
            format!("--candidate={p_cand}"),
            format!("--report={p_rep}"),
        ])
        .is_err()
    );
}

#[test]
fn unsupported_authored_versions_are_rejected_without_silently_downgrading() {
    let dir = TempDir::new("unsupported_versions");
    let cells = dir.write(
        "cells.binpb",
        &simple_library("leaf", "sky130A", false, vec![port::Edge::LEFT]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    // Explicit unsupported versions (999, 999) are preserved on candidate and
    // rejected in InterfaceReport and by validate.
    let mut future = authored_policy_msg(false, true, Some(500));
    future.format_version = 999;
    future.semantics_version = 999;
    let future_path = dir.write("future.binpb", &future.encode_to_vec());
    let cand = dir.path_of("future_cand.binpb");
    let rep = dir.path_of("future_rep.binpb");
    let pub_out = dir.path_of("future_pub.binpb");

    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--authored-interface={future_path}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();

    let emitted_cand: PhysicalInterface =
        build_decode::decode(&std::fs::read(&cand).unwrap()).unwrap();
    let emitted_rep: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert_eq!(emitted_cand.format_version, 999);
    assert_eq!(emitted_cand.semantics_version, 999);
    assert!(emitted_rep.checked);
    assert!(!emitted_rep.passed);
    let version_entry = emitted_rep
        .entries
        .iter()
        .find(|e| e.key == "structure:version")
        .expect("structure:version entry required");
    assert_eq!(
        version_entry.status,
        EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    assert!(
        version_entry
            .diagnostics
            .iter()
            .any(|d| d.message.contains("format_version 999"))
    );
    assert!(
        version_entry
            .diagnostics
            .iter()
            .any(|d| d.message.contains("semantics_version 999"))
    );

    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={future_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={bindings}"),
            format!("--output={pub_out}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&pub_out).exists());

    // Omitted (0) versions still default cleanly to current versions and publish.
    let mut zeroed = authored_policy_msg(false, true, Some(500));
    zeroed.format_version = 0;
    zeroed.semantics_version = 0;
    let zeroed_path = dir.write("zeroed.binpb", &zeroed.encode_to_vec());
    let z_cand = dir.path_of("z_cand.binpb");
    let z_rep = dir.path_of("z_rep.binpb");
    let z_pub = dir.path_of("z_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--authored-interface={zeroed_path}"),
        format!("--candidate={z_cand}"),
        format!("--report={z_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={z_cand}"),
        format!("--report={z_rep}"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={zeroed_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={bindings}"),
        format!("--output={z_pub}"),
    ])
    .unwrap();
    let z_published: PhysicalInterface =
        build_decode::decode(&std::fs::read(&z_pub).unwrap()).unwrap();
    assert_eq!(z_published.format_version, FORMAT_VERSION);
    assert_eq!(z_published.semantics_version, SEMANTICS_VERSION);
}

#[test]
fn undecodable_authored_interface_writes_failed_inspection_outputs_and_validate_rejects() {
    let dir = TempDir::new("undecodable_authored");
    let cells = dir.write(
        "cells.binpb",
        &simple_library("leaf", "sky130A", false, vec![port::Edge::LEFT]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    // Truncated/corrupt protobuf wire bytes (length-delimited tag with truncated varint).
    let corrupt_path = dir.write("corrupt_interface.binpb", &[0x0a, 0xff, 0xff, 0xff, 0xff]);
    let cand = dir.path_of("corrupt_cand.binpb");
    let rep = dir.path_of("corrupt_rep.binpb");
    let pub_out = dir.path_of("corrupt_pub.binpb");

    // `emit` exits cleanly and writes both inspection artifacts!
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--authored-interface={corrupt_path}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .expect("emit must write candidate and report even for undecodable authored bytes");

    let emitted_cand: PhysicalInterface =
        build_decode::decode(&std::fs::read(&cand).unwrap()).unwrap();
    let emitted_rep: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();

    assert!(emitted_cand.identity.as_option().unwrap().unchecked);
    assert_eq!(emitted_rep.identity, emitted_cand.identity);
    assert_eq!(
        emitted_cand
            .identity
            .as_option()
            .unwrap()
            .declarations_digest
            .len(),
        64
    );
    assert!(emitted_cand.outline.as_option().is_some());
    assert_eq!(emitted_cand.ports.len(), 2);
    assert_eq!(emitted_cand.port_groups.len(), 1);

    assert!(emitted_rep.checked);
    assert!(!emitted_rep.passed);
    assert_eq!(
        emitted_rep.candidate_digest,
        interface_digest(&emitted_cand)
    );
    assert!(
        emitted_rep.entries.iter().any(|e| {
            e.key == "structure:decode"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                && !e.diagnostics.is_empty()
        }),
        "expected structure:decode violation, got: {:?}",
        emitted_rep.entries
    );

    // `validate` refuses publication and writes nothing.
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={corrupt_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={bindings}"),
            format!("--output={pub_out}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&pub_out).exists());
}

#[test]
fn mismatched_pdk_descriptor_is_rejected_by_both_emit_and_validate() {
    let dir = TempDir::new("pdk_desc_mismatch");
    let gf_cells = dir.write(
        "gf_cells.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let leaf_auth = dir.write("leaf_auth.binpb", &authored_from_cells(&gf_cells, &circuit));
    let gf_desc = dir.write("gf_pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let sky_desc = dir.write("sky_pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));
    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");

    // 1. Passing SKY130 descriptor with GF180 cells and --pdk=gf180mcuD fails emit immediately.
    let err = run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={gf_cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={sky_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("sky130A") && err.contains("gf180mcuD"),
        "unexpected emit error: {err}"
    );
    assert!(!Path::new(&cand).exists());

    // 1b. Passing SKY130 descriptor AND --pdk=sky130A with GF180 cells also fails emit immediately.
    let err = run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={gf_cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={sky_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=sky130A"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("sky130A") && err.contains("gf180mcuD"),
        "unexpected emit error for mismatched cell library PDK: {err}"
    );
    assert!(!Path::new(&cand).exists());

    // Emit cleanly with matching GF180 descriptor.
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={gf_cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={gf_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();

    // 2. Passing SKY130 descriptor to validate fails both WITH and WITHOUT --pdk=gf180mcuD.
    let err = run(&[
        s("validate"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
        format!("--cells={gf_cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={sky_desc}"),
        format!("--bindings={bindings}"),
        s("--pdk=gf180mcuD"),
        format!("--output={pub_out}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("sky130A") && err.contains("gf180mcuD"),
        "unexpected validate error with --pdk: {err}"
    );
    let err = run(&[
        s("validate"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
        format!("--cells={gf_cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={sky_desc}"),
        format!("--bindings={bindings}"),
        format!("--output={pub_out}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("sky130A") && err.contains("gf180mcuD"),
        "unexpected validate error without --pdk: {err}"
    );
    assert!(!Path::new(&pub_out).exists());
}

#[test]
fn mismatched_package_top_and_library_top_fails_emit_and_validate() {
    let dir = TempDir::new("top_module_mismatch");
    let stage_cells = dir.write(
        "stage_cells.binpb",
        &simple_library("stage", "gf180mcuD", false, vec![]),
    );
    let stage_x2_circuit = dir.write(
        "stage_x2_circuit.binpb",
        &simple_package("stage_x2", &[("a", "sig"), ("y", "sig")]),
    );
    let stage_x2_bindings = dir.write(
        "stage_x2_bindings.binpb",
        &simple_bindings("stage_x2", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let stage_auth = dir.write(
        "stage_auth.binpb",
        &authored_from_cells(&stage_cells, &stage_x2_circuit),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");

    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={stage_cells}"),
        format!("--circuit={stage_x2_circuit}"),
        format!("--bindings={stage_x2_bindings}"),
        format!("--authored-interface={stage_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/stage:stage"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();

    let emitted_rep: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(emitted_rep.checked);
    assert!(!emitted_rep.passed);
    assert!(
        emitted_rep.entries.iter().any(|e| {
            e.key == "bindings:top_cell"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "expected bindings:top_cell violation, got: {:?}",
        emitted_rep.entries
    );

    // Normal validate fails on the failed report.
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={stage_cells}"),
            format!("--circuit={stage_x2_circuit}"),
            format!("--authored-interface={stage_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={stage_x2_bindings}"),
            format!("--output={pub_out}"),
        ])
        .is_err()
    );

    // Even with a forged passing report whose digests match `stage_x2_bindings`,
    // validate still rejects `bindings.module ("stage_x2") != tree.library().top ("stage")`.
    let mut forged_rep = emitted_rep;
    forged_rep.passed = true;
    forged_rep.entries.clear();
    let forged_rep_path = dir.write("forged_rep.binpb", &forged_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={cand}"),
        format!("--report={forged_rep_path}"),
        format!("--cells={stage_cells}"),
        format!("--circuit={stage_x2_circuit}"),
        format!("--authored-interface={stage_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={stage_x2_bindings}"),
        format!("--output={pub_out}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("stage_x2") && err.contains("stage"),
        "unexpected validate error: {err}"
    );
    assert!(!Path::new(&pub_out).exists());
}

#[test]
fn duplicate_circuit_instance_names_fail_emit_and_validate() {
    let dir = TempDir::new("dup_circuit_instance");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("sky130A", 5));

    // Build and validate a genuine checked child.
    let child_bytes = simple_library("child_mod", "sky130A", false, vec![]);
    let child_cells = dir.write("child_cells.binpb", &child_bytes);
    let child_circuit = dir.write(
        "child_circuit.binpb",
        &simple_package("child_mod", &[("a", ""), ("y", "")]),
    );
    let child_bindings = dir.write(
        "child_bindings.binpb",
        &simple_bindings("child_mod", &[("a", false, ""), ("y", false, "")], &[]),
    );
    let child_auth = dir.write(
        "child_auth.binpb",
        &authored_from_cells(&child_cells, &child_circuit),
    );
    let child_cand = dir.path_of("child_cand.binpb");
    let child_rep = dir.path_of("child_rep.binpb");
    let child_pub = dir.path_of("child_pub.binpb");
    let child_id = dir.path_of("child_id.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--bindings={child_bindings}"),
        format!("--authored-interface={child_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//pkg:child"),
        s("--pdk=sky130A"),
        format!("--candidate={child_cand}"),
        format!("--report={child_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={child_cand}"),
        format!("--report={child_rep}"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--authored-interface={child_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={child_bindings}"),
        format!("--output={child_pub}"),
        format!("--output-identity={child_id}"),
    ])
    .unwrap();

    // Parent places X1 once and binds X1 once, but module.instances duplicates X1.
    let parent_cells = dir.write(
        "parent_cells.binpb",
        &parent_library_with_children(
            "parent_mod",
            "sky130A",
            false,
            &[&child_bytes],
            &[("X1", "child_mod")],
        ),
    );
    let dup_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances(
            "parent_mod",
            &[("a", ""), ("y", "")],
            &[("X1", "child_mod"), ("X1", "child_mod")],
        ),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent_mod",
            &[("a", false, ""), ("y", false, "")],
            &[("X1", "stage")],
        ),
    );
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &dup_circuit),
    );
    let parent_cand = dir.path_of("parent_cand.binpb");
    let parent_rep = dir.path_of("parent_rep.binpb");
    let parent_pub = dir.path_of("parent_pub.binpb");
    let child_arg = format!("--child=stage|{child_cells}|{child_pub}|{child_id}|@@//pkg:child");

    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={dup_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//pkg:parent"),
        s("--pdk=sky130A"),
        child_arg.clone(),
        format!("--candidate={parent_cand}"),
        format!("--report={parent_rep}"),
    ])
    .unwrap();

    let rep: InterfaceReport = build_decode::decode(&std::fs::read(&parent_rep).unwrap()).unwrap();
    assert!(rep.checked);
    assert!(!rep.passed);
    assert!(
        rep.entries.iter().any(|e| {
            e.key == "circuit:duplicate_instance:X1"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "expected circuit:duplicate_instance:X1 violation, got: {:?}",
        rep.entries
    );

    assert!(
        run(&[
            s("validate"),
            format!("--candidate={parent_cand}"),
            format!("--report={parent_rep}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={dup_circuit}"),
            format!("--authored-interface={parent_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            child_arg,
            format!("--output={parent_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&parent_pub).exists());
}

#[test]
fn checked_multi_pin_port_without_requirements_fails_emit_and_validate() {
    let dir = TempDir::new("multi_pin_policy");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let cells = dir.write(
        "leaf_cells.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("leaf", &[("a", ""), ("y", "")]),
    );
    let bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, ""), ("y", false, "")], &[]),
    );

    // Authored checked interface splits port `a` into 2 named pins with NO requirements.
    let two_pin_no_req = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![
            InterfacePort {
                name: "a".to_string(),
                single_unnamed_pin: false,
                pins: vec![
                    InterfacePin {
                        key: "left".to_string(),
                        layer: "m1".to_string(),
                        region: MessageField::some(CanonicalRegion {
                            slabs: vec![RegionSlab {
                                x0: 0,
                                x1: 100,
                                y_intervals: vec![ProtoYInterval {
                                    y0: 0,
                                    y1: 200,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "right".to_string(),
                        layer: "m1".to_string(),
                        region: MessageField::some(CanonicalRegion {
                            slabs: vec![RegionSlab {
                                x0: 100,
                                x1: 200,
                                y_intervals: vec![ProtoYInterval {
                                    y0: 0,
                                    y1: 200,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(CanonicalRegion {
                        slabs: vec![RegionSlab {
                            x0: 800,
                            x1: 1000,
                            y_intervals: vec![ProtoYInterval {
                                y0: 0,
                                y1: 200,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let bad_authored = dir.write("two_pin_no_req.binpb", &two_pin_no_req.encode_to_vec());
    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");

    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={bad_authored}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();

    let emitted_rep: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(emitted_rep.checked);
    assert!(!emitted_rep.passed);
    assert!(
        emitted_rep.entries.iter().any(|e| {
            e.key == "structure:validate"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                && e.diagnostics
                    .iter()
                    .any(|d| d.message.contains("connect requirement"))
        }),
        "expected multi-pin connect requirement violation, got: {:?}",
        emitted_rep.entries
    );

    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={bad_authored}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={bindings}"),
            format!("--output={pub_out}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&pub_out).exists());

    // Adding a valid ConnectRequirement covering both pins passes both emit and validate!
    let mut with_req = two_pin_no_req;
    with_req.requirements.push(Requirement {
        port: "a".to_string(),
        origin: MessageField::some(RequirementOrigin {
            source: Some(requirement_origin::Source::Own(Box::default())),
            ..Default::default()
        }),
        kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
            form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
            pin_keys: vec!["left".to_string(), "right".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let good_authored = dir.write("two_pin_with_req.binpb", &with_req.encode_to_vec());
    let good_cand = dir.path_of("good_cand.binpb");
    let good_rep = dir.path_of("good_rep.binpb");
    let good_pub = dir.path_of("good_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={good_authored}"),
        format!("--candidate={good_cand}"),
        format!("--report={good_rep}"),
    ])
    .unwrap();
    let rep_ok: InterfaceReport = build_decode::decode(&std::fs::read(&good_rep).unwrap()).unwrap();
    assert!(rep_ok.checked && rep_ok.passed, "{:?}", rep_ok.entries);
    run(&[
        s("validate"),
        format!("--candidate={good_cand}"),
        format!("--report={good_rep}"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={good_authored}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={bindings}"),
        format!("--output={good_pub}"),
    ])
    .unwrap();
    assert!(Path::new(&good_pub).exists());
}

#[test]
fn checked_whole_forward_validates_against_placed_children_and_rejects_bogus_or_partial_forwards() {
    let dir = TempDir::new("whole_forward_validation");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    let slab = |x0: i64, x1: i64| {
        MessageField::some(CanonicalRegion {
            slabs: vec![RegionSlab {
                x0,
                x1,
                y_intervals: vec![ProtoYInterval {
                    y0: 0,
                    y1: 200,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        })
    };
    let make_two_pin_ports = |opt_right: bool| {
        vec![
            InterfacePort {
                name: "a".to_string(),
                single_unnamed_pin: false,
                pins: vec![
                    InterfacePin {
                        key: "left".to_string(),
                        layer: "m1".to_string(),
                        region: slab(0, 100),
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "right".to_string(),
                        layer: "m1".to_string(),
                        region: slab(100, 200),
                        optional_pin: opt_right,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: slab(800, 1000),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ]
    };

    // 1. Checked leaf with 2 active pins, no Connect, and a WholeForward naming a nonexistent
    //    child fails BOTH emit (passed = false, requirements:whole_forward:a) and validate
    //    (even if a forged report marks passed = true).
    let leaf_bytes = simple_library("leaf", "gf180mcuD", false, vec![]);
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_bytes);
    let leaf_circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("leaf", &[("a", ""), ("y", "")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, ""), ("y", false, "")], &[]),
    );

    let leaf_bogus_wf = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: make_two_pin_ports(false),
        requirements: vec![Requirement {
            port: "a".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X_NO_SUCH_CHILD".to_string(),
                    child_port: "a".to_string(),
                    pin_keys: vec!["left".to_string(), "right".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_bogus_path = dir.write("leaf_bogus_wf.binpb", &leaf_bogus_wf.encode_to_vec());
    let cand = dir.path_of("leaf_bogus_cand.binpb");
    let rep = dir.path_of("leaf_bogus_rep.binpb");
    let pub_out = dir.path_of("leaf_bogus_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={leaf_bogus_path}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();
    let emitted_rep: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(emitted_rep.checked);
    assert!(!emitted_rep.passed);
    assert!(
        emitted_rep.entries.iter().any(|e| {
            e.key == "requirements:whole_forward:a"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                && e.diagnostics
                    .iter()
                    .any(|d| d.message.contains("X_NO_SUCH_CHILD"))
        }),
        "expected requirements:whole_forward:a violation, got: {:?}",
        emitted_rep.entries
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={leaf_cells}"),
            format!("--circuit={leaf_circuit}"),
            format!("--authored-interface={leaf_bogus_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={leaf_bindings}"),
            format!("--output={pub_out}"),
        ])
        .is_err()
    );
    // Even with a forged passing report, validate itself rejects the bogus WholeForward.
    let mut forged_rep = emitted_rep;
    forged_rep.passed = true;
    forged_rep.entries.clear();
    let forged_rep_path = dir.write("leaf_bogus_forged_rep.binpb", &forged_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={cand}"),
        format!("--report={forged_rep_path}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--authored-interface={leaf_bogus_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={leaf_bindings}"),
        format!("--output={pub_out}"),
    ])
    .unwrap_err();
    assert!(err.contains("X_NO_SUCH_CHILD"), "{err}");
    assert!(!Path::new(&pub_out).exists());

    // 2. Publish a genuine checked child with a 2-pin port `a` (one active, one optional)
    //    and a single-unnamed-pin port `y`.
    let child_authored = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: make_two_pin_ports(true),
        requirements: vec![Requirement {
            port: "a".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                pin_keys: vec!["left".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_authored_path = dir.write("child_authored.binpb", &child_authored.encode_to_vec());
    let c_cand = dir.path_of("c_cand.binpb");
    let c_rep = dir.path_of("c_rep.binpb");
    let c_pub = dir.path_of("c_pub.binpb");
    let c_id = dir.path_of("c_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={child_authored_path}"),
        format!("--candidate={c_cand}"),
        format!("--report={c_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={c_cand}"),
        format!("--report={c_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--authored-interface={child_authored_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={leaf_bindings}"),
        format!("--output={c_pub}"),
        format!("--output-identity={c_id}"),
    ])
    .unwrap();

    // 3. Hierarchical parent placing child `X1` (field `stage`):
    let parent_bytes = parent_library_with_children(
        "parent",
        "gf180mcuD",
        false,
        &[&leaf_bytes],
        &[("X1", "leaf")],
    );
    let parent_cells = dir.write("parent_cells.binpb", &parent_bytes);
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances("parent", &[("a", ""), ("y", "")], &[("X1", "leaf")]),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, ""), ("y", false, "")],
            &[("X1", "stage")],
        ),
    );
    let child_arg = format!("--child=stage|{leaf_cells}|{c_pub}|{c_id}|@@//blocks/leaf:leaf");

    // 3a. Valid WholeForward on both multi-pin `a` and single-unnamed-pin `y` passes emit and validate.
    let mut parent_wf_ports = make_two_pin_ports(true);
    for port in &mut parent_wf_ports {
        for pin in &mut port.pins {
            pin.origins
                .push(physical_interface_rust_proto::ledare::PinOrigin {
                    instance: "X1".to_string(),
                    port: port.name.clone(),
                    pin_key: pin.key.clone(),
                    ..Default::default()
                });
        }
    }
    let parent_valid_wf = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: parent_wf_ports,
        requirements: vec![
            Requirement {
                port: "a".to_string(),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: "X1".to_string(),
                        child_port: "a".to_string(),
                        pin_keys: vec!["left".to_string(), "right".to_string()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Requirement {
                port: "y".to_string(),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: "X1".to_string(),
                        child_port: "y".to_string(),
                        pin_keys: vec![String::new()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let p_ok_authored = dir.write("parent_valid_wf.binpb", &parent_valid_wf.encode_to_vec());
    let p_ok_cand = dir.path_of("p_ok_cand.binpb");
    let p_ok_rep = dir.path_of("p_ok_rep.binpb");
    let p_ok_pub = dir.path_of("p_ok_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--authored-interface={p_ok_authored}"),
        format!("--candidate={p_ok_cand}"),
        format!("--report={p_ok_rep}"),
    ])
    .unwrap();
    let rep_ok: InterfaceReport = build_decode::decode(&std::fs::read(&p_ok_rep).unwrap()).unwrap();
    assert!(rep_ok.checked && rep_ok.passed, "{:?}", rep_ok.entries);
    run(&[
        s("validate"),
        format!("--candidate={p_ok_cand}"),
        format!("--report={p_ok_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={p_ok_authored}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        child_arg.clone(),
        format!("--output={p_ok_pub}"),
    ])
    .unwrap();
    assert!(Path::new(&p_ok_pub).exists());

    // 3b. Partial WholeForward (covering only 1 of 2 pins), duplicate WholeForward on one port,
    //     mismatched optional_pin flag, and unknown child_port all fail emit and validate.
    let mut partial_wf = parent_valid_wf.clone();
    partial_wf.requirements[0].kind = Some(requirement::Kind::WholeForward(Box::new(
        WholeForwardRequirement {
            instance: "X1".to_string(),
            child_port: "a".to_string(),
            pin_keys: vec!["left".to_string()],
            ..Default::default()
        },
    )));
    let mut dup_wf = parent_valid_wf.clone();
    dup_wf
        .requirements
        .push(parent_valid_wf.requirements[0].clone());
    let mut mismatched_opt = parent_valid_wf.clone();
    mismatched_opt.ports[0].pins[1].optional_pin = false;
    let mut bad_child_port = parent_valid_wf;
    bad_child_port.requirements[0].kind = Some(requirement::Kind::WholeForward(Box::new(
        WholeForwardRequirement {
            instance: "X1".to_string(),
            child_port: "missing_port".to_string(),
            pin_keys: vec!["left".to_string(), "right".to_string()],
            ..Default::default()
        },
    )));

    for (tag, bad_iface) in [
        ("partial", partial_wf),
        ("dup", dup_wf),
        ("opt_mismatch", mismatched_opt),
        ("bad_child_port", bad_child_port),
    ] {
        let authored_path = dir.write(&format!("p_{tag}.binpb"), &bad_iface.encode_to_vec());
        let bad_cand = dir.path_of(&format!("p_{tag}_cand.binpb"));
        let bad_rep = dir.path_of(&format!("p_{tag}_rep.binpb"));
        let bad_pub = dir.path_of(&format!("p_{tag}_pub.binpb"));
        run(&[
            s("emit"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--bindings={parent_bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/parent:parent"),
            s("--pdk=gf180mcuD"),
            child_arg.clone(),
            format!("--authored-interface={authored_path}"),
            format!("--candidate={bad_cand}"),
            format!("--report={bad_rep}"),
        ])
        .unwrap();
        let rep_bad: InterfaceReport =
            build_decode::decode(&std::fs::read(&bad_rep).unwrap()).unwrap();
        assert!(
            rep_bad.checked && !rep_bad.passed,
            "{tag}: expected failed emit report, got {:?}",
            rep_bad.entries
        );
        assert!(
            run(&[
                s("validate"),
                format!("--candidate={bad_cand}"),
                format!("--report={bad_rep}"),
                format!("--cells={parent_cells}"),
                format!("--circuit={parent_circuit}"),
                format!("--authored-interface={authored_path}"),
                format!("--pdk-descriptor={pdk_desc}"),
                format!("--bindings={parent_bindings}"),
                child_arg.clone(),
                format!("--output={bad_pub}"),
            ])
            .is_err(),
            "{tag}: validate must reject invalid WholeForward"
        );
        assert!(!Path::new(&bad_pub).exists());
    }
}

#[test]
fn checked_port_with_can_leave_open_and_zero_pins_fails_emit_and_validate() {
    let dir = TempDir::new("zero_pin_open_port");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let cells = dir.write(
        "leaf_cells.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("leaf", &[("a", ""), ("y", "")]),
    );
    let bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, ""), ("y", true, "")], &[]),
    );

    let zero_pin_open = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![
            InterfacePort {
                name: "a".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(CanonicalRegion {
                        slabs: vec![RegionSlab {
                            x0: 0,
                            x1: 200,
                            y_intervals: vec![ProtoYInterval {
                                y0: 0,
                                y1: 200,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_string(),
                can_leave_open: true,
                single_unnamed_pin: false,
                pins: vec![],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let authored = dir.write("zero_pin_open.binpb", &zero_pin_open.encode_to_vec());
    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");

    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={authored}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();
    let emitted_rep: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(emitted_rep.checked);
    assert!(!emitted_rep.passed);
    assert!(
        emitted_rep.entries.iter().any(|e| {
            e.key == "structure:validate"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                && e.diagnostics
                    .iter()
                    .any(|d| d.message.contains("must export at least one physical pin"))
        }),
        "expected zero-pin violation, got: {:?}",
        emitted_rep.entries
    );

    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={authored}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={bindings}"),
            format!("--output={pub_out}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&pub_out).exists());
}

#[test]
fn impossible_mating_offer_and_invalid_pin_references_are_rejected() {
    let dir = TempDir::new("impossible_mating_and_refs");
    let cells = dir.write(
        "cells.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // 1. Mating offer whose designated strip does not reach the left cell outline (x0 = 400 vs 0).
    let mut bad_mating = authored_policy_msg(false, false, None);
    let reg_inner = Region::from_rects([Rect::new(400, 0, 600, 200)]).unwrap();
    bad_mating.ports[0].pins[0].region = MessageField::some(reg_inner.to_proto());
    bad_mating.ports[0].pins[0].designated = MessageField::some(DesignatedConductor {
        orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
        x0: 400,
        y0: 0,
        x1: 600,
        y1: 200,
        mating_ends: vec![MatingEnd {
            side: EnumValue::from(port::Edge::LEFT),
            continuable: false,
            ..Default::default()
        }],
        ..Default::default()
    });
    bad_mating.guarantees.push(Guarantee {
        kind: Some(guarantee::Kind::MatingOffer(Box::new(
            MatingOfferGuarantee {
                port: "a".to_string(),
                pin_key: String::new(),
                side: EnumValue::from(port::Edge::LEFT),
                continuable: false,
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let mating_path = dir.write("bad_mating.binpb", &bad_mating.encode_to_vec());
    let cand1 = dir.path_of("cand1.binpb");
    let rep1 = dir.path_of("rep1.binpb");
    let pub1 = dir.path_of("pub1.binpb");
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={mating_path}"),
        format!("--candidate={cand1}"),
        format!("--report={rep1}"),
    ])
    .unwrap();
    let r1: InterfaceReport = build_decode::decode(&std::fs::read(&rep1).unwrap()).unwrap();
    assert!(r1.checked && !r1.passed, "report should fail: {r1:?}");
    assert!(
        r1.entries.iter().any(|e| {
            e.key == "guarantee:mating_offer:a::left"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "expected violated mating_offer entry, got: {:?}",
        r1.entries
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand1}"),
            format!("--report={rep1}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={mating_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={bindings}"),
            format!("--output={pub1}"),
        ])
        .is_err()
    );

    // 2. Nonexistent PDK layer on a pin is rejected by both emit and validate.
    let mut bad_layer = authored_policy_msg(false, false, None);
    bad_layer.ports[1].pins[0].layer = "no_such_metal".to_string();
    let layer_path = dir.write("bad_layer.binpb", &bad_layer.encode_to_vec());
    let cand2 = dir.path_of("cand2.binpb");
    let rep2 = dir.path_of("rep2.binpb");
    let pub2 = dir.path_of("pub2.binpb");
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={layer_path}"),
        format!("--candidate={cand2}"),
        format!("--report={rep2}"),
    ])
    .unwrap();
    let r2: InterfaceReport = build_decode::decode(&std::fs::read(&rep2).unwrap()).unwrap();
    assert!(r2.checked && !r2.passed);
    assert!(
        r2.entries.iter().any(|e| e.key == "pin:layer:y:"
            && e.diagnostics
                .iter()
                .any(|d| d.message.contains("no_such_metal"))),
        "expected unknown layer violation, got: {:?}",
        r2.entries
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand2}"),
            format!("--report={rep2}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={layer_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={bindings}"),
            format!("--output={pub2}"),
        ])
        .is_err()
    );

    // 3. PinOrigin referencing a nonexistent child instance on a leaf is rejected.
    let mut bad_origin = authored_policy_msg(false, false, None);
    bad_origin.ports[1].pins[0]
        .origins
        .push(physical_interface_rust_proto::ledare::PinOrigin {
            instance: "X_NOPE".to_string(),
            port: "y".to_string(),
            pin_key: String::new(),
            ..Default::default()
        });
    let origin_path = dir.write("bad_origin.binpb", &bad_origin.encode_to_vec());
    let cand3 = dir.path_of("cand3.binpb");
    let rep3 = dir.path_of("rep3.binpb");
    let pub3 = dir.path_of("pub3.binpb");
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={origin_path}"),
        format!("--candidate={cand3}"),
        format!("--report={rep3}"),
    ])
    .unwrap();
    let r3: InterfaceReport = build_decode::decode(&std::fs::read(&rep3).unwrap()).unwrap();
    assert!(r3.checked && !r3.passed);
    assert!(
        r3.entries.iter().any(|e| e.key == "pin:origin:y:"
            && e.diagnostics.iter().any(|d| d.message.contains("X_NOPE"))),
        "expected unknown pin origin violation, got: {:?}",
        r3.entries
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand3}"),
            format!("--report={rep3}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--authored-interface={origin_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={bindings}"),
            format!("--output={pub3}"),
        ])
        .is_err()
    );
}

#[test]
fn unsupported_metal_and_mating_offer_on_missing_layer_are_rejected() {
    let dir = TempDir::new("unsupported_metal_layer");
    let cells = dir.write(
        "cells.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // Change port `a` from drawn `m1` to valid PDK metal `m4` (which has zero shapes in `leaf`),
    // and attach a left-edge mating offer on that nonexistent conductor.
    let mut bad_metal = authored_policy_msg(false, false, None);
    bad_metal.ports[0].pins[0].layer = "m4".to_string();
    bad_metal.ports[0].pins[0].designated = MessageField::some(DesignatedConductor {
        orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
        x0: 0,
        y0: 0,
        x1: 200,
        y1: 200,
        mating_ends: vec![MatingEnd {
            side: EnumValue::from(port::Edge::LEFT),
            continuable: false,
            ..Default::default()
        }],
        ..Default::default()
    });
    bad_metal.guarantees.push(Guarantee {
        kind: Some(guarantee::Kind::MatingOffer(Box::new(
            MatingOfferGuarantee {
                port: "a".to_string(),
                pin_key: String::new(),
                side: EnumValue::from(port::Edge::LEFT),
                continuable: false,
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let authored = dir.write("bad_metal.binpb", &bad_metal.encode_to_vec());
    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");

    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={authored}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();
    let report: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(
        report.checked && !report.passed,
        "report should fail: {report:?}"
    );
    assert!(
        report.entries.iter().any(|e| {
            e.key == "pin:support:a:"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "expected pin:support:a: violation, got: {:?}",
        report.entries
    );
    assert!(
        report.entries.iter().any(|e| {
            e.key == "guarantee:mating_offer:a::left"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "mating offer on unsupported metal must be marked violated, got: {:?}",
        report.entries
    );

    // Even with a forged passing report, validate itself rejects unsupported metal.
    let mut forged = report.clone();
    forged.passed = true;
    forged.entries.clear();
    let forged_rep = dir.write("forged_rep.binpb", &forged.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={cand}"),
        format!("--report={forged_rep}"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={authored}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={bindings}"),
        format!("--output={pub_out}"),
    ])
    .expect_err("validate must reject unsupported pin metal even with forged report");
    assert!(err.contains("not covered by drawn same-net metal"), "{err}");
    assert!(!Path::new(&pub_out).exists());
}

#[test]
fn whole_forward_rejects_wrong_net_and_mismatched_origins() {
    let dir = TempDir::new("whole_forward_wrong_net");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    let leaf_bytes = simple_library("leaf", "gf180mcuD", false, vec![]);
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_bytes);
    let leaf_circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("leaf", &[("a", ""), ("y", "")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, ""), ("y", false, "")], &[]),
    );
    let leaf_authored = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![
            InterfacePort {
                name: "a".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(0, 0, 200, 200)])
                            .unwrap()
                            .to_proto(),
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(800, 0, 1000, 200)])
                            .unwrap()
                            .to_proto(),
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let c_auth = dir.write("leaf_auth.binpb", &leaf_authored.encode_to_vec());
    let c_cand = dir.path_of("c_cand.binpb");
    let c_rep = dir.path_of("c_rep.binpb");
    let c_pub = dir.path_of("c_pub.binpb");
    let c_id = dir.path_of("c_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={c_auth}"),
        format!("--candidate={c_cand}"),
        format!("--report={c_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={c_cand}"),
        format!("--report={c_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--authored-interface={c_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={leaf_bindings}"),
        format!("--output={c_pub}"),
        format!("--output-identity={c_id}"),
    ])
    .unwrap();

    // Parent connects X1.a -> a and X1.y -> y.
    let parent_bytes = parent_library_with_children(
        "parent",
        "gf180mcuD",
        false,
        &[&leaf_bytes],
        &[("X1", "leaf")],
    );
    let parent_cells = dir.write("parent_cells.binpb", &parent_bytes);
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances("parent", &[("a", ""), ("y", "")], &[("X1", "leaf")]),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, ""), ("y", false, "")],
            &[("X1", "stage")],
        ),
    );
    let child_arg = format!("--child=stage|{leaf_cells}|{c_pub}|{c_id}|@@//blocks/leaf:leaf");

    // Case 1: Forward X1.y as parent port `a` even though circuit connects X1.y to `y`.
    let mut wrong_net = leaf_authored.clone();
    wrong_net.requirements.push(Requirement {
        port: "a".to_string(),
        kind: Some(requirement::Kind::WholeForward(Box::new(
            WholeForwardRequirement {
                instance: "X1".to_string(),
                child_port: "y".to_string(),
                pin_keys: vec![String::new()],
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let wn_auth = dir.write("wrong_net.binpb", &wrong_net.encode_to_vec());
    let wn_cand = dir.path_of("wn_cand.binpb");
    let wn_rep = dir.path_of("wn_rep.binpb");
    let wn_pub = dir.path_of("wn_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--authored-interface={wn_auth}"),
        format!("--candidate={wn_cand}"),
        format!("--report={wn_rep}"),
    ])
    .unwrap();
    let rep1: InterfaceReport = build_decode::decode(&std::fs::read(&wn_rep).unwrap()).unwrap();
    assert!(rep1.checked && !rep1.passed, "{:?}", rep1.entries);
    assert!(
        rep1.entries.iter().any(|e| {
            e.key == "requirements:whole_forward:a"
                && e.diagnostics
                    .iter()
                    .any(|d| d.message.contains("connects to net `y` instead of `a`"))
        }),
        "expected wrong-net whole_forward violation, got: {:?}",
        rep1.entries
    );
    let mut forged = rep1.clone();
    forged.passed = true;
    forged.entries.clear();
    let forged_path = dir.write("wn_forged.binpb", &forged.encode_to_vec());
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={wn_cand}"),
            format!("--report={forged_path}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={wn_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            child_arg.clone(),
            format!("--output={wn_pub}"),
        ])
        .is_err()
    );

    // Case 2: Forward X1.a as parent port `a` with mismatched requirement origin X1.y.
    let mut wrong_origin = leaf_authored.clone();
    wrong_origin.requirements.push(Requirement {
        port: "a".to_string(),
        origin: MessageField::some(RequirementOrigin {
            source: Some(requirement_origin::Source::Child(Box::new(
                physical_interface_rust_proto::ledare::ChildRequirementOrigin {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }),
        kind: Some(requirement::Kind::WholeForward(Box::new(
            WholeForwardRequirement {
                instance: "X1".to_string(),
                child_port: "a".to_string(),
                pin_keys: vec![String::new()],
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let wo_auth = dir.write("wrong_origin.binpb", &wrong_origin.encode_to_vec());
    let wo_cand = dir.path_of("wo_cand.binpb");
    let wo_rep = dir.path_of("wo_rep.binpb");
    let wo_pub = dir.path_of("wo_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--authored-interface={wo_auth}"),
        format!("--candidate={wo_cand}"),
        format!("--report={wo_rep}"),
    ])
    .unwrap();
    let rep2: InterfaceReport = build_decode::decode(&std::fs::read(&wo_rep).unwrap()).unwrap();
    assert!(rep2.checked && !rep2.passed, "{:?}", rep2.entries);
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={wo_cand}"),
            format!("--report={wo_rep}"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--authored-interface={wo_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            child_arg,
            format!("--output={wo_pub}"),
        ])
        .is_err()
    );
}

#[test]
fn invalid_straight_orientation_and_duplicate_mating_guarantees_fail_publication() {
    let dir = TempDir::new("orientation_and_dup_mating");
    let cells = dir.write(
        "cells.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // Base valid interface with a vertical bottom mating strip on `a` ([0, 200] x [0, 200]).
    let mut base = authored_policy_msg(false, false, None);
    base.ports[0].pins[0].designated = MessageField::some(DesignatedConductor {
        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
        x0: 0,
        y0: 0,
        x1: 200,
        y1: 200,
        mating_ends: vec![MatingEnd {
            side: EnumValue::from(port::Edge::BOTTOM),
            continuable: false,
            ..Default::default()
        }],
        ..Default::default()
    });
    base.guarantees.push(Guarantee {
        kind: Some(guarantee::Kind::MatingOffer(Box::new(
            MatingOfferGuarantee {
                port: "a".to_string(),
                pin_key: String::new(),
                side: EnumValue::from(port::Edge::BOTTOM),
                continuable: false,
                ..Default::default()
            },
        ))),
        ..Default::default()
    });

    // 1. Unknown straight_orientation enum value (78).
    let mut unknown_orient = base.clone();
    unknown_orient.ports[0].pins[0].straight_orientation = EnumValue::from(78);

    // 2. Contradictory horizontal straight_orientation paired with vertical mating strip.
    let mut contradictory_orient = base.clone();
    contradictory_orient.ports[0].pins[0].straight_orientation =
        EnumValue::from(Axis::AXIS_HORIZONTAL);

    // 3. Duplicate explicit MatingOffer guarantee.
    let mut dup_mating = base.clone();
    let offer_clone = dup_mating.guarantees[0].clone();
    dup_mating.guarantees.push(offer_clone);

    for (tag, iface) in [
        ("unknown_orient", unknown_orient),
        ("contradictory_orient", contradictory_orient),
        ("dup_mating", dup_mating),
    ] {
        let auth = dir.write(&format!("{tag}.binpb"), &iface.encode_to_vec());
        let cand = dir.path_of(&format!("{tag}_cand.binpb"));
        let rep = dir.path_of(&format!("{tag}_rep.binpb"));
        let pub_out = dir.path_of(&format!("{tag}_pub.binpb"));
        run(&[
            s("emit"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--bindings={bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/leaf:leaf"),
            s("--pdk=gf180mcuD"),
            format!("--authored-interface={auth}"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
        ])
        .unwrap();
        let report: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
        assert!(
            report.checked && !report.passed,
            "{tag}: {:?}",
            report.entries
        );
        assert!(
            run(&[
                s("validate"),
                format!("--candidate={cand}"),
                format!("--report={rep}"),
                format!("--cells={cells}"),
                format!("--circuit={circuit}"),
                format!("--authored-interface={auth}"),
                format!("--pdk-descriptor={pdk_desc}"),
                format!("--bindings={bindings}"),
                format!("--output={pub_out}"),
            ])
            .is_err(),
            "{tag}: validate must reject"
        );
    }
}

#[test]
fn whole_forward_requires_intact_transformed_geometry_and_pin_origin_containment() {
    let dir = TempDir::new("whole_forward_intact");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // Leaf with port `a` on m1 [0, 200] x [0, 200] (vertical designated conductor)
    // and port `y` on m1 [800, 1000] x [0, 200].
    let leaf_bytes = simple_library("leaf", "gf180mcuD", false, vec![]);
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_bytes);
    let leaf_circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("leaf", &[("a", ""), ("y", "")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, ""), ("y", false, "")], &[]),
    );
    let leaf_authored = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![
            InterfacePort {
                name: "a".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(0, 0, 200, 200)])
                            .unwrap()
                            .to_proto(),
                    ),
                    designated: MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        x0: 0,
                        y0: 0,
                        x1: 200,
                        y1: 200,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(800, 0, 1000, 200)])
                            .unwrap()
                            .to_proto(),
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let l_auth = dir.write("leaf_auth.binpb", &leaf_authored.encode_to_vec());
    let l_cand = dir.path_of("l_cand.binpb");
    let l_rep = dir.path_of("l_rep.binpb");
    let l_pub = dir.path_of("l_pub.binpb");
    let l_id = dir.path_of("l_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={l_auth}"),
        format!("--candidate={l_cand}"),
        format!("--report={l_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={l_cand}"),
        format!("--report={l_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--authored-interface={l_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={leaf_bindings}"),
        format!("--output={l_pub}"),
        format!("--output-identity={l_id}"),
    ])
    .unwrap();

    // Parent has own m4 metal on `a` ([0, 500] x [0, 500]) and places X1 at identity.
    let mut parent_lib: Library = build_decode::decode(&parent_library_with_children(
        "parent",
        "gf180mcuD",
        false,
        &[&leaf_bytes],
        &[("X1", "leaf")],
    ))
    .unwrap();
    for cell in &mut parent_lib.cells {
        if cell.name == "parent"
            && let Some(cell::Body::Geometry(geom)) = &mut cell.body
        {
            geom.shapes.push(Shape {
                layer: "m4".to_string(),
                rect: MessageField::some(rect_msg(0, 0, 500, 500)),
                net: "a".to_string(),
                ..Default::default()
            });
        }
    }
    let parent_cells = dir.write("parent_cells.binpb", &parent_lib.encode_to_vec());
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances("parent", &[("a", ""), ("y", "")], &[("X1", "leaf")]),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, ""), ("y", false, "")],
            &[("X1", "stage")],
        ),
    );
    let child_arg = format!("--child=stage|{leaf_cells}|{l_pub}|{l_id}|@@//blocks/leaf:leaf");

    // 1. Valid intact WholeForward preserves layer, region, straight_orientation, designated, and direct PinOrigin.
    let mut valid_wf = leaf_authored.clone();
    valid_wf.ports[0].pins[0]
        .origins
        .push(physical_interface_rust_proto::ledare::PinOrigin {
            instance: "X1".to_string(),
            port: "a".to_string(),
            pin_key: String::new(),
            ..Default::default()
        });
    valid_wf.requirements.push(Requirement {
        port: "a".to_string(),
        kind: Some(requirement::Kind::WholeForward(Box::new(
            WholeForwardRequirement {
                instance: "X1".to_string(),
                child_port: "a".to_string(),
                pin_keys: vec![String::new()],
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let ok_auth = dir.write("valid_wf.binpb", &valid_wf.encode_to_vec());
    let ok_cand = dir.path_of("ok_cand.binpb");
    let ok_rep = dir.path_of("ok_rep.binpb");
    let ok_pub = dir.path_of("ok_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--authored-interface={ok_auth}"),
        format!("--candidate={ok_cand}"),
        format!("--report={ok_rep}"),
    ])
    .unwrap();
    let rep_ok: InterfaceReport = build_decode::decode(&std::fs::read(&ok_rep).unwrap()).unwrap();
    assert!(rep_ok.checked && rep_ok.passed, "{:?}", rep_ok.entries);
    run(&[
        s("validate"),
        format!("--candidate={ok_cand}"),
        format!("--report={ok_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={ok_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        child_arg.clone(),
        format!("--output={ok_pub}"),
    ])
    .unwrap();

    // 2. Omitting --circuit from validate is unconditionally refused.
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={ok_cand}"),
            format!("--report={ok_rep}"),
            format!("--cells={parent_cells}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            child_arg.clone(),
            format!("--output={}", dir.path_of("no_ckt_pub.binpb")),
        ])
        .is_err()
    );

    // 3. WholeForward substituting parent m4 pin (wrong layer vs child m1) fails.
    let mut subst_layer = valid_wf.clone();
    subst_layer.ports[0].pins[0].layer = "m4".to_string();

    // 4. WholeForward shrinking the forwarded m1 region ([0, 200] -> [0, 10]) fails.
    let mut shrunk = valid_wf.clone();
    shrunk.ports[0].pins[0].region = MessageField::some(
        Region::from_rects([Rect::new(0, 0, 10, 200)])
            .unwrap()
            .to_proto(),
    );
    shrunk.ports[0].pins[0]
        .designated
        .as_option_mut()
        .unwrap()
        .x1 = 10;

    // 5. WholeForward dropping child designated metadata fails.
    let mut dropped_des = valid_wf.clone();
    dropped_des.ports[0].pins[0].designated = MessageField::none();

    // 6. Explicit PinOrigin(X1, a, "") attached to an unrelated parent m4 pin fails.
    let mut unrelated_origin = leaf_authored.clone();
    unrelated_origin.ports[0].pins[0].layer = "m4".to_string();
    unrelated_origin.ports[0].pins[0].origins.push(
        physical_interface_rust_proto::ledare::PinOrigin {
            instance: "X1".to_string(),
            port: "a".to_string(),
            pin_key: String::new(),
            ..Default::default()
        },
    );

    // 7. Explicit PinOrigin(X1, a, "") on m1 whose region excludes part of X1.a fails.
    let mut disjoint_origin = leaf_authored.clone();
    disjoint_origin.ports[0].pins[0].region = MessageField::some(
        Region::from_rects([Rect::new(250, 0, 450, 200)])
            .unwrap()
            .to_proto(),
    );
    disjoint_origin.ports[0].pins[0].designated = MessageField::none();
    disjoint_origin.ports[0].pins[0].origins.push(
        physical_interface_rust_proto::ledare::PinOrigin {
            instance: "X1".to_string(),
            port: "a".to_string(),
            pin_key: String::new(),
            ..Default::default()
        },
    );

    for (tag, bad) in [
        ("subst_layer", subst_layer),
        ("shrunk", shrunk),
        ("dropped_des", dropped_des),
        ("unrelated_origin", unrelated_origin),
        ("disjoint_origin", disjoint_origin),
    ] {
        let auth = dir.write(&format!("{tag}.binpb"), &bad.encode_to_vec());
        let cand = dir.path_of(&format!("{tag}_cand.binpb"));
        let rep = dir.path_of(&format!("{tag}_rep.binpb"));
        let pub_out = dir.path_of(&format!("{tag}_pub.binpb"));
        run(&[
            s("emit"),
            format!("--cells={parent_cells}"),
            format!("--circuit={parent_circuit}"),
            format!("--bindings={parent_bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/parent:parent"),
            s("--pdk=gf180mcuD"),
            child_arg.clone(),
            format!("--authored-interface={auth}"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
        ])
        .unwrap();
        let report: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
        assert!(
            report.checked && !report.passed,
            "{tag}: emit must fail, got {:?}",
            report.entries
        );
        // Even if report.passed is flipped to true, validate refuses publication.
        let mut flipped = report.clone();
        flipped.passed = true;
        flipped.entries.clear();
        let flipped_path = dir.write(&format!("{tag}_flipped.binpb"), &flipped.encode_to_vec());
        assert!(
            run(&[
                s("validate"),
                format!("--candidate={cand}"),
                format!("--report={flipped_path}"),
                format!("--cells={parent_cells}"),
                format!("--circuit={parent_circuit}"),
                format!("--authored-interface={auth}"),
                format!("--pdk-descriptor={pdk_desc}"),
                format!("--bindings={parent_bindings}"),
                child_arg.clone(),
                format!("--output={pub_out}"),
            ])
            .is_err(),
            "{tag}: validate must reject even with forged passing report"
        );
    }
}

#[test]
fn validate_rejects_flipped_boundary_report_opposite_mating_keys_and_i64_max_position() {
    let dir = TempDir::new("boundary_mating_keys_and_overflow");
    // Leaf with full-width horizontal m1 conductor on `a` ([0, 1000] x [0, 200])
    // and `y` ([500, 1000] x [250, 500]) so `a` can legally offer BOTH LEFT and RIGHT.
    let lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "leaf".to_string(),
        cells: vec![Cell {
            name: "leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 1000, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(500, 250, 1000, 500)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                pins: vec![
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 1000, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(500, 250, 1000, 500)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let cells = dir.write("cells.binpb", &lib.encode_to_vec());
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // 1. Opposite LEFT and RIGHT mating offers on one full-width conductor produce
    //    distinct report entry keys (`...:left` and `...:right`).
    let two_sided = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        port_groups: vec![PortGroup {
            name: "sig".to_string(),
            ports: vec!["a".to_string(), "y".to_string()],
            ..Default::default()
        }],
        ports: vec![
            InterfacePort {
                name: "a".to_string(),
                group: "sig".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(0, 0, 1000, 200)])
                            .unwrap()
                            .to_proto(),
                    ),
                    designated: MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        x0: 0,
                        y0: 0,
                        x1: 1000,
                        y1: 200,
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
            },
            InterfacePort {
                name: "y".to_string(),
                group: "sig".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(500, 250, 1000, 500)])
                            .unwrap()
                            .to_proto(),
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        guarantees: vec![
            Guarantee {
                kind: Some(guarantee::Kind::MatingOffer(Box::new(
                    MatingOfferGuarantee {
                        port: "a".to_string(),
                        pin_key: String::new(),
                        side: EnumValue::from(port::Edge::LEFT),
                        continuable: true,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Guarantee {
                kind: Some(guarantee::Kind::MatingOffer(Box::new(
                    MatingOfferGuarantee {
                        port: "a".to_string(),
                        pin_key: String::new(),
                        side: EnumValue::from(port::Edge::RIGHT),
                        continuable: true,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let ts_auth = dir.write("two_sided.binpb", &two_sided.encode_to_vec());
    let ts_cand = dir.path_of("ts_cand.binpb");
    let ts_rep = dir.path_of("ts_rep.binpb");
    let ts_pub = dir.path_of("ts_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={ts_auth}"),
        format!("--candidate={ts_cand}"),
        format!("--report={ts_rep}"),
    ])
    .unwrap();
    let rep_ts: InterfaceReport = build_decode::decode(&std::fs::read(&ts_rep).unwrap()).unwrap();
    assert!(rep_ts.checked && rep_ts.passed, "{:?}", rep_ts.entries);
    let keys: BTreeSet<&str> = rep_ts.entries.iter().map(|e| e.key.as_str()).collect();
    assert!(keys.contains("guarantee:mating_offer:a::left"), "{keys:?}");
    assert!(keys.contains("guarantee:mating_offer:a::right"), "{keys:?}");
    run(&[
        s("validate"),
        format!("--candidate={ts_cand}"),
        format!("--report={ts_rep}"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--authored-interface={ts_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={bindings}"),
        format!("--output={ts_pub}"),
    ])
    .unwrap();

    // 2. Flipping report.passed = true after boundary failure (missing port or wrong outline)
    //    is rejected both for contradictory report entries AND even if entries are cleared.
    let mut bad_outline = two_sided.clone();
    bad_outline.outline = MessageField::some(proto_rect(Rect::new(-100, 0, 1000, 500)));
    let mut missing_port = two_sided.clone();
    missing_port.ports.pop();
    for (tag, bad) in [("bad_outline", bad_outline), ("missing_port", missing_port)] {
        let auth = dir.write(&format!("{tag}.binpb"), &bad.encode_to_vec());
        let cand = dir.path_of(&format!("{tag}_cand.binpb"));
        let rep = dir.path_of(&format!("{tag}_rep.binpb"));
        run(&[
            s("emit"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--bindings={bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/leaf:leaf"),
            s("--pdk=gf180mcuD"),
            format!("--authored-interface={auth}"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
        ])
        .unwrap();
        let mut report: InterfaceReport =
            build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
        assert!(!report.passed);
        // Flip only report.passed = true leaving violation entries intact -> rejected.
        report.passed = true;
        let flipped_with_entries =
            dir.write(&format!("{tag}_flip1.binpb"), &report.encode_to_vec());
        assert!(
            run(&[
                s("validate"),
                format!("--candidate={cand}"),
                format!("--report={flipped_with_entries}"),
                format!("--cells={cells}"),
                format!("--circuit={circuit}"),
                format!("--authored-interface={auth}"),
                format!("--pdk-descriptor={pdk_desc}"),
                format!("--bindings={bindings}"),
                format!("--output={}", dir.path_of(&format!("{tag}_pub1.binpb"))),
            ])
            .is_err(),
            "{tag}: contradictory passed=true report must fail validate"
        );
        // Even clearing entries fails validate's independent boundary verification.
        report.entries.clear();
        let flipped_clean = dir.write(&format!("{tag}_flip2.binpb"), &report.encode_to_vec());
        assert!(
            run(&[
                s("validate"),
                format!("--candidate={cand}"),
                format!("--report={flipped_clean}"),
                format!("--cells={cells}"),
                format!("--circuit={circuit}"),
                format!("--authored-interface={auth}"),
                format!("--pdk-descriptor={pdk_desc}"),
                format!("--bindings={bindings}"),
                format!("--output={}", dir.path_of(&format!("{tag}_pub2.binpb"))),
            ])
            .is_err(),
            "{tag}: independent boundary check must fail validate"
        );
    }

    // 3. Saturating i64::MAX coordinate_nm vs i64::MAX coordinate_quarter_nm must NOT match.
    let mut overflow_pos = two_sided.clone();
    overflow_pos.landmarks.push(Landmark {
        name: "far".to_string(),
        axis: EnumValue::from(Axis::AXIS_VERTICAL),
        coordinate_quarter_nm: i64::MAX,
        ..Default::default()
    });
    overflow_pos.guarantees.push(Guarantee {
        kind: Some(guarantee::Kind::PublishedPosition(Box::new(
            PublishedPositionGuarantee {
                landmark: "far".to_string(),
                axis: EnumValue::from(Axis::AXIS_VERTICAL),
                coordinate_nm: i64::MAX,
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let ov_auth = dir.write("ov_pos.binpb", &overflow_pos.encode_to_vec());
    let ov_cand = dir.path_of("ov_cand.binpb");
    let ov_rep = dir.path_of("ov_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={ov_auth}"),
        format!("--candidate={ov_cand}"),
        format!("--report={ov_rep}"),
    ])
    .unwrap();
    let rep_ov: InterfaceReport = build_decode::decode(&std::fs::read(&ov_rep).unwrap()).unwrap();
    assert!(rep_ov.checked && !rep_ov.passed, "{:?}", rep_ov.entries);
    assert!(
        rep_ov.entries.iter().any(|e| {
            e.key == "guarantee:line_at:far"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "expected violated line_at:far entry, got: {:?}",
        rep_ov.entries
    );
}

#[test]
fn overlapping_pins_disconnected_pin_truncated_strip_empty_ports_undecodable_swapped_bindings_and_piped_child_labels()
 {
    let dir = TempDir::new("strict_pin_geometry_and_validation_invariants");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let leaf_bytes = simple_library("leaf", "gf180mcuD", false, vec![]);
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_bytes);
    let leaf_circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );

    // 1a. Overlapping same-layer pin interiors (`alpha` and `beta` on identical metal) fail.
    let mut overlap = authored_policy_msg(false, false, None);
    let pin_a = overlap.ports[0].pins[0].clone();
    overlap.ports[0].single_unnamed_pin = false;
    overlap.ports[0].pins = vec![
        InterfacePin {
            key: "alpha".to_string(),
            ..pin_a.clone()
        },
        InterfacePin {
            key: "beta".to_string(),
            ..pin_a
        },
    ];
    overlap.requirements.push(Requirement {
        port: "a".to_string(),
        origin: MessageField::some(RequirementOrigin {
            source: Some(requirement_origin::Source::Own(Box::default())),
            ..Default::default()
        }),
        kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
            form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
            pin_keys: vec!["alpha".to_string(), "beta".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    });

    // 1b. Disconnected two-component pin on `a` fails.
    let mut disconnected = authored_policy_msg(false, false, None);
    disconnected.ports[0].pins[0].region = MessageField::some(
        Region::from_rects([Rect::new(0, 0, 200, 80), Rect::new(0, 120, 200, 200)])
            .unwrap()
            .to_proto(),
    );

    // 1c. Truncated (non-maximal) designated strip [0, 200] x [0, 70] on [0, 200] x [0, 200] fails.
    let mut truncated_strip = authored_policy_msg(false, false, None);
    truncated_strip.ports[0].pins[0].designated = MessageField::some(DesignatedConductor {
        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
        x0: 0,
        y0: 0,
        x1: 200,
        y1: 70,
        mating_ends: vec![MatingEnd {
            side: EnumValue::from(port::Edge::BOTTOM),
            continuable: true,
            ..Default::default()
        }],
        ..Default::default()
    });

    for (tag, bad_iface) in [
        ("overlap", overlap),
        ("disconnected", disconnected),
        ("truncated_strip", truncated_strip),
    ] {
        let auth = dir.write(&format!("{tag}.binpb"), &bad_iface.encode_to_vec());
        let cand = dir.path_of(&format!("{tag}_cand.binpb"));
        let rep = dir.path_of(&format!("{tag}_rep.binpb"));
        run(&[
            s("emit"),
            format!("--cells={leaf_cells}"),
            format!("--circuit={leaf_circuit}"),
            format!("--bindings={leaf_bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/leaf:leaf"),
            s("--pdk=gf180mcuD"),
            format!("--authored-interface={auth}"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
        ])
        .unwrap();
        let report: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
        assert!(
            report.checked && !report.passed,
            "{tag}: {:?}",
            report.entries
        );
        assert!(
            run(&[
                s("validate"),
                format!("--candidate={cand}"),
                format!("--report={rep}"),
                format!("--cells={leaf_cells}"),
                format!("--circuit={leaf_circuit}"),
                format!("--authored-interface={auth}"),
                format!("--pdk-descriptor={pdk_desc}"),
                format!("--bindings={leaf_bindings}"),
                format!("--output={}", dir.path_of(&format!("{tag}_pub.binpb"))),
            ])
            .is_err(),
            "{tag}: validate must reject"
        );
    }

    // 2. Clearing candidate.ports and updating report.candidate_digest must NOT pass validate.
    let valid_auth = dir.write(
        "valid_leaf.binpb",
        &authored_policy_msg(false, false, None).encode_to_vec(),
    );
    let ok_cand = dir.path_of("ok_cand.binpb");
    let ok_rep = dir.path_of("ok_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={valid_auth}"),
        format!("--candidate={ok_cand}"),
        format!("--report={ok_rep}"),
    ])
    .unwrap();
    let mut cleared_cand: PhysicalInterface =
        build_decode::decode(&std::fs::read(&ok_cand).unwrap()).unwrap();
    cleared_cand.ports.clear();
    cleared_cand.port_groups.clear();
    cleared_cand.requirements.clear();
    cleared_cand.guarantees.clear();
    let cleared_cand_path = dir.write("cleared_cand.binpb", &cleared_cand.encode_to_vec());
    let mut cleared_rep: InterfaceReport =
        build_decode::decode(&std::fs::read(&ok_rep).unwrap()).unwrap();
    cleared_rep.candidate_digest = interface_digest(&cleared_cand);
    let cleared_rep_path = dir.write("cleared_rep.binpb", &cleared_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={cleared_cand_path}"),
        format!("--report={cleared_rep_path}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--authored-interface={valid_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={leaf_bindings}"),
        format!("--output={}", dir.path_of("cleared_pub.binpb")),
    ])
    .expect_err("empty candidate ports must be rejected by validate");
    assert!(err.contains("do not match schematic ports"), "{err}");

    // 3. Undecodable authored bytes (0xff) emit an unchecked candidate that cannot be
    //    published even when report.passed is flipped and entries are cleared.
    let bad_bytes = dir.write("undecodable.binpb", &[0xff]);
    let ud_cand = dir.path_of("ud_cand.binpb");
    let ud_rep = dir.path_of("ud_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={bad_bytes}"),
        format!("--candidate={ud_cand}"),
        format!("--report={ud_rep}"),
    ])
    .unwrap();
    let ud_cand_msg: PhysicalInterface =
        build_decode::decode(&std::fs::read(&ud_cand).unwrap()).unwrap();
    assert!(ud_cand_msg.identity.as_option().unwrap().unchecked);
    let mut ud_forged: InterfaceReport =
        build_decode::decode(&std::fs::read(&ud_rep).unwrap()).unwrap();
    ud_forged.passed = true;
    ud_forged.entries.clear();
    let ud_forged_path = dir.write("ud_forged.binpb", &ud_forged.encode_to_vec());
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={ud_cand}"),
            format!("--report={ud_forged_path}"),
            format!("--cells={leaf_cells}"),
            format!("--circuit={leaf_circuit}"),
            format!("--authored-interface={bad_bytes}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={leaf_bindings}"),
            format!("--output={}", dir.path_of("ud_pub.binpb")),
        ])
        .is_err()
    );

    // 4. Swapped occurrence bindings on two byte-identical children with different
    //    policies cannot publish even if report.bindings_digest is updated, AND
    //    `--child` supports `|` inside `target_label`.
    let c1_auth = dir.write(
        "c1_auth.binpb",
        &authored_policy_msg(false, false, None).encode_to_vec(),
    );
    let c2_auth = dir.write(
        "c2_auth.binpb",
        &authored_policy_msg(true, false, None).encode_to_vec(),
    );
    let c1_cand = dir.path_of("c1_cand.binpb");
    let c1_rep = dir.path_of("c1_rep.binpb");
    let c1_pub = dir.path_of("c1_pub.binpb");
    let c1_id = dir.path_of("c1_id.binpb");
    let c2_cand = dir.path_of("c2_cand.binpb");
    let c2_rep = dir.path_of("c2_rep.binpb");
    let c2_pub = dir.path_of("c2_pub.binpb");
    let c2_id = dir.path_of("c2_id.binpb");
    let piped_label = "@@//a:b|c";
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--target-label={piped_label}"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={c1_auth}"),
        format!("--candidate={c1_cand}"),
        format!("--report={c1_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={c1_cand}"),
        format!("--report={c1_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--authored-interface={c1_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={leaf_bindings}"),
        format!("--output={c1_pub}"),
        format!("--output-identity={c1_id}"),
    ])
    .unwrap();
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//a:second"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={c2_auth}"),
        format!("--candidate={c2_cand}"),
        format!("--report={c2_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={c2_cand}"),
        format!("--report={c2_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--authored-interface={c2_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={leaf_bindings}"),
        format!("--output={c2_pub}"),
        format!("--output-identity={c2_id}"),
    ])
    .unwrap();

    let parent_bytes = parent_library_with_children(
        "parent",
        "gf180mcuD",
        false,
        &[&leaf_bytes],
        &[("X1", "leaf"), ("X2", "leaf")],
    );
    let parent_cells = dir.write("parent_cells.binpb", &parent_bytes);
    let parent_circuit = dir.write(
        "parent_circuit.binpb",
        &package_with_instances(
            "parent",
            &[("a", "sig"), ("y", "sig")],
            &[("X1", "leaf"), ("X2", "leaf")],
        ),
    );
    let bindings_orig = dir.write(
        "bindings_orig.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, "sig"), ("y", false, "sig")],
            &[("X1", "first"), ("X2", "second")],
        ),
    );
    let bindings_swap_bytes = simple_bindings(
        "parent",
        &[("a", false, "sig"), ("y", false, "sig")],
        &[("X1", "second"), ("X2", "first")],
    );
    let bindings_swap = dir.write("bindings_swap.binpb", &bindings_swap_bytes);
    let p_auth = dir.write(
        "p_auth.binpb",
        &authored_policy_msg(false, false, None).encode_to_vec(),
    );
    let child1 = format!("--child=first|{leaf_cells}|{c1_pub}|{c1_id}|{piped_label}");
    let child2 = format!("--child=second|{leaf_cells}|{c2_pub}|{c2_id}|@@//a:second");
    let p_cand = dir.path_of("p_cand.binpb");
    let p_rep = dir.path_of("p_rep.binpb");
    let p_pub = dir.path_of("p_pub.binpb");

    // Emit and validate with piped target label succeed cleanly.
    run(&[
        s("emit"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={bindings_orig}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        child1.clone(),
        child2.clone(),
        format!("--authored-interface={p_auth}"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={p_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={bindings_orig}"),
        child1.clone(),
        child2.clone(),
        format!("--output={p_pub}"),
    ])
    .unwrap();

    // Swapping X1/X2 field assignments AND forging report.bindings_digest STILL fails
    // validate because candidate.declarations_digest is recomputed from current bindings.
    let mut forged_swap_rep: InterfaceReport =
        build_decode::decode(&std::fs::read(&p_rep).unwrap()).unwrap();
    let swap_msg: SchematicBindings = build_decode::decode(&bindings_swap_bytes).unwrap();
    forged_swap_rep.bindings_digest = sha256_hex(&canonical_bindings_bytes(&swap_msg));
    let forged_swap_path = dir.write("forged_swap.binpb", &forged_swap_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={p_cand}"),
        format!("--report={forged_swap_path}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--authored-interface={p_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={bindings_swap}"),
        child1,
        child2,
        format!("--output={}", dir.path_of("swap_pub.binpb")),
    ])
    .expect_err("swapped occurrence bindings must fail validate via declarations_digest");
    assert!(err.contains("declarations_digest"), "{err}");
}

#[test]
fn validate_reconstructs_authored_declarations_and_rejects_candidate_drift() {
    let dir = TempDir::new("candidate_drift");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let leaf_cells = dir.write(
        "leaf.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let leaf_circuit = dir.write(
        "leaf_ckt.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let authored_bytes = authored_policy(false, false, None);
    let leaf_auth = dir.write("leaf_auth.binpb", &authored_bytes);
    let cand = dir.path_of("leaf_cand.binpb");
    let rep = dir.path_of("leaf_rep.binpb");

    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={leaf_auth}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();

    // (a) Changing `can_leave_open` in the candidate and recomputing
    // `report.candidate_digest` while keeping the original `--authored-interface`
    // must be rejected by `validate`.
    let mut drifted_cand: PhysicalInterface =
        build_decode::decode(&std::fs::read(&cand).unwrap()).unwrap();
    drifted_cand.ports[1].can_leave_open = true;
    let drifted_cand_bytes = drifted_cand.encode_to_vec();
    let drifted_cand_path = dir.write("drifted_cand.binpb", &drifted_cand_bytes);
    let mut drifted_rep: InterfaceReport =
        build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    drifted_rep.candidate_digest = interface_digest(&drifted_cand);
    let drifted_rep_path = dir.write("drifted_rep.binpb", &drifted_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={drifted_cand_path}"),
        format!("--report={drifted_rep_path}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={}", dir.path_of("drifted_pub.binpb")),
    ])
    .expect_err("candidate contradicting authored declarations must fail validate");
    assert!(err.contains("normalized authored declarations"), "{err}");

    // (b) An invalid authored zero-width slab cannot be bypassed at validate by
    // repairing the candidate region and forging a passing report.
    let mut bad_authored = authored_policy_msg(false, false, None);
    bad_authored.ports[0].pins[0].region = MessageField::some(CanonicalRegion {
        slabs: vec![RegionSlab {
            x0: 100,
            x1: 100,
            y_intervals: vec![ProtoYInterval {
                y0: 0,
                y1: 200,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    let bad_auth_path = dir.write("bad_auth.binpb", &bad_authored.encode_to_vec());
    let bad_cand_path = dir.path_of("bad_cand.binpb");
    let bad_rep_path = dir.path_of("bad_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={bad_auth_path}"),
        format!("--candidate={bad_cand_path}"),
        format!("--report={bad_rep_path}"),
    ])
    .unwrap();
    let bad_rep_decoded: InterfaceReport =
        build_decode::decode(&std::fs::read(&bad_rep_path).unwrap()).unwrap();
    assert!(!bad_rep_decoded.passed);

    let mut repaired_cand: PhysicalInterface =
        build_decode::decode(&std::fs::read(&bad_cand_path).unwrap()).unwrap();
    repaired_cand.ports[0].pins[0].region = MessageField::some(
        Region::from_rects([Rect::new(0, 0, 200, 200)])
            .unwrap()
            .to_proto(),
    );
    let repaired_cand_path = dir.write("repaired_cand.binpb", &repaired_cand.encode_to_vec());
    let mut forged_rep = bad_rep_decoded;
    forged_rep.passed = true;
    forged_rep.entries.clear();
    forged_rep.candidate_digest = interface_digest(&repaired_cand);
    let forged_rep_path = dir.write("forged_rep.binpb", &forged_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={repaired_cand_path}"),
        format!("--report={forged_rep_path}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={bad_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={}", dir.path_of("repaired_pub.binpb")),
    ])
    .expect_err("repaired candidate against invalid authored slab must fail validate");
    assert!(err.contains("normalization"), "{err}");
}

#[test]
fn cross_port_same_layer_overlapping_pins_fail_emit_and_validate() {
    let dir = TempDir::new("cross_port_overlap");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "leaf".to_string(),
        cells: vec![Cell {
            name: "leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                pins: vec![
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_cells = dir.write("leaf.binpb", &lib.encode_to_vec());
    let leaf_circuit = dir.write(
        "leaf_ckt.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let leaf_auth = dir.write(
        "leaf_auth.binpb",
        &authored_from_cells(&leaf_cells, &leaf_circuit),
    );
    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();
    let report: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(!report.passed);
    assert!(
        report
            .entries
            .iter()
            .flat_map(|e| &e.diagnostics)
            .any(|d| d.message.contains("intersecting interiors")),
        "expected intersecting interiors violation, got: {:?}",
        report.entries
    );
}

#[test]
fn schematic_bindings_open_ports_and_no_connect_are_verified_against_circuit() {
    let dir = TempDir::new("bindings_open_nc");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // Leaf with a MOSFET connected to `a` and `y`, plus an unconnected port `sub`.
    let leaf_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "leaf".to_string(),
        cells: vec![Cell {
            name: "leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(400, 0, 600, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                        net: "sub".to_string(),
                        ..Default::default()
                    },
                ],
                pins: vec![
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(400, 0, 600, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                        net: "sub".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_cells = dir.write("leaf.binpb", &leaf_lib.encode_to_vec());
    let leaf_pkg = Package {
        top: "leaf".to_string(),
        modules: vec![Module {
            name: "leaf".to_string(),
            ports: vec![
                CircuitPort {
                    name: "a".to_string(),
                    ..Default::default()
                },
                CircuitPort {
                    name: "y".to_string(),
                    ..Default::default()
                },
                CircuitPort {
                    name: "sub".to_string(),
                    ..Default::default()
                },
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: vec![Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "y".to_string(),
                        g: "a".to_string(),
                        s: "a".to_string(),
                        b: "a".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_circuit = dir.write("leaf_ckt.binpb", &leaf_pkg.encode_to_vec());

    let leaf_auth = dir.write(
        "leaf_auth.binpb",
        &authored_from_cells(&leaf_cells, &leaf_circuit),
    );

    // (a) Valid unconnected `sub` marked `no_connect = true` passes, and does NOT
    // silently set physical `can_leave_open = true`.
    let valid_nc_bindings = dir.write(
        "valid_nc.binpb",
        &simple_bindings(
            "leaf",
            &[("a", false, ""), ("y", false, ""), ("sub", true, "")],
            &[],
        ),
    );
    let cand_ok = dir.path_of("cand_ok.binpb");
    let rep_ok = dir.path_of("rep_ok.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={valid_nc_bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand_ok}"),
        format!("--report={rep_ok}"),
    ])
    .unwrap();
    let ok_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&rep_ok).unwrap()).unwrap();
    assert!(
        ok_report.passed,
        "expected pass, got: {:?}",
        ok_report.entries
    );
    let ok_iface: PhysicalInterface =
        build_decode::decode(&std::fs::read(&cand_ok).unwrap()).unwrap();
    assert!(
        !ok_iface.ports[2].can_leave_open,
        "schematic no_connect must remain distinct from physical can_leave_open"
    );

    // (b) Connected port `y` marked `no_connect = true` fails both emit and validate.
    let bad_nc_bindings = dir.write(
        "bad_nc.binpb",
        &simple_bindings(
            "leaf",
            &[("a", false, ""), ("y", true, ""), ("sub", true, "")],
            &[],
        ),
    );
    let cand_bad_nc = dir.path_of("cand_bad_nc.binpb");
    let rep_bad_nc = dir.path_of("rep_bad_nc.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={bad_nc_bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand_bad_nc}"),
        format!("--report={rep_bad_nc}"),
    ])
    .unwrap();
    let bad_nc_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&rep_bad_nc).unwrap()).unwrap();
    assert!(!bad_nc_report.passed);
    assert!(
        bad_nc_report
            .entries
            .iter()
            .any(|e| e.key == "bindings:port_no_connect:y"),
        "expected bindings:port_no_connect:y, got: {:?}",
        bad_nc_report.entries
    );

    // (c) Bogus `open_ports` on a parent instance fails emit and validate.
    let child_bytes = simple_library("child", "gf180mcuD", false, vec![]);
    let child_cells = dir.write("child.binpb", &child_bytes);
    let child_circuit = dir.write(
        "child_ckt.binpb",
        &simple_package("child", &[("a", "sig"), ("y", "sig")]),
    );
    let child_bindings = dir.write(
        "child_bindings.binpb",
        &simple_bindings("child", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );
    let child_auth = dir.write("child_auth.binpb", &authored_policy(false, false, None));
    let child_cand = dir.path_of("child_cand.binpb");
    let child_rep = dir.path_of("child_rep.binpb");
    let child_pub = dir.path_of("child_pub.binpb");
    let child_id = dir.path_of("child_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--bindings={child_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/child:child"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={child_auth}"),
        format!("--candidate={child_cand}"),
        format!("--report={child_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={child_cand}"),
        format!("--report={child_rep}"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
        format!("--bindings={child_bindings}"),
        format!("--authored-interface={child_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={child_pub}"),
        format!("--output-identity={child_id}"),
    ])
    .unwrap();

    let parent_cells = dir.write(
        "parent.binpb",
        &parent_library_with_children(
            "parent",
            "gf180mcuD",
            false,
            &[&child_bytes],
            &[("X1", "child")],
        ),
    );
    let parent_circuit = dir.write(
        "parent_ckt.binpb",
        &package_with_instances("parent", &[("a", "sig"), ("y", "sig")], &[("X1", "child")]),
    );
    let mut bad_open_bindings: SchematicBindings = build_decode::decode(&simple_bindings(
        "parent",
        &[("a", false, "sig"), ("y", false, "sig")],
        &[("X1", "first")],
    ))
    .unwrap();
    bad_open_bindings.instances[0].open_ports.push(OpenPort {
        port: "nonexistent".to_string(),
        net: "absent".to_string(),
        ..Default::default()
    });
    let bad_open_path = dir.write("bad_open.binpb", &bad_open_bindings.encode_to_vec());
    let parent_auth = dir.write(
        "parent_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_circuit),
    );
    let p_cand = dir.path_of("p_cand.binpb");
    let p_rep = dir.path_of("p_rep.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={bad_open_path}"),
        format!("--authored-interface={parent_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        format!("--child=first|{child_cells}|{child_pub}|{child_id}|@@//blocks/child:child"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
    ])
    .unwrap();
    let p_report: InterfaceReport = build_decode::decode(&std::fs::read(&p_rep).unwrap()).unwrap();
    assert!(!p_report.passed);
    assert!(
        p_report
            .entries
            .iter()
            .any(|e| e.key == "bindings:open_ports:X1:nonexistent"),
        "expected bindings:open_ports:X1:nonexistent, got: {:?}",
        p_report.entries
    );
}

#[test]
fn authored_explicit_pins_populate_omitted_schematic_groups_and_reject_conflicts() {
    let dir = TempDir::new("omitted_groups");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let leaf_cells = dir.write(
        "leaf.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let leaf_circuit = dir.write(
        "leaf_ckt.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );

    // Author explicit ports with explicit pins while omitting both per-port
    // `group` and top-level `port_groups`: both must be copied from schematic.
    let mut omitted = authored_policy_msg(false, false, None);
    omitted.port_groups.clear();
    for port in &mut omitted.ports {
        port.group.clear();
    }
    let omitted_auth = dir.write("omitted_auth.binpb", &omitted.encode_to_vec());
    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");
    let id_out = dir.path_of("id.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={omitted_auth}"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();
    let report: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(report.passed, "expected pass, got: {:?}", report.entries);
    run(&[
        s("validate"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={omitted_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={pub_out}"),
        format!("--output-identity={id_out}"),
    ])
    .unwrap();
    let published: PhysicalInterface =
        build_decode::decode(&std::fs::read(&pub_out).unwrap()).unwrap();
    assert_eq!(published.ports[0].group, "sig");
    assert_eq!(published.ports[1].group, "sig");
    assert_eq!(published.port_groups.len(), 1);
    assert_eq!(published.port_groups[0].name, "sig");
    assert_eq!(published.port_groups[0].ports, vec!["a", "y"]);

    // Explicitly conflicting per-port group is still rejected.
    let mut bad_port_group = omitted.clone();
    bad_port_group.ports[0].group = "wrong".to_string();
    let bad_pg_auth = dir.write("bad_pg_auth.binpb", &bad_port_group.encode_to_vec());
    let bad_pg_cand = dir.path_of("bad_pg_cand.binpb");
    let bad_pg_rep = dir.path_of("bad_pg_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={bad_pg_auth}"),
        format!("--candidate={bad_pg_cand}"),
        format!("--report={bad_pg_rep}"),
    ])
    .unwrap();
    let bad_pg_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&bad_pg_rep).unwrap()).unwrap();
    assert!(!bad_pg_report.passed);
    assert!(
        bad_pg_report
            .entries
            .iter()
            .any(|e| e.key == "declaration:port_group:a"),
        "expected declaration:port_group:a, got: {:?}",
        bad_pg_report.entries
    );

    // Explicitly conflicting top-level `port_groups` is still rejected.
    let mut bad_groups = omitted;
    bad_groups.port_groups.push(PortGroup {
        name: "other".to_string(),
        ports: vec!["a".to_string(), "y".to_string()],
        ..Default::default()
    });
    let bad_g_auth = dir.write("bad_g_auth.binpb", &bad_groups.encode_to_vec());
    let bad_g_cand = dir.path_of("bad_g_cand.binpb");
    let bad_g_rep = dir.path_of("bad_g_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={bad_g_auth}"),
        format!("--candidate={bad_g_cand}"),
        format!("--report={bad_g_rep}"),
    ])
    .unwrap();
    let bad_g_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&bad_g_rep).unwrap()).unwrap();
    assert!(!bad_g_report.passed);
    assert!(
        bad_g_report
            .entries
            .iter()
            .any(|e| e.key == "declaration:port_groups"),
        "expected declaration:port_groups, got: {:?}",
        bad_g_report.entries
    );
}

#[test]
fn checked_multi_pin_port_refuses_inferred_pin_order_keys_and_whole_forward_enforces_order_and_origins()
 {
    let dir = TempDir::new("multi_pin_and_wf_order");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // 1. Multi-pin leaf cell: port `a` has two distinct m1 pins, port `y` has one.
    let multi_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "leaf".to_string(),
        cells: vec![Cell {
            name: "leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 100, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(200, 0, 300, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                pins: vec![
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 100, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(200, 0, 300, 200)),
                        net: "a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m1".to_string(),
                        rect: MessageField::some(rect_msg(800, 0, 1000, 200)),
                        net: "y".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_bytes = multi_lib.encode_to_vec();
    let leaf_cells = dir.write("leaf.binpb", &leaf_bytes);
    let leaf_circuit = dir.write(
        "leaf_ckt.binpb",
        &simple_package("leaf", &[("a", ""), ("y", "")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, ""), ("y", false, "")], &[]),
    );

    // 1a. Authored declarations omitting `ports` (e.g. attempting to infer
    // `pin_0`/`pin_1` from raw pins) must fail checked emission and validation.
    let inferred_auth = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        requirements: vec![Requirement {
            port: "a".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                pin_keys: vec!["pin_0".to_string(), "pin_1".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let inferred_auth_path = dir.write("inferred_auth.binpb", &inferred_auth.encode_to_vec());
    let inf_cand = dir.path_of("inf_cand.binpb");
    let inf_rep = dir.path_of("inf_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={inferred_auth_path}"),
        format!("--candidate={inf_cand}"),
        format!("--report={inf_rep}"),
    ])
    .unwrap();
    let inf_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&inf_rep).unwrap()).unwrap();
    assert!(!inf_report.passed);
    assert!(
        inf_report
            .entries
            .iter()
            .any(|e| e.key == "declaration:ports"),
        "expected declaration:ports, got: {:?}",
        inf_report.entries
    );

    // 1b. `--checked` without `--authored-interface` is refused outright.
    let abs_cand = dir.path_of("abs_cand.binpb");
    let abs_rep = dir.path_of("abs_rep.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={abs_cand}"),
        format!("--report={abs_rep}"),
    ])
    .unwrap();
    let abs_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&abs_rep).unwrap()).unwrap();
    assert!(!abs_report.passed);
    assert!(
        abs_report
            .entries
            .iter()
            .any(|e| e.key == "structure:authored"),
        "expected structure:authored, got: {:?}",
        abs_report.entries
    );

    // 2. Explicit authored pin keys `[left, right]` on leaf publish cleanly.
    let left_reg = Region::from_rects([Rect::new(0, 0, 100, 200)])
        .unwrap()
        .to_proto();
    let right_reg = Region::from_rects([Rect::new(200, 0, 300, 200)])
        .unwrap()
        .to_proto();
    let y_reg = Region::from_rects([Rect::new(800, 0, 1000, 200)])
        .unwrap()
        .to_proto();
    let leaf_explicit = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![
            InterfacePort {
                name: "a".to_string(),
                single_unnamed_pin: false,
                pins: vec![
                    InterfacePin {
                        key: "left".to_string(),
                        layer: "m1".to_string(),
                        region: MessageField::some(left_reg.clone()),
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "right".to_string(),
                        layer: "m1".to_string(),
                        region: MessageField::some(right_reg.clone()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(y_reg.clone()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        requirements: vec![Requirement {
            port: "a".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                pin_keys: vec!["left".to_string(), "right".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_exp_path = dir.write("leaf_exp.binpb", &leaf_explicit.encode_to_vec());
    let l_cand = dir.path_of("l_cand.binpb");
    let l_rep = dir.path_of("l_rep.binpb");
    let l_pub = dir.path_of("l_pub.binpb");
    let l_id = dir.path_of("l_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={leaf_exp_path}"),
        format!("--candidate={l_cand}"),
        format!("--report={l_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={l_cand}"),
        format!("--report={l_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_exp_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={l_pub}"),
        format!("--output-identity={l_id}"),
    ])
    .unwrap();

    // 3. Parent forwarding `X1.a` with reversed pin order `[right, left]` OR
    // omitting PinOrigin on forwarded pins fails checked emission.
    let parent_cells = dir.write(
        "parent.binpb",
        &parent_library_with_children(
            "parent",
            "gf180mcuD",
            false,
            &[&leaf_bytes],
            &[("X1", "leaf")],
        ),
    );
    let parent_circuit = dir.write(
        "parent_ckt.binpb",
        &package_with_instances("parent", &[("a", ""), ("y", "")], &[("X1", "leaf")]),
    );
    let parent_bindings = dir.write(
        "parent_bindings.binpb",
        &simple_bindings(
            "parent",
            &[("a", false, ""), ("y", false, "")],
            &[("X1", "stage")],
        ),
    );
    let child_arg = format!("--child=stage|{leaf_cells}|{l_pub}|{l_id}|@@//blocks/leaf:leaf");

    // 3a. Reversed pin order `[right, left]` (even with valid PinOrigins) is rejected.
    let mut reversed_wf = leaf_explicit.clone();
    reversed_wf.ports[0].pins = vec![
        InterfacePin {
            key: "right".to_string(),
            layer: "m1".to_string(),
            region: MessageField::some(right_reg),
            origins: vec![physical_interface_rust_proto::ledare::PinOrigin {
                instance: "X1".to_string(),
                port: "a".to_string(),
                pin_key: "right".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        },
        InterfacePin {
            key: "left".to_string(),
            layer: "m1".to_string(),
            region: MessageField::some(left_reg),
            origins: vec![physical_interface_rust_proto::ledare::PinOrigin {
                instance: "X1".to_string(),
                port: "a".to_string(),
                pin_key: "left".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        },
    ];
    reversed_wf.requirements = vec![Requirement {
        port: "a".to_string(),
        kind: Some(requirement::Kind::WholeForward(Box::new(
            WholeForwardRequirement {
                instance: "X1".to_string(),
                child_port: "a".to_string(),
                pin_keys: vec!["right".to_string(), "left".to_string()],
                ..Default::default()
            },
        ))),
        ..Default::default()
    }];
    let rev_auth = dir.write("rev_wf.binpb", &reversed_wf.encode_to_vec());
    let rev_cand = dir.path_of("rev_cand.binpb");
    let rev_rep = dir.path_of("rev_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--authored-interface={rev_auth}"),
        format!("--candidate={rev_cand}"),
        format!("--report={rev_rep}"),
    ])
    .unwrap();
    let rev_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&rev_rep).unwrap()).unwrap();
    assert!(!rev_report.passed);
    assert!(
        rev_report
            .entries
            .iter()
            .flat_map(|e| &e.diagnostics)
            .any(|d| d.message.contains("declaration order")),
        "expected declaration order violation, got: {:?}",
        rev_report.entries
    );

    // 3b. Correct order `[left, right]` but missing PinOrigins is rejected.
    let mut no_origin_wf = leaf_explicit;
    no_origin_wf.requirements = vec![Requirement {
        port: "a".to_string(),
        kind: Some(requirement::Kind::WholeForward(Box::new(
            WholeForwardRequirement {
                instance: "X1".to_string(),
                child_port: "a".to_string(),
                pin_keys: vec!["left".to_string(), "right".to_string()],
                ..Default::default()
            },
        ))),
        ..Default::default()
    }];
    let no_orig_auth = dir.write("no_orig_wf.binpb", &no_origin_wf.encode_to_vec());
    let no_orig_cand = dir.path_of("no_orig_cand.binpb");
    let no_orig_rep = dir.path_of("no_orig_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        child_arg,
        format!("--authored-interface={no_orig_auth}"),
        format!("--candidate={no_orig_cand}"),
        format!("--report={no_orig_rep}"),
    ])
    .unwrap();
    let no_orig_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&no_orig_rep).unwrap()).unwrap();
    assert!(!no_orig_report.passed);
    assert!(
        no_orig_report
            .entries
            .iter()
            .flat_map(|e| &e.diagnostics)
            .any(|d| d.message.contains("PinOrigin")),
        "expected PinOrigin violation, got: {:?}",
        no_orig_report.entries
    );
}

#[test]
fn emit_validates_drawing_bindings_without_leaking_provenance_into_physical_interface() {
    use physical_interface_rust_proto::ledare::{
        ContributionKind, DrawingBindings, RunContribution, SourceHandle, SourceLocation,
    };

    let dir = TempDir::new("emit_drawing_bindings");
    let leaf_bytes = simple_library("leaf", "gf180mcuD", false, vec![]);
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_bytes);
    let leaf_circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("leaf", &[("a", ""), ("y", "")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, ""), ("y", false, "")], &[]),
    );
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // Build DrawingBindings with local source handles, file paths, and run contributions.
    let valid_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "leaf".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        source_handles: vec![SourceHandle {
            handle: "secret_local_wire".to_string(),
            kind: "wire".to_string(),
            along_handle: "local_track_0".to_string(),
            location: MessageField::some(SourceLocation {
                file: "/tmp/private/local/leaf.stk".to_string(),
                line: 10,
                column: 2,
                end_line: 10,
                end_column: 20,
                ..Default::default()
            }),
            ..Default::default()
        }],
        run_contributions: vec![
            RunContribution {
                contribution_id: "c:0".to_string(),
                run_id: "r:0".to_string(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(rect_msg(0, 0, 500, 500)),
                shape_index: 0,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c:1".to_string(),
                run_id: "r:1".to_string(),
                layer: "m1".to_string(),
                net: "y".to_string(),
                rect: MessageField::some(rect_msg(500, 0, 1000, 500)),
                shape_index: 1,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let valid_db_path = dir.write("valid_db.binpb", &valid_db.encode_to_vec());

    // Build a second valid DrawingBindings with different local handle names and
    // file paths; emitted PhysicalInterface bytes must be identical (zero leakage).
    let mut valid_db_alt = valid_db.clone();
    valid_db_alt.source_handles[0].handle = "other_local_wire".to_string();
    valid_db_alt.source_handles[0].along_handle = "other_track_9".to_string();
    valid_db_alt.source_handles[0]
        .location
        .as_option_mut()
        .unwrap()
        .file = "/tmp/different/local/leaf.stk".to_string();
    let valid_db_alt_path = dir.write("valid_db_alt.binpb", &valid_db_alt.encode_to_vec());

    let leaf_auth = dir.write(
        "leaf_auth.binpb",
        &authored_from_cells(&leaf_cells, &leaf_circuit),
    );
    // Emit with two distinct local provenance files; compare candidate bytes.
    let cand_alt = dir.path_of("cand_alt.binpb");
    let rep_alt = dir.path_of("rep_alt.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--drawing-bindings={valid_db_alt_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand_alt}"),
        format!("--report={rep_alt}"),
    ])
    .unwrap();

    let cand_with = dir.path_of("cand_with.binpb");
    let rep_with = dir.path_of("rep_with.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--drawing-bindings={valid_db_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand_with}"),
        format!("--report={rep_with}"),
    ])
    .unwrap();

    let iface_alt: PhysicalInterface =
        build_decode::decode(&std::fs::read(&cand_alt).unwrap()).unwrap();
    let iface_with: PhysicalInterface =
        build_decode::decode(&std::fs::read(&cand_with).unwrap()).unwrap();
    let rep_with_msg: InterfaceReport =
        build_decode::decode(&std::fs::read(&rep_with).unwrap()).unwrap();
    assert!(rep_with_msg.passed, "{:?}", rep_with_msg.entries);
    // External wiring derives `can_leave_open = true` on leaf ports with no
    // disconnected internal branches.
    assert!(iface_with.ports.iter().all(|p| p.can_leave_open));
    let canon_alt = canonical_bytes(&iface_alt).unwrap();
    let canon_with = canonical_bytes(&iface_with).unwrap();
    assert_eq!(canon_alt, canon_with);
    assert!(
        !String::from_utf8_lossy(&canon_with).contains("secret_local_wire"),
        "local handle must never leak into PhysicalInterface"
    );
    assert!(
        !String::from_utf8_lossy(&canon_with).contains("/tmp/private/local"),
        "local file path must never leak into PhysicalInterface"
    );

    // Corrupt DrawingBindings fails checked report (while still writing candidate+report)
    // and fails legacy emit with an error.
    let mut corrupt_db = valid_db;
    corrupt_db.run_contributions[0].shape_index = 999;
    let corrupt_db_path = dir.write("corrupt_db.binpb", &corrupt_db.encode_to_vec());

    let cand_bad = dir.path_of("cand_bad.binpb");
    let rep_bad = dir.path_of("rep_bad.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_auth}"),
        format!("--drawing-bindings={corrupt_db_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand_bad}"),
        format!("--report={rep_bad}"),
    ])
    .unwrap();
    let bad_rep: InterfaceReport = build_decode::decode(&std::fs::read(&rep_bad).unwrap()).unwrap();
    assert!(bad_rep.checked);
    assert!(!bad_rep.passed);
    assert!(
        bad_rep
            .entries
            .iter()
            .any(|e| e.key == "drawing_bindings:validate"),
        "expected drawing_bindings:validate violation, got: {:?}",
        bad_rep.entries
    );

    // Legacy (unchecked) mode returns Err immediately on invalid --drawing-bindings.
    let err = run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--drawing-bindings={corrupt_db_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand_bad}"),
        format!("--report={rep_bad}"),
    ])
    .unwrap_err();
    assert!(err.contains("out of bounds"), "unexpected error: {err}");
}

#[test]
fn merge_bindings_decouples_deepest_source_span_edits_from_intermediate_and_public_outputs() {
    use physical_interface_rust_proto::ledare::{
        ContributionKind, DrawingBindings, FlattenedSubcell, ForwardedCopy, InteriorPoint,
        LayerOwnership, PinBacking, RunContribution, SourceHandle, SourceLocation,
    };

    let dir = TempDir::new("merge_bindings_caching");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // Top cell has 1 own pin/shape (index 0) plus 1 flattened outer shape (index 1)
    // plus 1 flattened deepest inner shape (index 2).
    let top_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "top_block".to_string(),
        cells: vec![Cell {
            name: "top_block".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    Shape {
                        layer: "m1".to_string(),
                        net: "a".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 400, 400)),
                        scope: "outer/pair(side=left)".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m1".to_string(),
                        net: "a".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 400, 400)),
                        scope: "outer".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m1".to_string(),
                        net: "a".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 400, 400)),
                        scope: "outer/pair(side=left)".to_string(),
                        ..Default::default()
                    },
                ],
                pins: vec![Pin {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(rect_msg(0, 0, 400, 400)),
                    scope: "outer/pair(side=left)".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_cells = dir.write("top_cells.binpb", &top_lib.encode_to_vec());
    let top_circuit = dir.write("top_ckt.binpb", &simple_package("top_block", &[("a", "")]));
    let top_bindings = dir.write(
        "top_bindings.binpb",
        &simple_bindings("top_block", &[("a", false, "")], &[]),
    );

    let l_region =
        Region::from_rects([Rect::new(0, 0, 100, 400), Rect::new(100, 0, 400, 120)]).unwrap();
    let full_region = Region::from_rects([Rect::new(0, 0, 400, 400)]).unwrap();

    let make_inner = |line: u32| DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "pair(side=left)".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        source_handles: vec![SourceHandle {
            handle: "inner_wire".to_string(),
            kind: "wire".to_string(),
            location: MessageField::some(SourceLocation {
                file: "top.stk.star".to_string(),
                line,
                column: 5,
                end_line: line,
                end_column: 25,
                ..Default::default()
            }),
            orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
            ..Default::default()
        }],
        run_contributions: vec![RunContribution {
            contribution_id: "c:0".to_string(),
            run_id: "inner_wire".to_string(),
            layer: "m1".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 400, 400)),
            shape_index: 0,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        }],
        layer_ownership: vec![LayerOwnership {
            layer: "m1".to_string(),
            net: "a".to_string(),
            owner_id: "inner_wire".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 400, 400)),
            shape_index: 0,
            ..Default::default()
        }],
        pin_backings: vec![PinBacking {
            port: "a".to_string(),
            pin_key: "L_pin".to_string(),
            pin_indices: vec![0],
            pin_shape_ordinals: vec![0],
            shape_indices: vec![0],
            contribution_ids: vec!["c:0".to_string()],
            representative_points: vec![InteriorPoint {
                layer: "m1".to_string(),
                x_nm: 50,
                y_nm: 200,
                ..Default::default()
            }],
            region: MessageField::some(l_region.to_proto()),
            layer: "m1".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Intermediate `outer` local DrawingBindings does NOT contain inner's handles;
    // it only records pure geometry FlattenedSubcell + placeholder ForwardedCopy.
    let outer_local = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "outer".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        run_contributions: vec![RunContribution {
            contribution_id: "c:0".to_string(),
            run_id: "outer_fwd".to_string(),
            layer: "m1".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 400, 400)),
            shape_index: 0,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_FORWARDED_COPY),
            ..Default::default()
        }],
        forwarded_copies: vec![ForwardedCopy {
            scope: "pair(side=left)".to_string(),
            instance: "pair(side=left)".to_string(),
            child_port: "a".to_string(),
            parent_port: "a".to_string(),
            layer: "m1".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 400, 400)),
            region: MessageField::some(full_region.to_proto()),
            pin_index: 0,
            ..Default::default()
        }],
        pin_backings: vec![PinBacking {
            port: "a".to_string(),
            pin_indices: vec![0],
            pin_shape_ordinals: vec![0],
            shape_indices: vec![0],
            contribution_ids: vec!["c:0".to_string()],
            region: MessageField::some(full_region.to_proto()),
            layer: "m1".to_string(),
            ..Default::default()
        }],
        flattened_subcells: vec![FlattenedSubcell {
            instance: "pair(side=left)".to_string(),
            subcell_name: "pair(side=left)".to_string(),
            shape_offset: 1,
            shape_count: 1,
            ..Default::default()
        }],
        ..Default::default()
    };

    // Top local DrawingBindings records outer as FlattenedSubcell + placeholder ForwardedCopy.
    let top_local = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "top_block".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        run_contributions: vec![RunContribution {
            contribution_id: "c:0".to_string(),
            run_id: "top_fwd".to_string(),
            scope: "outer/pair(side=left)".to_string(),
            layer: "m1".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 400, 400)),
            shape_index: 0,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_FORWARDED_COPY),
            ..Default::default()
        }],
        forwarded_copies: vec![ForwardedCopy {
            scope: "outer/pair(side=left)".to_string(),
            instance: "outer".to_string(),
            child_port: "a".to_string(),
            parent_port: "a".to_string(),
            layer: "m1".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 400, 400)),
            region: MessageField::some(full_region.to_proto()),
            pin_index: 0,
            ..Default::default()
        }],
        pin_backings: vec![PinBacking {
            port: "a".to_string(),
            pin_indices: vec![0],
            pin_shape_ordinals: vec![0],
            shape_indices: vec![0],
            contribution_ids: vec!["c:0".to_string()],
            region: MessageField::some(full_region.to_proto()),
            layer: "m1".to_string(),
            ..Default::default()
        }],
        flattened_subcells: vec![FlattenedSubcell {
            instance: "outer".to_string(),
            subcell_name: "outer".to_string(),
            shape_offset: 1,
            shape_count: 2,
            ..Default::default()
        }],
        ..Default::default()
    };

    let outer_local_bytes = outer_local.encode_to_vec();
    let top_local_bytes = top_local.encode_to_vec();
    let level1_dir = dir.path_of("level_1_bindings");
    let level2_dir = dir.path_of("level_2_bindings");
    dir.write(
        "level_1_bindings/outer/drawing_bindings.binpb",
        &outer_local_bytes,
    );
    dir.write(
        "level_2_bindings/pair(side=left)/drawing_bindings.binpb",
        &make_inner(12).encode_to_vec(),
    );
    let top_local_path = dir.write("top_local.binpb", &top_local_bytes);

    let merged1_path = dir.path_of("merged1.binpb");
    run(&[
        s("merge-bindings"),
        format!("--cells={top_cells}"),
        format!("--local-bindings={top_local_path}"),
        format!("--subcell-bindings-dir={level1_dir}"),
        format!("--subcell-bindings-dir={level2_dir}"),
        format!("--output={merged1_path}"),
    ])
    .expect("first merge-bindings");

    let merged1: DrawingBindings =
        build_decode::decode(&std::fs::read(&merged1_path).unwrap()).unwrap();
    assert!(merged1.flattened_subcells.is_empty());
    assert_eq!(merged1.source_handles.len(), 1);
    assert_eq!(merged1.source_handles[0].scope, "outer/pair(side=left)");
    assert_eq!(
        merged1.source_handles[0].location.as_option().unwrap().line,
        12
    );
    // Exact named L-shaped pin survived across 2 private subcell boundaries.
    assert_eq!(merged1.pin_backings.len(), 1);
    assert_eq!(merged1.pin_backings[0].pin_key, "L_pin");
    let sb_reg =
        Region::from_proto_strict(merged1.pin_backings[0].region.as_option().unwrap()).unwrap();
    assert_eq!(sb_reg, l_region);
    assert_eq!(merged1.pin_backings[0].pin_shape_ordinals, vec![0]);
    assert_eq!(merged1.pin_backings[0].representative_points.len(), 1);
    assert_eq!(
        (
            merged1.pin_backings[0].representative_points[0].x_nm,
            merged1.pin_backings[0].representative_points[0].y_nm
        ),
        (50, 200)
    );

    let top_auth = dir.write(
        "top_auth.binpb",
        &authored_from_cells(&top_cells, &top_circuit),
    );
    let cand1 = dir.path_of("cand1.binpb");
    let rep1 = dir.path_of("rep1.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={top_cells}"),
        format!("--circuit={top_circuit}"),
        format!("--bindings={top_bindings}"),
        format!("--authored-interface={top_auth}"),
        format!("--drawing-bindings={merged1_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/top:top"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand1}"),
        format!("--report={rep1}"),
    ])
    .unwrap();

    // Shift SourceHandle.location in the deepest subcell ONLY; intermediate
    // outer_local and top_local remain completely untouched.
    dir.write(
        "level_2_bindings/pair(side=left)/drawing_bindings.binpb",
        &make_inner(27).encode_to_vec(),
    );
    let merged2_path = dir.path_of("merged2.binpb");
    run(&[
        s("merge-bindings"),
        format!("--cells={top_cells}"),
        format!("--local-bindings={top_local_path}"),
        format!("--subcell-bindings-dir={level1_dir}"),
        format!("--subcell-bindings-dir={level2_dir}"),
        format!("--output={merged2_path}"),
    ])
    .expect("second merge-bindings");

    let merged2: DrawingBindings =
        build_decode::decode(&std::fs::read(&merged2_path).unwrap()).unwrap();
    assert_eq!(
        merged2.source_handles[0].location.as_option().unwrap().line,
        27
    );
    assert_eq!(
        std::fs::read(dir.path_of("level_1_bindings/outer/drawing_bindings.binpb")).unwrap(),
        outer_local_bytes,
        "intermediate subcell local_drawing_bindings must stay untouched"
    );
    assert_eq!(
        std::fs::read(&top_local_path).unwrap(),
        top_local_bytes,
        "top local_drawing_bindings must stay untouched"
    );

    let cand2 = dir.path_of("cand2.binpb");
    let rep2 = dir.path_of("rep2.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={top_cells}"),
        format!("--circuit={top_circuit}"),
        format!("--bindings={top_bindings}"),
        format!("--authored-interface={top_auth}"),
        format!("--drawing-bindings={merged2_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/top:top"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand2}"),
        format!("--report={rep2}"),
    ])
    .unwrap();

    assert_eq!(
        std::fs::read(&cand1).unwrap(),
        std::fs::read(&cand2).unwrap(),
        "PhysicalInterface bytes must remain byte-identical when deepest subcell SourceHandle shifts"
    );
}

#[test]
fn validate_requires_exact_equality_between_geometry_abutting_and_published_abut_sides() {
    let dir = TempDir::new("abut_exact_eq");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("blk", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("blk", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );

    let check_emit_and_validate =
        |tag: &str, cells_path: &str, policy_path: &str| -> (InterfaceReport, Result<(), String>) {
            let cand = dir.path_of(&format!("{tag}_cand.binpb"));
            let rep_path = dir.path_of(&format!("{tag}_rep.binpb"));
            let pub_out = dir.path_of(&format!("{tag}_pub.binpb"));
            run(&[
                s("emit"),
                s("--checked"),
                format!("--cells={cells_path}"),
                format!("--circuit={circuit}"),
                format!("--bindings={bindings}"),
                format!("--authored-interface={policy_path}"),
                format!("--pdk-descriptor={pdk_desc}"),
                s("--target-label=@@//blocks/blk:blk"),
                s("--pdk=gf180mcuD"),
                format!("--candidate={cand}"),
                format!("--report={rep_path}"),
            ])
            .expect("emit writes candidate and report");
            let report: InterfaceReport =
                build_decode::decode(&std::fs::read(&rep_path).unwrap()).unwrap();
            let validated = run(&[
                s("validate"),
                format!("--candidate={cand}"),
                format!("--report={rep_path}"),
                format!("--cells={cells_path}"),
                format!("--circuit={circuit}"),
                format!("--bindings={bindings}"),
                format!("--authored-interface={policy_path}"),
                format!("--pdk-descriptor={pdk_desc}"),
                format!("--output={pub_out}"),
            ]);
            (report, validated)
        };

    let report_text = |rep: &InterfaceReport| -> String {
        rep.entries
            .iter()
            .map(|e| {
                let diags = e
                    .diagnostics
                    .iter()
                    .map(|d| d.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; ");
                format!("{}: {diags}", e.key)
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    // 1. Exact match (`Geometry.abutting = [LEFT]` and `AbutmentGuarantee = [LEFT]`) passes!
    let cells_left = dir.write(
        "cells_left.binpb",
        &simple_library("blk", "gf180mcuD", false, vec![port::Edge::LEFT]),
    );
    let policy_left = dir.write(
        "policy_left.binpb",
        &authored_policy_msg(false, true, None).encode_to_vec(),
    );
    let (rep_ok, val_ok) = check_emit_and_validate("ok", &cells_left, &policy_left);
    assert!(rep_ok.passed, "exact match must pass: {:?}", rep_ok.entries);
    val_ok.expect("exact Geometry.abutting == published abut must validate");

    // 2. Extra undeclared side in `Geometry.abutting = [LEFT, RIGHT]` while interface publishes
    //    only `[LEFT]` MUST fail!
    let cells_extra = dir.write(
        "cells_extra.binpb",
        &simple_library(
            "blk",
            "gf180mcuD",
            false,
            vec![port::Edge::LEFT, port::Edge::RIGHT],
        ),
    );
    let (rep_extra, val_extra) = check_emit_and_validate("extra", &cells_extra, &policy_left);
    assert!(
        !rep_extra.passed,
        "extra Geometry.abutting side must fail report"
    );
    let extra_msgs = report_text(&rep_extra);
    assert!(
        extra_msgs.contains("abut") && extra_msgs.contains("\"right\""),
        "expected right mismatch diagnostic, got: {extra_msgs}"
    );
    assert!(
        val_extra.is_err(),
        "validate must refuse extra Geometry.abutting side"
    );

    // 3. Non-empty `Geometry.abutting = [LEFT]` while interface publishes NO `Abutment` guarantee
    //    MUST fail!
    let policy_none = dir.write(
        "policy_none.binpb",
        &authored_policy_msg(false, false, None).encode_to_vec(),
    );
    let (rep_none, val_none) = check_emit_and_validate("none", &cells_left, &policy_none);
    assert!(
        !rep_none.passed,
        "Geometry.abutting without Abutment guarantee must fail report"
    );
    let none_msgs = report_text(&rep_none);
    assert!(
        none_msgs.contains("abut") && none_msgs.contains("\"left\""),
        "expected missing Abutment guarantee diagnostic, got: {none_msgs}"
    );
    assert!(
        val_none.is_err(),
        "validate must refuse Geometry.abutting without Abutment guarantee"
    );

    // 4. Published `AbutmentGuarantee = [LEFT]` while `Geometry.abutting = []` MUST fail!
    let cells_empty = dir.write(
        "cells_empty.binpb",
        &simple_library("blk", "gf180mcuD", false, vec![]),
    );
    let (rep_empty, val_empty) = check_emit_and_validate("empty", &cells_empty, &policy_left);
    assert!(
        !rep_empty.passed,
        "published Abutment missing from Geometry.abutting must fail report"
    );
    let empty_msgs = report_text(&rep_empty);
    assert!(
        empty_msgs.contains("abut") && empty_msgs.contains("\"left\""),
        "expected missing Geometry.abutting side diagnostic, got: {empty_msgs}"
    );
    assert!(
        val_empty.is_err(),
        "validate must refuse published Abutment missing from Geometry.abutting"
    );
}

#[test]
fn emit_and_validate_enforce_derived_can_leave_open_and_no_connect_gate() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Placement, Shape};
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist, Port};
    use declarations_rust_proto::ledare::procedural::{InstanceBinding, OpenPort, PortBinding};
    use physical_interface_rust_proto::ledare::{
        ContributionKind, DrawingBindings, PinOrigin, RunContribution,
    };

    let dir = TempDir::new("ext_wiring_cli_gate");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // Build a checked leaf with port `vdd` having two unbridged pins (`left`, `right`,
    // `all_of`), plus two separate terminal pieces so derived `can_leave_open == false`,
    // and port `out` with one local pin so derived `can_leave_open == true`.
    let leaf_geom = Geometry {
        shapes: vec![
            Shape {
                layer: "m1".to_string(),
                net: "vdd".to_string(),
                rect: MessageField::some(rect_msg(0, 0, 200, 300)),
                ..Default::default()
            },
            Shape {
                layer: "m1".to_string(),
                net: "vdd".to_string(),
                rect: MessageField::some(rect_msg(400, 0, 600, 300)),
                ..Default::default()
            },
            Shape {
                layer: "m1".to_string(),
                net: "out".to_string(),
                rect: MessageField::some(rect_msg(0, 400, 200, 700)),
                ..Default::default()
            },
        ],
        pins: vec![
            Pin {
                layer: "m1".to_string(),
                net: "vdd".to_string(),
                rect: MessageField::some(rect_msg(0, 0, 200, 300)),
                ..Default::default()
            },
            Pin {
                layer: "m1".to_string(),
                net: "vdd".to_string(),
                rect: MessageField::some(rect_msg(400, 0, 600, 300)),
                ..Default::default()
            },
            Pin {
                layer: "m1".to_string(),
                net: "out".to_string(),
                rect: MessageField::some(rect_msg(0, 400, 200, 700)),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let leaf_lib = Library {
        top: "leaf".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(leaf_geom))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_lib.encode_to_vec());
    let leaf_circuit = dir.write(
        "leaf_ckt.binpb",
        &simple_package("leaf", &[("vdd", ""), ("out", "")]),
    );
    let leaf_bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("vdd", false, ""), ("out", false, "")], &[]),
    );
    let leaf_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "leaf".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        run_contributions: vec![
            RunContribution {
                contribution_id: "c:0".to_string(),
                run_id: "t0".to_string(),
                layer: "m1".to_string(),
                net: "vdd".to_string(),
                rect: MessageField::some(rect_msg(0, 0, 200, 300)),
                shape_index: 0,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_TERMINAL),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c:1".to_string(),
                run_id: "t1".to_string(),
                layer: "m1".to_string(),
                net: "vdd".to_string(),
                rect: MessageField::some(rect_msg(400, 0, 600, 300)),
                shape_index: 1,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_TERMINAL),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c:2".to_string(),
                run_id: "w2".to_string(),
                layer: "m1".to_string(),
                net: "out".to_string(),
                rect: MessageField::some(rect_msg(0, 400, 200, 700)),
                shape_index: 2,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
                ..Default::default()
            },
        ],
        terminal_pieces: vec![
            physical_interface_rust_proto::ledare::TerminalPiece {
                piece_id: "tp:0".to_string(),
                owner: "M1".to_string(),
                terminal: "s".to_string(),
                layer: "m1".to_string(),
                net: "vdd".to_string(),
                rect: MessageField::some(rect_msg(0, 0, 200, 300)),
                shape_index: 0,
                endpoints: vec!["M1.s".to_string()],
                ..Default::default()
            },
            physical_interface_rust_proto::ledare::TerminalPiece {
                piece_id: "tp:1".to_string(),
                owner: "M2".to_string(),
                terminal: "s".to_string(),
                layer: "m1".to_string(),
                net: "vdd".to_string(),
                rect: MessageField::some(rect_msg(400, 0, 600, 300)),
                shape_index: 1,
                endpoints: vec!["M2.s".to_string()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let leaf_db_path = dir.write("leaf_db.binpb", &leaf_db.encode_to_vec());

    let leaf_authored = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![
            InterfacePort {
                name: "vdd".to_string(),
                single_unnamed_pin: false,
                pins: vec![
                    InterfacePin {
                        key: "left".to_string(),
                        layer: "m1".to_string(),
                        region: MessageField::some(
                            Region::from_rects([Rect::new(0, 0, 200, 300)])
                                .unwrap()
                                .to_proto(),
                        ),
                        ..Default::default()
                    },
                    InterfacePin {
                        key: "right".to_string(),
                        layer: "m1".to_string(),
                        region: MessageField::some(
                            Region::from_rects([Rect::new(400, 0, 600, 300)])
                                .unwrap()
                                .to_proto(),
                        ),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "out".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(0, 400, 200, 700)])
                            .unwrap()
                            .to_proto(),
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        requirements: vec![Requirement {
            port: "vdd".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                pin_keys: vec!["left".to_string(), "right".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_auth_path = dir.write("leaf_auth.binpb", &leaf_authored.encode_to_vec());
    let leaf_cand = dir.path_of("leaf_cand.binpb");
    let leaf_rep = dir.path_of("leaf_rep.binpb");
    let leaf_pub = dir.path_of("leaf_pub.binpb");
    let leaf_ident = dir.path_of("leaf_ident.binpb");

    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--drawing-bindings={leaf_db_path}"),
        format!("--authored-interface={leaf_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={leaf_cand}"),
        format!("--report={leaf_rep}"),
    ])
    .unwrap();
    let leaf_cand_msg: PhysicalInterface =
        build_decode::decode(&std::fs::read(&leaf_cand).unwrap()).unwrap();
    assert!(
        !leaf_cand_msg.ports[0].can_leave_open,
        "vdd requires external join"
    );
    assert!(
        leaf_cand_msg.ports[1].can_leave_open,
        "out can be left open"
    );

    run(&[
        s("validate"),
        format!("--candidate={leaf_cand}"),
        format!("--report={leaf_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={leaf_pub}"),
        format!("--output-identity={leaf_ident}"),
    ])
    .unwrap();

    // Tampering with derived `can_leave_open` (flipping `vdd` to true while forging
    // `report.candidate_digest` without matching witness) MUST be rejected by validate!
    let mut tampered_cand = leaf_cand_msg.clone();
    tampered_cand.ports[0].can_leave_open = true;
    let tampered_cand_path = dir.write("tampered_cand.binpb", &tampered_cand.encode_to_vec());
    let mut tampered_rep: InterfaceReport =
        build_decode::decode(&std::fs::read(&leaf_rep).unwrap()).unwrap();
    tampered_rep.candidate_digest = interface_digest(&tampered_cand);
    let tampered_rep_path = dir.write("tampered_rep.binpb", &tampered_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={tampered_cand_path}"),
        format!("--report={tampered_rep_path}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_circuit}"),
        format!("--bindings={leaf_bindings}"),
        format!("--authored-interface={leaf_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={}", dir.path_of("tampered_pub.binpb")),
    ])
    .expect_err("flipping derived can_leave_open must fail validate");
    assert!(err.contains("normalized authored declarations"), "{err}");

    // Now place `leaf` inside parent:
    // (1) Leaving `X1.out` (`can_leave_open = true`) open via `no_connect()` while
    //     feeding `X1.vdd` (`left` + `right`) via parent wire PASSES emit & validate!
    let parent_lib = Library {
        top: "parent".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            Cell {
                name: "parent".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![Shape {
                        layer: "m1".to_string(),
                        net: "vdd".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 600, 300)),
                        ..Default::default()
                    }],
                    pins: vec![Pin {
                        layer: "m1".to_string(),
                        net: "vdd".to_string(),
                        rect: MessageField::some(rect_msg(0, 0, 600, 300)),
                        ..Default::default()
                    }],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "leaf".to_string(),
                        x: 0,
                        y: 0,
                        rotation: 0,
                        mirror: false,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            leaf_lib.cells[0].clone(),
        ],
        ..Default::default()
    };
    let parent_cells = dir.write("parent_cells.binpb", &parent_lib.encode_to_vec());
    let leaf_pub_msg: PhysicalInterface =
        build_decode::decode(&std::fs::read(&leaf_pub).unwrap()).unwrap();
    let leaf_pub_digest = interface_digest(&leaf_pub_msg);
    let placed_x1 = physical_interface_rust_proto::ledare::PlacedInstanceBinding {
        instance: "X1".to_string(),
        child_field: "stage".to_string(),
        child_target_label: "@@//blocks/leaf:leaf".to_string(),
        child_top_cell: "leaf".to_string(),
        child_interface_digest: leaf_pub_digest,
        ..Default::default()
    };
    let parent_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "parent".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        instances: vec![placed_x1.clone()],
        run_contributions: vec![RunContribution {
            contribution_id: "c:0".to_string(),
            run_id: "w0".to_string(),
            layer: "m1".to_string(),
            net: "vdd".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 600, 300)),
            shape_index: 0,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_db_path = dir.write("parent_db.binpb", &parent_db.encode_to_vec());
    let child_arg =
        format!("--child=stage|{leaf_cells}|{leaf_pub}|{leaf_ident}|@@//blocks/leaf:leaf");

    let parent_ok_ckt = Package {
        top: "parent".to_string(),
        modules: vec![Module {
            name: "parent".to_string(),
            ports: vec![Port {
                name: "vdd".to_string(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Instance {
                    name: "X1".to_string(),
                    module: "leaf".to_string(),
                    connections: vec![
                        Connection {
                            port: "vdd".to_string(),
                            net: "vdd".to_string(),
                            ..Default::default()
                        },
                        Connection {
                            port: "out".to_string(),
                            net: "X1.out".to_string(),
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
    let parent_ok_ckt_path = dir.write("parent_ok_ckt.binpb", &parent_ok_ckt.encode_to_vec());
    let parent_ok_bindings = SchematicBindings {
        module: "parent".to_string(),
        ports: vec![PortBinding {
            name: "vdd".to_string(),
            no_connect: false,
            ..Default::default()
        }],
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "stage".to_string(),
            open_ports: vec![OpenPort {
                port: "out".to_string(),
                net: "X1.out".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_ok_bind_path =
        dir.write("parent_ok_bind.binpb", &parent_ok_bindings.encode_to_vec());
    let parent_ok_auth = dir.write(
        "parent_ok_auth.binpb",
        &authored_from_cells(&parent_cells, &parent_ok_ckt_path),
    );
    let p_ok_cand = dir.path_of("p_ok_cand.binpb");
    let p_ok_rep = dir.path_of("p_ok_rep.binpb");
    let p_ok_pub = dir.path_of("p_ok_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_ok_ckt_path}"),
        format!("--bindings={parent_ok_bind_path}"),
        format!("--authored-interface={parent_ok_auth}"),
        format!("--drawing-bindings={parent_db_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--candidate={p_ok_cand}"),
        format!("--report={p_ok_rep}"),
    ])
    .unwrap();
    let p_ok_rep_msg: InterfaceReport =
        build_decode::decode(&std::fs::read(&p_ok_rep).unwrap()).unwrap();
    assert!(p_ok_rep_msg.passed, "{:?}", p_ok_rep_msg.entries);
    run(&[
        s("validate"),
        format!("--candidate={p_ok_cand}"),
        format!("--report={p_ok_rep}"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_ok_ckt_path}"),
        format!("--bindings={parent_ok_bind_path}"),
        format!("--authored-interface={parent_ok_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        child_arg.clone(),
        format!("--output={p_ok_pub}"),
    ])
    .unwrap();

    // (2) Leaving `X1.vdd` (`can_leave_open = false`) open via `no_connect()` MUST
    //     fail BOTH `emit` (report.passed == false) AND `validate`!
    let parent_bad_lib = Library {
        top: "parent_bad".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            Cell {
                name: "parent_bad".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    pins: vec![Pin {
                        layer: "m1".to_string(),
                        net: "out".to_string(),
                        rect: MessageField::some(rect_msg(0, 400, 200, 700)),
                        ..Default::default()
                    }],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "leaf".to_string(),
                        x: 0,
                        y: 0,
                        rotation: 0,
                        mirror: false,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            leaf_lib.cells[0].clone(),
        ],
        ..Default::default()
    };
    let parent_bad_cells = dir.write("parent_bad_cells.binpb", &parent_bad_lib.encode_to_vec());
    let parent_bad_ckt = Package {
        top: "parent_bad".to_string(),
        modules: vec![Module {
            name: "parent_bad".to_string(),
            ports: vec![Port {
                name: "out".to_string(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Instance {
                    name: "X1".to_string(),
                    module: "leaf".to_string(),
                    connections: vec![
                        Connection {
                            port: "vdd".to_string(),
                            net: "X1.vdd".to_string(),
                            ..Default::default()
                        },
                        Connection {
                            port: "out".to_string(),
                            net: "out".to_string(),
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
    let parent_bad_ckt_path = dir.write("parent_bad_ckt.binpb", &parent_bad_ckt.encode_to_vec());
    let parent_bad_bind = SchematicBindings {
        module: "parent_bad".to_string(),
        ports: vec![PortBinding {
            name: "out".to_string(),
            no_connect: false,
            ..Default::default()
        }],
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "stage".to_string(),
            open_ports: vec![OpenPort {
                port: "vdd".to_string(),
                net: "X1.vdd".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_bad_bind_path = dir.write("parent_bad_bind.binpb", &parent_bad_bind.encode_to_vec());
    let parent_bad_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "parent_bad".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        instances: vec![placed_x1],
        ..Default::default()
    };
    let parent_bad_db_path = dir.write("parent_bad_db.binpb", &parent_bad_db.encode_to_vec());
    let parent_bad_auth = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![InterfacePort {
            name: "out".to_string(),
            single_unnamed_pin: true,
            pins: vec![InterfacePin {
                key: String::new(),
                layer: "m1".to_string(),
                region: MessageField::some(
                    Region::from_rects([Rect::new(0, 400, 200, 700)])
                        .unwrap()
                        .to_proto(),
                ),
                origins: vec![PinOrigin {
                    instance: "X1".to_string(),
                    port: "out".to_string(),
                    pin_key: String::new(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_bad_auth_path = dir.write("parent_bad_auth.binpb", &parent_bad_auth.encode_to_vec());
    let p_bad_cand = dir.path_of("p_bad_cand.binpb");
    let p_bad_rep = dir.path_of("p_bad_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={parent_bad_cells}"),
        format!("--circuit={parent_bad_ckt_path}"),
        format!("--bindings={parent_bad_bind_path}"),
        format!("--drawing-bindings={parent_bad_db_path}"),
        format!("--authored-interface={parent_bad_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent_bad:parent_bad"),
        s("--pdk=gf180mcuD"),
        child_arg.clone(),
        format!("--candidate={p_bad_cand}"),
        format!("--report={p_bad_rep}"),
    ])
    .unwrap();
    let p_bad_rep_msg: InterfaceReport =
        build_decode::decode(&std::fs::read(&p_bad_rep).unwrap()).unwrap();
    assert!(
        !p_bad_rep_msg.passed,
        "no_connect() on can_leave_open=false must fail emit"
    );
    assert!(p_bad_rep_msg.entries.iter().any(|e| {
        e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            && e.diagnostics.iter().any(|d| d.rule == "no_connect")
    }));

    // Even if someone forges a passing report by dropping the `no_connect`
    // violation entry while keeping derived `can_leave_open`, `validate`
    // independently rejects `no_connect()` on `can_leave_open == false`!
    let mut forged_rep = p_bad_rep_msg;
    forged_rep.passed = true;
    forged_rep
        .entries
        .retain(|e| e.key.starts_with("external_wiring:can_leave_open:"));
    let forged_rep_path = dir.write("forged_rep.binpb", &forged_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={p_bad_cand}"),
        format!("--report={forged_rep_path}"),
        format!("--cells={parent_bad_cells}"),
        format!("--circuit={parent_bad_ckt_path}"),
        format!("--bindings={parent_bad_bind_path}"),
        format!("--authored-interface={parent_bad_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        child_arg,
        format!("--output={}", dir.path_of("forged_pub.binpb")),
    ])
    .expect_err("validate must independently reject no_connect() on can_leave_open=false");
    assert!(err.contains("can_leave_open=false"), "{err}");
}

#[test]
fn cli_whole_forward_preserves_any_of_into_grandparent_and_rejects_tampered_resolved_connects() {
    use cell_rust_proto::ledare::{
        Cell as CellMsg, Geometry as CellGeom, Library, Placement, Shape,
    };
    use circuit_rust_proto::ledare::{Connection, Instance, Module, Netlist, Package, Port};
    use declarations_rust_proto::ledare::procedural::{
        InstanceBinding, PortBinding, SchematicBindings,
    };
    use physical_interface_rust_proto::ledare::{
        ChildRequirementOrigin, ContributionKind, DrawingBindings, LayerOwnership, PinOrigin,
        PlacedInstanceBinding, RunContribution, TerminalPiece,
    };

    let dir = TempDir::new("whole_forward_any_of_cli");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 10));

    let rect_msg = |x0: i64, y0: i64, x1: i64, y1: i64| cell_rust_proto::ledare::Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let slab = |x0: i64, y0: i64, x1: i64, y1: i64| {
        MessageField::some(
            Region::from_rects([Rect::new(x0, y0, x1, y1)])
                .unwrap()
                .to_proto(),
        )
    };

    // 1. Leaf with `y` exposing `left` and `right` under `any_of = ["left", "right"]`.
    let leaf_lib = Library {
        top: "leaf".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMsg {
            name: "leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(CellGeom {
                shapes: vec![Shape {
                    layer: "m1".to_string(),
                    net: "y".to_string(),
                    rect: MessageField::some(rect_msg(0, 0, 800, 300)),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_cells = dir.write("leaf_cells.binpb", &leaf_lib.encode_to_vec());
    let leaf_ckt = dir.write("leaf_ckt.binpb", &simple_package("leaf", &[("y", "")]));
    let leaf_bind = dir.write(
        "leaf_bind.binpb",
        &simple_bindings("leaf", &[("y", false, "")], &[]),
    );
    let leaf_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "leaf".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        run_contributions: vec![RunContribution {
            contribution_id: "c0".to_string(),
            run_id: "y_wire".to_string(),
            layer: "m1".to_string(),
            net: "y".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 800, 300)),
            shape_index: 0,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        }],
        layer_ownership: vec![LayerOwnership {
            layer: "m1".to_string(),
            net: "y".to_string(),
            owner_id: "y_wire".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 800, 300)),
            shape_index: 0,
            ..Default::default()
        }],
        terminal_pieces: vec![TerminalPiece {
            piece_id: "t0".to_string(),
            owner: "M1".to_string(),
            terminal: "d".to_string(),
            layer: "m1".to_string(),
            net: "y".to_string(),
            rect: MessageField::some(rect_msg(0, 0, 800, 300)),
            shape_index: 0,
            endpoints: vec!["M1.d".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_db_path = dir.write("leaf_db.binpb", &leaf_db.encode_to_vec());
    let leaf_auth = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![InterfacePort {
            name: "y".to_string(),
            pins: vec![
                InterfacePin {
                    key: "left".to_string(),
                    layer: "m1".to_string(),
                    region: slab(0, 0, 200, 300),
                    ..Default::default()
                },
                InterfacePin {
                    key: "right".to_string(),
                    layer: "m1".to_string(),
                    region: slab(600, 0, 800, 300),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        requirements: vec![Requirement {
            port: "y".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                pin_keys: vec!["left".to_string(), "right".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_auth_path = dir.write("leaf_auth.binpb", &leaf_auth.encode_to_vec());
    let l_cand = dir.path_of("l_cand.binpb");
    let l_rep = dir.path_of("l_rep.binpb");
    let l_pub = dir.path_of("l_pub.binpb");
    let l_id = dir.path_of("l_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_ckt}"),
        format!("--bindings={leaf_bind}"),
        format!("--drawing-bindings={leaf_db_path}"),
        format!("--authored-interface={leaf_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={l_cand}"),
        format!("--report={l_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={l_cand}"),
        format!("--report={l_rep}"),
        format!("--cells={leaf_cells}"),
        format!("--circuit={leaf_ckt}"),
        format!("--bindings={leaf_bind}"),
        format!("--authored-interface={leaf_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={l_pub}"),
        format!("--output-identity={l_id}"),
    ])
    .unwrap();
    let leaf_pub_msg: PhysicalInterface =
        build_decode::decode(&std::fs::read(&l_pub).unwrap()).unwrap();
    let leaf_child_arg = format!("--child=stage|{leaf_cells}|{l_pub}|{l_id}|@@//blocks/leaf:leaf");

    // 2. Transparent wrapper using `WholeForward` over `X1.y` (authored with empty
    //    `resolved_connects`; emission resolves and publication preserves `any_of`).
    let wrap_lib = Library {
        top: "wrap".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMsg {
                name: "wrap".to_string(),
                body: Some(cell::Body::Geometry(Box::new(CellGeom {
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "leaf".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            leaf_lib.cells[0].clone(),
        ],
        ..Default::default()
    };
    let wrap_cells = dir.write("wrap_cells.binpb", &wrap_lib.encode_to_vec());
    let wrap_ckt = Package {
        top: "wrap".to_string(),
        modules: vec![Module {
            name: "wrap".to_string(),
            ports: vec![Port {
                name: "y".to_string(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Instance {
                    name: "X1".to_string(),
                    module: "leaf".to_string(),
                    connections: vec![Connection {
                        port: "y".to_string(),
                        net: "y".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let wrap_ckt_path = dir.write("wrap_ckt.binpb", &wrap_ckt.encode_to_vec());
    let wrap_bind = SchematicBindings {
        module: "wrap".to_string(),
        ports: vec![PortBinding {
            name: "y".to_string(),
            ..Default::default()
        }],
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "stage".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let wrap_bind_path = dir.write("wrap_bind.binpb", &wrap_bind.encode_to_vec());
    let wrap_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "wrap".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        instances: vec![PlacedInstanceBinding {
            instance: "X1".to_string(),
            child_field: "stage".to_string(),
            child_target_label: "@@//blocks/leaf:leaf".to_string(),
            child_top_cell: "leaf".to_string(),
            child_interface_digest: interface_digest(&leaf_pub_msg),
            ..Default::default()
        }],
        ..Default::default()
    };
    let wrap_db_path = dir.write("wrap_db.binpb", &wrap_db.encode_to_vec());
    let wrap_auth = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![InterfacePort {
            name: "y".to_string(),
            pins: vec![
                InterfacePin {
                    key: "left".to_string(),
                    layer: "m1".to_string(),
                    region: slab(0, 0, 200, 300),
                    origins: vec![PinOrigin {
                        instance: "X1".to_string(),
                        port: "y".to_string(),
                        pin_key: "left".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                InterfacePin {
                    key: "right".to_string(),
                    layer: "m1".to_string(),
                    region: slab(600, 0, 800, 300),
                    origins: vec![PinOrigin {
                        instance: "X1".to_string(),
                        port: "y".to_string(),
                        pin_key: "right".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        requirements: vec![Requirement {
            port: "y".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Child(Box::new(
                    ChildRequirementOrigin {
                        instance: "X1".to_string(),
                        child_port: "y".to_string(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    pin_keys: vec!["left".to_string(), "right".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let wrap_auth_path = dir.write("wrap_auth.binpb", &wrap_auth.encode_to_vec());
    let w_cand = dir.path_of("w_cand.binpb");
    let w_rep = dir.path_of("w_rep.binpb");
    let w_pub = dir.path_of("w_pub.binpb");
    let w_id = dir.path_of("w_id.binpb");
    run(&[
        s("emit"),
        format!("--cells={wrap_cells}"),
        format!("--circuit={wrap_ckt_path}"),
        format!("--bindings={wrap_bind_path}"),
        format!("--drawing-bindings={wrap_db_path}"),
        format!("--authored-interface={wrap_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/wrap:wrap"),
        s("--pdk=gf180mcuD"),
        leaf_child_arg.clone(),
        format!("--candidate={w_cand}"),
        format!("--report={w_rep}"),
    ])
    .unwrap();
    let w_rep_msg: InterfaceReport = build_decode::decode(&std::fs::read(&w_rep).unwrap()).unwrap();
    assert!(
        w_rep_msg.checked && w_rep_msg.passed,
        "wrapper emit must pass: {:?}",
        w_rep_msg.entries
    );
    run(&[
        s("validate"),
        format!("--candidate={w_cand}"),
        format!("--report={w_rep}"),
        format!("--cells={wrap_cells}"),
        format!("--circuit={wrap_ckt_path}"),
        format!("--bindings={wrap_bind_path}"),
        format!("--authored-interface={wrap_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        leaf_child_arg.clone(),
        format!("--output={w_pub}"),
        format!("--output-identity={w_id}"),
    ])
    .unwrap();
    let wrap_pub_msg: PhysicalInterface =
        build_decode::decode(&std::fs::read(&w_pub).unwrap()).unwrap();
    match &wrap_pub_msg.requirements[0].kind {
        Some(requirement::Kind::WholeForward(fwd)) => {
            assert_eq!(
                fwd.resolved_connects,
                vec![ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    pin_keys: vec!["left".to_string(), "right".to_string()],
                    ..Default::default()
                }]
            );
        }
        other => panic!("expected WholeForward requirement, got {other:?}"),
    }

    // Tampering with `resolved_connects` on candidate (flipping `any_of` -> `all_of`
    // even with a matching candidate_digest in report) MUST be rejected by `validate`.
    let mut tampered_cand = wrap_pub_msg.clone();
    if let Some(requirement::Kind::WholeForward(fwd)) = &mut tampered_cand.requirements[0].kind {
        fwd.resolved_connects[0].form = EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF);
    }
    let mut tampered_rep = w_rep_msg;
    tampered_rep.candidate_digest = interface_digest(&tampered_cand);
    let tampered_cand_path = dir.write("w_tamp_cand.binpb", &tampered_cand.encode_to_vec());
    let tampered_rep_path = dir.write("w_tamp_rep.binpb", &tampered_rep.encode_to_vec());
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={tampered_cand_path}"),
            format!("--report={tampered_rep_path}"),
            format!("--cells={wrap_cells}"),
            format!("--circuit={wrap_ckt_path}"),
            format!("--bindings={wrap_bind_path}"),
            format!("--authored-interface={wrap_auth_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            leaf_child_arg,
            format!("--output={}", dir.path_of("w_tamp_pub.binpb")),
        ])
        .is_err(),
        "validate must reject tampered WholeForward resolved_connects"
    );

    // 3. Grandparent placing ONLY the published wrapper (no access to leaf!) and
    //    exporting ONLY `left` -> PASSES!
    let gp_lib = Library {
        top: "gp".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMsg {
                name: "gp".to_string(),
                body: Some(cell::Body::Geometry(Box::new(CellGeom {
                    placements: vec![Placement {
                        name: "W1".to_string(),
                        cell: "wrap".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            wrap_lib.cells[0].clone(),
            leaf_lib.cells[0].clone(),
        ],
        ..Default::default()
    };
    let gp_cells = dir.write("gp_cells.binpb", &gp_lib.encode_to_vec());
    let gp_ckt = Package {
        top: "gp".to_string(),
        modules: vec![Module {
            name: "gp".to_string(),
            ports: vec![Port {
                name: "y".to_string(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![Instance {
                    name: "W1".to_string(),
                    module: "wrap".to_string(),
                    connections: vec![Connection {
                        port: "y".to_string(),
                        net: "y".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let gp_ckt_path = dir.write("gp_ckt.binpb", &gp_ckt.encode_to_vec());
    let gp_bind = SchematicBindings {
        module: "gp".to_string(),
        ports: vec![PortBinding {
            name: "y".to_string(),
            ..Default::default()
        }],
        instances: vec![InstanceBinding {
            name: "W1".to_string(),
            child_field: "wrap".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let gp_bind_path = dir.write("gp_bind.binpb", &gp_bind.encode_to_vec());
    let gp_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "gp".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        instances: vec![PlacedInstanceBinding {
            instance: "W1".to_string(),
            child_field: "wrap".to_string(),
            child_target_label: "@@//blocks/wrap:wrap".to_string(),
            child_top_cell: "wrap".to_string(),
            child_interface_digest: interface_digest(&wrap_pub_msg),
            ..Default::default()
        }],
        ..Default::default()
    };
    let gp_db_path = dir.write("gp_db.binpb", &gp_db.encode_to_vec());
    let gp_auth = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![InterfacePort {
            name: "y".to_string(),
            single_unnamed_pin: true,
            pins: vec![InterfacePin {
                key: String::new(),
                layer: "m1".to_string(),
                region: slab(0, 0, 200, 300),
                origins: vec![PinOrigin {
                    instance: "W1".to_string(),
                    port: "y".to_string(),
                    pin_key: "left".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let gp_auth_path = dir.write("gp_auth.binpb", &gp_auth.encode_to_vec());
    let wrap_child_arg = format!("--child=wrap|{wrap_cells}|{w_pub}|{w_id}|@@//blocks/wrap:wrap");
    let gp_cand = dir.path_of("gp_cand.binpb");
    let gp_rep = dir.path_of("gp_rep.binpb");
    let gp_pub = dir.path_of("gp_pub.binpb");
    run(&[
        s("emit"),
        format!("--cells={gp_cells}"),
        format!("--circuit={gp_ckt_path}"),
        format!("--bindings={gp_bind_path}"),
        format!("--drawing-bindings={gp_db_path}"),
        format!("--authored-interface={gp_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/gp:gp"),
        s("--pdk=gf180mcuD"),
        wrap_child_arg.clone(),
        format!("--candidate={gp_cand}"),
        format!("--report={gp_rep}"),
    ])
    .unwrap();
    let gp_rep_msg: InterfaceReport =
        build_decode::decode(&std::fs::read(&gp_rep).unwrap()).unwrap();
    assert!(
        gp_rep_msg.checked && gp_rep_msg.passed,
        "grandparent exporting only left of whole-forwarded any_of must pass: {:?}",
        gp_rep_msg.entries
    );
    run(&[
        s("validate"),
        format!("--candidate={gp_cand}"),
        format!("--report={gp_rep}"),
        format!("--cells={gp_cells}"),
        format!("--circuit={gp_ckt_path}"),
        format!("--bindings={gp_bind_path}"),
        format!("--authored-interface={gp_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        wrap_child_arg.clone(),
        format!("--output={gp_pub}"),
    ])
    .unwrap();
    assert!(Path::new(&gp_pub).exists());

    // 4. Grandparent placing the same published wrapper but feeding NEITHER `left`
    //    nor `right` (exporting an unrelated parent wire) -> FAILS emit & validate!
    let gp_bad_lib = Library {
        top: "gp_bad".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMsg {
                name: "gp_bad".to_string(),
                body: Some(cell::Body::Geometry(Box::new(CellGeom {
                    shapes: vec![Shape {
                        layer: "m1".to_string(),
                        net: "y".to_string(),
                        rect: MessageField::some(rect_msg(1000, 0, 1200, 300)),
                        ..Default::default()
                    }],
                    placements: vec![Placement {
                        name: "W1".to_string(),
                        cell: "wrap".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            wrap_lib.cells[0].clone(),
            leaf_lib.cells[0].clone(),
        ],
        ..Default::default()
    };
    let gp_bad_cells = dir.write("gp_bad_cells.binpb", &gp_bad_lib.encode_to_vec());
    let mut gp_bad_ckt = gp_ckt;
    gp_bad_ckt.top = "gp_bad".to_string();
    gp_bad_ckt.modules[0].name = "gp_bad".to_string();
    let gp_bad_ckt_path = dir.write("gp_bad_ckt.binpb", &gp_bad_ckt.encode_to_vec());
    let mut gp_bad_bind = gp_bind;
    gp_bad_bind.module = "gp_bad".to_string();
    let gp_bad_bind_path = dir.write("gp_bad_bind.binpb", &gp_bad_bind.encode_to_vec());
    let gp_bad_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "gp_bad".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        run_contributions: vec![RunContribution {
            contribution_id: "c0".to_string(),
            run_id: "y_unconnected".to_string(),
            layer: "m1".to_string(),
            net: "y".to_string(),
            rect: MessageField::some(rect_msg(1000, 0, 1200, 300)),
            shape_index: 0,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        }],
        layer_ownership: vec![LayerOwnership {
            layer: "m1".to_string(),
            net: "y".to_string(),
            owner_id: "y_unconnected".to_string(),
            rect: MessageField::some(rect_msg(1000, 0, 1200, 300)),
            shape_index: 0,
            ..Default::default()
        }],
        instances: gp_db.instances,
        ..Default::default()
    };
    let gp_bad_db_path = dir.write("gp_bad_db.binpb", &gp_bad_db.encode_to_vec());
    let gp_bad_auth = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        ports: vec![InterfacePort {
            name: "y".to_string(),
            single_unnamed_pin: true,
            pins: vec![InterfacePin {
                key: String::new(),
                layer: "m1".to_string(),
                region: slab(1000, 0, 1200, 300),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let gp_bad_auth_path = dir.write("gp_bad_auth.binpb", &gp_bad_auth.encode_to_vec());
    let gp_bad_cand = dir.path_of("gp_bad_cand.binpb");
    let gp_bad_rep = dir.path_of("gp_bad_rep.binpb");
    run(&[
        s("emit"),
        format!("--cells={gp_bad_cells}"),
        format!("--circuit={gp_bad_ckt_path}"),
        format!("--bindings={gp_bad_bind_path}"),
        format!("--drawing-bindings={gp_bad_db_path}"),
        format!("--authored-interface={gp_bad_auth_path}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/gp_bad:gp_bad"),
        s("--pdk=gf180mcuD"),
        wrap_child_arg.clone(),
        format!("--candidate={gp_bad_cand}"),
        format!("--report={gp_bad_rep}"),
    ])
    .unwrap();
    let gp_bad_rep_msg: InterfaceReport =
        build_decode::decode(&std::fs::read(&gp_bad_rep).unwrap()).unwrap();
    assert!(
        gp_bad_rep_msg.checked && !gp_bad_rep_msg.passed,
        "grandparent feeding neither pin of whole-forwarded any_of must fail"
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={gp_bad_cand}"),
            format!("--report={gp_bad_rep}"),
            format!("--cells={gp_bad_cells}"),
            format!("--circuit={gp_bad_ckt_path}"),
            format!("--bindings={gp_bad_bind_path}"),
            format!("--authored-interface={gp_bad_auth_path}"),
            format!("--pdk-descriptor={pdk_desc}"),
            wrap_child_arg,
            format!("--output={}", dir.path_of("gp_bad_pub.binpb")),
        ])
        .is_err(),
        "validate must reject grandparent feeding neither pin"
    );
}

#[test]
fn derive_outline_allows_post_edit_bbox_growth_on_emit_and_validate() {
    let dir = TempDir::new("derive_outline_post_edit");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));

    // Simulate a `layout_edit` fixture: authored interface records the pre-edit outline
    // [0, 0, 1000, 1000], while the post-edit cell library has an extra shape extending to x1=1500.
    let mut lib: Library =
        build_decode::decode(&simple_library("leaf", "gf180mcuD", false, vec![])).unwrap();
    if let Some(cell::Body::Geometry(geom)) = &mut lib.cells[0].body {
        geom.shapes.push(Shape {
            layer: "m1".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(rect_msg(1000, 0, 1500, 200)),
            ..Default::default()
        });
    }
    let cells = dir.write("cells.binpb", &lib.encode_to_vec());
    let circuit = dir.write(
        "circuit.binpb",
        &simple_package("leaf", &[("a", ""), ("y", "")]),
    );
    let bindings = dir.write(
        "bindings.binpb",
        &simple_bindings("leaf", &[("a", false, ""), ("y", false, "")], &[]),
    );
    let authored_msg = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        outline: MessageField::some(rect_msg(0, 0, 1000, 1000)),
        ports: vec![
            InterfacePort {
                name: "a".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(0, 0, 200, 200)])
                            .unwrap()
                            .to_proto(),
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "y".to_string(),
                single_unnamed_pin: true,
                pins: vec![InterfacePin {
                    key: String::new(),
                    layer: "m1".to_string(),
                    region: MessageField::some(
                        Region::from_rects([Rect::new(800, 0, 1000, 200)])
                            .unwrap()
                            .to_proto(),
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let authored = dir.write("authored.binpb", &authored_msg.encode_to_vec());

    // Without --derive-outline, the mismatched pre-edit outline fails emit.
    let cand_fail = dir.path_of("cand_fail.binpb");
    let rep_fail = dir.path_of("rep_fail.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={authored}"),
        format!("--candidate={cand_fail}"),
        format!("--report={rep_fail}"),
    ])
    .unwrap();
    let fail_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&rep_fail).unwrap()).unwrap();
    assert!(
        fail_report.checked && !fail_report.passed,
        "stale pre-edit outline without --derive-outline must fail"
    );

    // With --derive-outline on both emit and validate, outline is derived from the post-edit
    // drawn bounding box and publication succeeds with matching declarations_digest.
    let cand_ok = dir.path_of("cand_ok.binpb");
    let rep_ok = dir.path_of("rep_ok.binpb");
    let pub_ok = dir.path_of("pub_ok.binpb");
    let id_ok = dir.path_of("id_ok.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        s("--derive-outline"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--authored-interface={authored}"),
        format!("--candidate={cand_ok}"),
        format!("--report={rep_ok}"),
    ])
    .unwrap();
    let ok_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&rep_ok).unwrap()).unwrap();
    assert!(
        ok_report.checked && ok_report.passed,
        "emit with --derive-outline must pass: {:?}",
        ok_report.entries
    );
    run(&[
        s("validate"),
        s("--derive-outline"),
        format!("--candidate={cand_ok}"),
        format!("--report={rep_ok}"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--authored-interface={authored}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--output={pub_ok}"),
        format!("--output-identity={id_ok}"),
    ])
    .unwrap();
    let published: PhysicalInterface =
        build_decode::decode(&std::fs::read(&pub_ok).unwrap()).unwrap();
    assert_eq!(
        published.outline.as_option(),
        Some(&rect_msg(0, 0, 1500, 500))
    );

    // Omitting --derive-outline on validate must fail declarations_digest / outline verification.
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand_ok}"),
            format!("--report={rep_ok}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--bindings={bindings}"),
            format!("--authored-interface={authored}"),
            format!("--pdk-descriptor={pdk_desc}"),
            s("--target-label=@@//blocks/leaf:leaf"),
            s("--pdk=gf180mcuD"),
            format!("--output={}", dir.path_of("pub_mismatch.binpb")),
        ])
        .is_err(),
        "validate without --derive-outline must reject candidate emitted with --derive-outline"
    );
}

#[test]
fn checked_emit_and_validate_require_authored_interface_while_external_gds_stays_unchecked() {
    let dir = TempDir::new("require_authored");
    let pdk_desc = dir.write("pdk.binpb", &pdk_descriptor_bytes("gf180mcuD", 5));
    let cells = dir.write(
        "leaf_cells.binpb",
        &simple_library("leaf", "gf180mcuD", false, vec![]),
    );
    let circuit = dir.write(
        "leaf_circuit.binpb",
        &simple_package("leaf", &[("a", "sig"), ("y", "sig")]),
    );
    let bindings = dir.write(
        "leaf_bindings.binpb",
        &simple_bindings("leaf", &[("a", false, "sig"), ("y", false, "sig")], &[]),
    );

    // 1. `emit --checked` without `--authored-interface` produces a failing
    //    checked report and marks the candidate unchecked.
    let cand = dir.path_of("cand.binpb");
    let rep = dir.path_of("rep.binpb");
    let pub_out = dir.path_of("pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={cand}"),
        format!("--report={rep}"),
    ])
    .unwrap();
    let cand_msg: PhysicalInterface = build_decode::decode(&std::fs::read(&cand).unwrap()).unwrap();
    let rep_msg: InterfaceReport = build_decode::decode(&std::fs::read(&rep).unwrap()).unwrap();
    assert!(rep_msg.checked);
    assert!(!rep_msg.passed);
    assert!(cand_msg.identity.as_option().unwrap().unchecked);
    assert!(
        rep_msg.entries.iter().any(|e| {
            e.key == "structure:authored"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                && e.diagnostics
                    .iter()
                    .any(|d| d.message.contains("--authored-interface"))
        }),
        "expected structure:authored violation, got: {:?}",
        rep_msg.entries
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={cand}"),
            format!("--report={rep}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--bindings={bindings}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--output={pub_out}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&pub_out).exists());

    // 2. Even a forged passing checked candidate + report without `--authored-interface`
    //    is unconditionally rejected by `validate`.
    let mut forged_cand = cand_msg;
    forged_cand.identity.as_option_mut().unwrap().unchecked = false;
    let forged_cand_path = dir.write("forged_cand.binpb", &forged_cand.encode_to_vec());
    let mut forged_rep = rep_msg;
    forged_rep.identity = forged_cand.identity.clone();
    forged_rep.candidate_digest = interface_digest(&forged_cand);
    forged_rep.passed = true;
    forged_rep.entries.clear();
    let forged_rep_path = dir.write("forged_rep.binpb", &forged_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={forged_cand_path}"),
        format!("--report={forged_rep_path}"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={pub_out}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("--authored-interface"),
        "expected validate error naming --authored-interface, got: {err}"
    );
    assert!(!Path::new(&pub_out).exists());

    // 3. `ExternalGds` without `--authored-interface` continues to project as
    //    unchecked for inspection and is refused by `validate`.
    let ext_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "ext_macro".to_string(),
        cells: vec![Cell {
            name: "ext_macro".to_string(),
            body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                gds: b"EXT_GDS".to_vec(),
                cell: "ext_macro".to_string(),
                pins: vec![Pin {
                    layer: "m1".to_string(),
                    rect: MessageField::some(rect_msg(0, 0, 400, 400)),
                    net: "a".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let ext_cells = dir.write("ext_cells.binpb", &ext_lib.encode_to_vec());
    let ext_circuit = dir.write("ext_ckt.binpb", &simple_package("ext_macro", &[("a", "")]));
    let ext_cand = dir.path_of("ext_cand.binpb");
    let ext_rep = dir.path_of("ext_rep.binpb");
    let ext_pub = dir.path_of("ext_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={ext_cells}"),
        format!("--circuit={ext_circuit}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//ext:macro"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={ext_cand}"),
        format!("--report={ext_rep}"),
    ])
    .unwrap();
    let ext_iface: PhysicalInterface =
        build_decode::decode(&std::fs::read(&ext_cand).unwrap()).unwrap();
    let ext_report: InterfaceReport =
        build_decode::decode(&std::fs::read(&ext_rep).unwrap()).unwrap();
    assert!(ext_iface.identity.as_option().unwrap().unchecked);
    assert!(!ext_report.checked);
    assert!(!ext_report.passed);
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={ext_cand}"),
            format!("--report={ext_rep}"),
            format!("--cells={ext_cells}"),
            format!("--circuit={ext_circuit}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--output={ext_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&ext_pub).exists());

    // 4. A zero-byte `--authored-interface` file must NOT infer ports from drawn
    //    pins on a block whose schematic has ports; both `emit` and `validate` refuse it.
    let empty_auth = dir.write("empty_auth.binpb", &[]);
    let empty_cand = dir.path_of("empty_cand.binpb");
    let empty_rep = dir.path_of("empty_rep.binpb");
    let empty_pub = dir.path_of("empty_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--authored-interface={empty_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/leaf:leaf"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={empty_cand}"),
        format!("--report={empty_rep}"),
    ])
    .unwrap();
    let empty_rep_msg: InterfaceReport =
        build_decode::decode(&std::fs::read(&empty_rep).unwrap()).unwrap();
    assert!(empty_rep_msg.checked);
    assert!(!empty_rep_msg.passed);
    assert!(
        empty_rep_msg.entries.iter().any(|e| {
            e.key == "declaration:ports"
                && e.status
                    == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "expected declaration:ports violation on zero-byte authored interface, got: {:?}",
        empty_rep_msg.entries
    );
    assert!(
        run(&[
            s("validate"),
            format!("--candidate={empty_cand}"),
            format!("--report={empty_rep}"),
            format!("--cells={cells}"),
            format!("--circuit={circuit}"),
            format!("--bindings={bindings}"),
            format!("--authored-interface={empty_auth}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--output={empty_pub}"),
        ])
        .is_err()
    );
    let mut forged_empty_cand: PhysicalInterface =
        build_decode::decode(&std::fs::read(&empty_cand).unwrap()).unwrap();
    let drawn_auth: PhysicalInterface =
        build_decode::decode(&authored_from_cells(&cells, &circuit)).unwrap();
    forged_empty_cand.ports = drawn_auth.ports;
    for port in &mut forged_empty_cand.ports {
        port.group = "sig".to_string();
    }
    let forged_empty_cand_path = dir.write(
        "forged_empty_cand.binpb",
        &forged_empty_cand.encode_to_vec(),
    );
    let mut forged_empty_rep = empty_rep_msg;
    forged_empty_rep.candidate_digest = interface_digest(&forged_empty_cand);
    forged_empty_rep.passed = true;
    forged_empty_rep.entries.clear();
    let forged_empty_rep_path =
        dir.write("forged_empty_rep.binpb", &forged_empty_rep.encode_to_vec());
    let err = run(&[
        s("validate"),
        format!("--candidate={forged_empty_cand_path}"),
        format!("--report={forged_empty_rep_path}"),
        format!("--cells={cells}"),
        format!("--circuit={circuit}"),
        format!("--bindings={bindings}"),
        format!("--authored-interface={empty_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={empty_pub}"),
    ])
    .unwrap_err();
    assert!(
        err.contains("authored ports"),
        "expected validate error about missing authored ports, got: {err}"
    );
    assert!(!Path::new(&empty_pub).exists());

    // 5. A legitimate zero-port circuit with empty authored `ports` still publishes cleanly.
    let zero_lib = Library {
        pdk: "gf180mcuD".to_string(),
        top: "zero_leaf".to_string(),
        cells: vec![Cell {
            name: "zero_leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![Shape {
                    layer: "m1".to_string(),
                    rect: MessageField::some(rect_msg(0, 0, 200, 200)),
                    net: "internal".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let zero_cells = dir.write("zero_cells.binpb", &zero_lib.encode_to_vec());
    let zero_circuit = dir.write("zero_ckt.binpb", &simple_package("zero_leaf", &[]));
    let zero_bindings = dir.write("zero_bind.binpb", &simple_bindings("zero_leaf", &[], &[]));
    let zero_auth = dir.write(
        "zero_auth.binpb",
        &PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let zero_cand = dir.path_of("zero_cand.binpb");
    let zero_rep = dir.path_of("zero_rep.binpb");
    let zero_pub = dir.path_of("zero_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={zero_cells}"),
        format!("--circuit={zero_circuit}"),
        format!("--bindings={zero_bindings}"),
        format!("--authored-interface={zero_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/zero:zero"),
        s("--pdk=gf180mcuD"),
        format!("--candidate={zero_cand}"),
        format!("--report={zero_rep}"),
    ])
    .unwrap();
    let zero_rep_msg: InterfaceReport =
        build_decode::decode(&std::fs::read(&zero_rep).unwrap()).unwrap();
    assert!(
        zero_rep_msg.checked && zero_rep_msg.passed,
        "zero-port block must emit cleanly: {:?}",
        zero_rep_msg.entries
    );
    run(&[
        s("validate"),
        format!("--candidate={zero_cand}"),
        format!("--report={zero_rep}"),
        format!("--cells={zero_cells}"),
        format!("--circuit={zero_circuit}"),
        format!("--bindings={zero_bindings}"),
        format!("--authored-interface={zero_auth}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={zero_pub}"),
    ])
    .unwrap();
    assert!(Path::new(&zero_pub).exists());
}
