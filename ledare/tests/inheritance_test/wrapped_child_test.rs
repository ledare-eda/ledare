// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Scenario 7: a child's cell placed inside an intermediate cell of the
//! parent's own code (`UNIT/X1`) is NOT a direct placement of the top cell,
//! so `program::measure_with_children` records no `TestedChild` for it and
//! every shortfall inside `UNIT/X1` counts against the parent in both the
//! sign-off judge and the sign-off table.

use std::path::PathBuf;

use answers_reading::inheritance::{ChildBaseline, InheritanceInputs, apply_inheritance};
use answers_reading::{Items, Known, Section, signoff_problems_with_inheritance};
use buffa::Message;
use cell_rust_proto::ledare::{Cell, Geometry, Library, Placement, cell};
use circuit_rust_proto::ledare::{Connection, Instance, Module, Netlist, Package, Port, module};
use exceptions_rust_proto::ledare::EffectiveInputs;
use report_rust_proto::ledare::SignoffReport;
use runfiles::Runfiles;
use signoff_program::{ChildInputs, Files, TestedChildInput, measure_with_children};

fn locate(rf: &Runfiles, env_var: &str) -> PathBuf {
    let rloc = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} is set"));
    rf.rlocation(&rloc)
        .unwrap_or_else(|| panic!("{rloc} not in runfiles"))
}

fn read_bytes(rf: &Runfiles, env_var: &str) -> Vec<u8> {
    let path = locate(rf, env_var);
    std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn child_placed_inside_parent_own_cell_counts_against_parent() {
    let rf = Runfiles::create().expect("runfiles");
    let child_cells_bytes = read_bytes(&rf, "LEAF_CELLS");
    let child_circuit_bytes = read_bytes(&rf, "LEAF_CIRCUIT");
    let child_report_bytes = read_bytes(&rf, "LEAF_REPORT");
    let child_inputs_bytes = read_bytes(&rf, "LEAF_INPUTS");
    let descriptor_bytes = read_bytes(&rf, "GF180_DESCRIPTOR");
    let config_bytes = read_bytes(&rf, "GF180_CONFIG");
    let model_bins_bytes = read_bytes(&rf, "GF180_MODEL_BINS");

    let child_lib = Library::decode_from_slice(&child_cells_bytes).expect("decode child lib");
    let child_pkg = Package::decode_from_slice(&child_circuit_bytes).expect("decode child pkg");
    let child_report =
        SignoffReport::decode_from_slice(&child_report_bytes).expect("decode child report");
    let child_inputs =
        EffectiveInputs::decode_from_slice(&child_inputs_bytes).expect("decode child inputs");

    let child_top = child_lib.top.clone();
    let child_top_cell = child_lib
        .cells
        .iter()
        .find(|c| c.name == child_top)
        .expect("child top cell");
    let child_top_geom = match child_top_cell.body.as_ref() {
        Some(cell::Body::Geometry(g)) => g,
        other => panic!("expected geometry for child top cell, got {other:?}"),
    };
    let child_top_mod = child_pkg
        .modules
        .iter()
        .find(|m| m.name == child_pkg.top)
        .expect("child top module");

    // Build a wrapped parent whose own intermediate cell `wrapped_unit` places
    // `leaf_cut` as `X1` (`UNIT/X1` from `wrapped_top`), with matching circuit
    // hierarchy (`wrapped_top -> UNIT(wrapped_unit) -> X1(leaf_cut)`).
    let unit_name = "wrapped_unit".to_owned();
    let top_name = "wrapped_top".to_owned();

    let mut wrapped_lib = child_lib.clone();
    wrapped_lib.top = top_name.clone();
    wrapped_lib.cells.push(Cell {
        name: unit_name.clone(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            pins: child_top_geom.pins.clone(),
            placements: vec![Placement {
                name: "X1".to_owned(),
                cell: child_top.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    wrapped_lib.cells.push(Cell {
        name: top_name.clone(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            pins: child_top_geom.pins.clone(),
            placements: vec![Placement {
                name: "UNIT".to_owned(),
                cell: unit_name.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });

    let port_conns: Vec<Connection> = child_top_mod
        .ports
        .iter()
        .map(|p| Connection {
            port: p.name.clone(),
            net: p.name.clone(),
            ..Default::default()
        })
        .collect();
    let ports_copy: Vec<Port> = child_top_mod
        .ports
        .iter()
        .map(|p| Port {
            name: p.name.clone(),
            direction: p.direction,
            role: p.role,
            ..Default::default()
        })
        .collect();

    let mut wrapped_pkg = child_pkg.clone();
    wrapped_pkg.top = top_name.clone();
    wrapped_pkg.modules.push(Module {
        name: unit_name.clone(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports_copy.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: "X1".to_owned(),
                module: child_top.clone(),
                connections: port_conns.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    wrapped_pkg.modules.push(Module {
        name: top_name.clone(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports_copy,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: "UNIT".to_owned(),
                module: unit_name,
                connections: port_conns,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });

    let wrapped_lib_bytes = wrapped_lib.encode_to_vec();
    let wrapped_pkg_bytes = wrapped_pkg.encode_to_vec();

    // Measure `wrapped_top` while passing `leaf_cut` as a `--tested` child.
    let child_target = "//ledare/tests/inheritance_test:leaf_cut";
    let wrapped_report = measure_with_children(
        &Files {
            cells: &|| Ok(wrapped_lib_bytes.clone()),
            circuit: &|| Ok(wrapped_pkg_bytes.clone()),
            descriptor: &|| Ok(descriptor_bytes.clone()),
            config: &|| Ok(config_bytes.clone()),
            bins: &|_| Ok(model_bins_bytes.clone()),
        },
        &ChildInputs {
            declarations: None,
            tested: vec![TestedChildInput {
                field: "leaf".to_owned(),
                target: child_target.to_owned(),
                cells: child_cells_bytes,
            }],
        },
    )
    .expect("wrapped parent sign-off report measures cleanly");

    // No direct placement of `leaf_cut` exists in `wrapped_top`, so
    // `tested_children` must be empty.
    assert!(
        wrapped_report.tested_children.is_empty(),
        "wrapped child UNIT/X1 must not appear in tested_children: {:?}",
        wrapped_report.tested_children
    );

    // Run the shared inheritance engine with `leaf_cut`'s baseline: ZERO
    // findings may be inherited.
    let self_inputs = EffectiveInputs::default();
    let inh = InheritanceInputs {
        self_inputs: Some(&self_inputs),
        children: vec![ChildBaseline {
            field: "leaf",
            target: child_target,
            inputs: &child_inputs,
            report: &child_report,
        }],
    };
    let outcome = apply_inheritance(&wrapped_report, &inh);
    assert!(
        outcome.inherited_children.is_empty(),
        "wrapped child findings must not be inherited: {:?}",
        outcome.inherited_children
    );
    assert!(
        outcome.inherited_entries.is_empty(),
        "wrapped child entries must not be inherited: {:?}",
        outcome.inherited_entries
    );
    assert_eq!(
        outcome.residual.stated.len(),
        6,
        "all 6 single-cut items from UNIT/X1 must stay parent-owned: {:?}",
        outcome.residual.stated
    );

    // Unlisted parent FAILS on all 6 cuts.
    let empty = Known::new();
    let unlisted_problems = signoff_problems_with_inheritance(
        &outcome.residual,
        &empty,
        &|_, _| Section::GuidelineDeclines,
        &outcome,
    )
    .expect("judge runs");
    assert_eq!(
        unlisted_problems.len(),
        6,
        "all 6 cuts of UNIT/X1 must fail unlisted: {unlisted_problems:?}"
    );

    // Parent listing all 6 cuts PASSES cleanly (none flagged stale!).
    let mut listed = Known::new();
    let mut items = Items::new();
    for s in &outcome.residual.stated {
        items.set(
            &s.item,
            ("wrapped child cut".to_owned(), Some(f64::from(s.cuts))),
        );
    }
    listed.set("redundant_cuts", items);
    let listed_problems = signoff_problems_with_inheritance(
        &outcome.residual,
        &listed,
        &|_, _| Section::GuidelineDeclines,
        &outcome,
    )
    .expect("judge runs");
    assert!(
        listed_problems.is_empty(),
        "parent listing wrapped child's cuts must pass: {listed_problems:?}"
    );
}
