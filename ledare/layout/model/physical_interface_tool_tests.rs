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

use super::*;
use buffa::Message;
use cell_rust_proto::ledare::{
    Cell, ExternalGds, Geometry, Library, Pin, Rect as ProtoRect, Shape, cell,
};
use circuit_rust_proto::ledare::{
    Instance, Module, Netlist, Package, Port as CircuitPort, module, port,
};
use declarations_rust_proto::ledare::procedural::{InstanceBinding, PortBinding};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, Axis, CanonicalRegion, ConnectForm, ConnectRequirement, DesignatedConductor,
    Guarantee, Landmark, MatingEnd, MatingOfferGuarantee, PublishedPositionGuarantee, RegionSlab,
    Requirement, RequirementOrigin, YInterval as ProtoYInterval, guarantee, requirement,
    requirement_origin,
};
use std::sync::atomic::{AtomicU64, Ordering};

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
    let mut shapes = vec![Shape {
        layer: "m1".to_string(),
        rect: MessageField::some(rect_msg(0, 0, 1000, 500)),
        net: "a".to_string(),
        ..Default::default()
    }];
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
                single_unnamed_site: true,
                sites: vec![Site {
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
                single_unnamed_site: true,
                sites: vec![Site {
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
                site_keys: vec![String::new()],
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

fn s(val: impl Into<String>) -> String {
    val.into()
}

#[test]
fn policy_only_change_on_identical_cells_invalidates_child_and_parent_digests() {
    let dir = TempDir::new("policy_change");
    let child_cells = dir.write(
        "child_cells.binpb",
        &simple_library("child_cell", "sky130A", false, vec![port::Edge::LEFT]),
    );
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
    let pdk_desc = dir.write("pdk.binpb", b"sky130A_rules_v1");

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
        &simple_library("parent_cell", "sky130A", false, vec![]),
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
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub_a}|{child_id_a}"),
        format!("--candidate={parent_cand_a}"),
        format!("--report={parent_rep_a}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={parent_cand_a}"),
        format!("--report={parent_rep_a}"),
        format!("--cells={parent_cells}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub_a}|{child_id_a}"),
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
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub_b}|{child_id_b}"),
        format!("--candidate={parent_cand_b}"),
        format!("--report={parent_rep_b}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={parent_cand_b}"),
        format!("--report={parent_rep_b}"),
        format!("--cells={parent_cells}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub_b}|{child_id_b}"),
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
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub_b}|{child_id_a}"),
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
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            format!(
                "--child=stage|@@//blocks/child:child|{child_cells}|{child_pub_b}|{child_id_a}"
            ),
            format!("--output={swap_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&swap_pub).exists());

    // Parent-only wire edit reuses child's cells and published interface unchanged.
    let parent_cells_wired = dir.write(
        "parent_cells_wired.binpb",
        &simple_library("parent_cell", "sky130A", true, vec![]),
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
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub_a}|{child_id_a}"),
        format!("--candidate={wired_cand}"),
        format!("--report={wired_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={wired_cand}"),
        format!("--report={wired_rep}"),
        format!("--cells={parent_cells_wired}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub_a}|{child_id_a}"),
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
    let child_cells = dir.write(
        "child_cells.binpb",
        &simple_library("child_cell", "sky130A", false, vec![port::Edge::LEFT]),
    );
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
    let pdk_v1 = dir.write("pdk_v1.binpb", b"sky130A_rules_v1");
    let pdk_v2 = dir.write("pdk_v2.binpb", b"sky130A_rules_v2");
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
        format!("--pdk-descriptor={pdk_v1}"),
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
        format!("--pdk-descriptor={pdk_v1}"),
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
        format!("--pdk-descriptor={pdk_v2}"),
        format!("--output={wrong_pdk_pub}"),
    ])
    .unwrap_err();
    assert!(err.contains("pdk_rules_digest"), "unexpected error: {err}");

    // (b) A parent built against pdk_v2 consuming a child built against pdk_v1 (same PDK name!)
    // fails checked parent emission (`passed = false`) and validation!
    let parent_cells = dir.write(
        "parent_cells.binpb",
        &simple_library("parent_cell", "sky130A", false, vec![]),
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
    let parent_cand = dir.path_of("parent_cand.binpb");
    let parent_rep = dir.path_of("parent_rep.binpb");
    let parent_pub = dir.path_of("parent_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_v2}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub}|{child_id}"),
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
            format!("--pdk-descriptor={pdk_v2}"),
            format!("--bindings={parent_bindings}"),
            format!("--child=stage|@@//blocks/child:child|{child_cells}|{child_pub}|{child_id}"),
            format!("--output={parent_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&parent_pub).exists());
}

#[test]
fn checked_emit_and_validate_fail_when_placed_child_is_omitted_or_wrong_field() {
    let dir = TempDir::new("missing_child");
    let child_cells = dir.write(
        "child_cells.binpb",
        &simple_library("child_cell", "sky130A", false, vec![]),
    );
    let child_circuit = dir.write(
        "child_circuit.binpb",
        &simple_package("child_cell", &[("a", ""), ("y", "")]),
    );
    let pdk_desc = dir.write("pdk.binpb", b"sky130A_rules_v1");

    let c_cand = dir.path_of("c_cand.binpb");
    let c_rep = dir.path_of("c_rep.binpb");
    let c_pub = dir.path_of("c_pub.binpb");
    let c_id = dir.path_of("c_id.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={child_cells}"),
        format!("--circuit={child_circuit}"),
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
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={c_pub}"),
        format!("--output-identity={c_id}"),
    ])
    .unwrap();

    let parent_cells = dir.write(
        "parent_cells.binpb",
        &simple_library("parent_cell", "sky130A", false, vec![]),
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
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=wrong_field|@@//blocks/child:child|{child_cells}|{c_pub}|{c_id}"),
        format!("--candidate={wrong_cand}"),
        format!("--report={wrong_rep}"),
    ])
    .unwrap();
    let rep: InterfaceReport = build_decode::decode(&std::fs::read(&wrong_rep).unwrap()).unwrap();
    assert!(rep.checked);
    assert!(!rep.passed);
    assert!(rep.entries.iter().any(|e| e.key == "child:missing:stage"));
    assert!(
        rep.entries
            .iter()
            .any(|e| e.key == "child:unexpected:wrong_field")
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
    let pdk_desc = dir.write("pdk.binpb", b"sky130A_rules_v1");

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
                format!("--pdk-descriptor={pdk_desc}"),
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
    let pdk_desc = dir.write("pdk.binpb", b"sky130A_rules_v1");

    // Author a zero-width slab (x0 == x1 == 100) on port `a`.
    let mut invalid = authored_policy_msg(false, true, Some(500));
    invalid.ports[0].sites[0].region = MessageField::some(CanonicalRegion {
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
    let pdk_desc = dir.write("pdk.binpb", b"sky130A_rules_v1");

    let mut bad_iface = authored_policy_msg(false, true, Some(500));
    bad_iface.guarantees.push(Guarantee {
        kind: Some(guarantee::Kind::MatingOffer(Box::new(
            MatingOfferGuarantee {
                port: "y".to_string(),
                site_key: String::new(),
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
    let shared_cells = dir.write(
        "shared_cells.binpb",
        &simple_library("stage", "sky130A", false, vec![port::Edge::LEFT]),
    );
    let circuit = dir.write(
        "stage_circuit.binpb",
        &simple_package("stage", &[("a", "sig"), ("y", "sig")]),
    );
    let pdk_desc = dir.write("pdk.binpb", b"sky130A_rules_v1");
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
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--output={c2_pub}"),
        format!("--output-identity={c2_id}"),
    ])
    .unwrap();

    let parent_cells = dir.write(
        "parent_cells.binpb",
        &simple_library("parent", "sky130A", false, vec![]),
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
    let p_cand = dir.path_of("p_cand.binpb");
    let p_rep = dir.path_of("p_rep.binpb");
    let p_pub = dir.path_of("p_pub.binpb");

    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=second|@@ext_repo+//blocks/stage:stage_a|{shared_cells}|{c2_pub}|{c2_id}"),
        format!("--child=first|@@//blocks/stage:stage_a|{shared_cells}|{c1_pub}|{c1_id}"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
    ])
    .unwrap();
    run(&[
        s("validate"),
        format!("--candidate={p_cand}"),
        format!("--report={p_rep}"),
        format!("--cells={parent_cells}"),
        format!("--pdk-descriptor={pdk_desc}"),
        format!("--bindings={parent_bindings}"),
        format!("--child=first|@@//blocks/stage:stage_a|{shared_cells}|{c1_pub}|{c1_id}"),
        format!("--child=second|@@ext_repo+//blocks/stage:stage_a|{shared_cells}|{c2_pub}|{c2_id}"),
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
    let pdk_v1 = dir.write("pdk_v1.binpb", b"rules_v1");
    let pdk_v2 = dir.write("pdk_v2.binpb", b"rules_v2");

    let cand1 = dir.path_of("cand1.binpb");
    let rep1 = dir.path_of("rep1.binpb");
    let pub1 = dir.path_of("pub1.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={cells_v1}"),
        format!("--circuit={circuit_g1}"),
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
    let ext_cells = dir.write("ext_cells.binpb", &ext_lib.encode_to_vec());
    let ext_circuit = dir.write(
        "ext_circuit.binpb",
        &simple_package("ext_macro", &[("a", "")]),
    );
    let pdk_desc = dir.write("pdk.binpb", b"sky130A_rules_v1");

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
    let p_cand = dir.path_of("p_cand.binpb");
    let p_rep = dir.path_of("p_rep.binpb");
    let p_pub = dir.path_of("p_pub.binpb");
    run(&[
        s("emit"),
        s("--checked"),
        format!("--cells={parent_cells}"),
        format!("--circuit={parent_circuit}"),
        format!("--bindings={parent_bindings}"),
        format!("--pdk-descriptor={pdk_desc}"),
        s("--target-label=@@//blocks/parent:parent"),
        s("--pdk=sky130A"),
        format!("--child=ext|@@//ext:macro|{ext_cells}|{ext_cand}|{ext_exp}"),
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
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--bindings={parent_bindings}"),
            format!("--child=ext|@@//ext:macro|{ext_cells}|{ext_cand}|{ext_exp}"),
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
        format!("--cells={parent_cells}"),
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
            format!("--cells={parent_cells}"),
            format!("--pdk-descriptor={pdk_desc}"),
            format!("--output={leg_pub}"),
        ])
        .is_err()
    );
    assert!(!Path::new(&leg_pub).exists());
}
