// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The buffer's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against buffer.proto's messages, the condition's, the schemas of
//! LogicTransfer, PropagationDelay and EnergyPerCycle and the ports and the
//! children of the block's schematic; and that what its port holds is
//! refused where it would fail: its activity's driver of a child that the
//! block doesn't place, and its transfer curve's source bound to a net.

use std::path::PathBuf;

use buffa::Message;
use circuit_rust_proto::ledare::{Package, module};
use spec_format::{
    Diagnostic, File, FileDescriptorSet, MeasurementType, PortKinds, Schema, check, format,
    read_bench, read_spec,
};

fn runfile(variable: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is in the runfiles"))
}

fn text(variable: &str) -> String {
    std::fs::read_to_string(runfile(variable)).expect("the file")
}

/// The block's schematic circuit.
fn circuit() -> Package {
    let bytes = std::fs::read(runfile("CIRCUIT")).expect("the circuit");
    Package::decode_from_slice(&bytes).expect("a circuit")
}

/// The ports of the module `name` of the block's schematic circuit, each
/// its name, its direction and its role, by circuit.proto's names.
fn kinds_of(package: &Package, name: &str) -> Vec<(String, String, String)> {
    let module = package
        .modules
        .iter()
        .find(|module| module.name == name)
        .expect("the module");
    module
        .ports
        .iter()
        .map(|port| {
            (
                port.name.clone(),
                format!("{:?}", port.direction.as_known().expect("a direction")),
                format!("{:?}", port.role.as_known().expect("a role")),
            )
        })
        .collect()
}

/// The ports of the block's schematic circuit's top module.
fn port_kinds() -> Vec<(String, String, String)> {
    let package = circuit();
    kinds_of(&package, &package.top)
}

/// The block's children, each its instance's name and its module's ports.
fn children() -> Vec<(String, PortKinds)> {
    let package = circuit();
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("the top module");
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("a top module of no netlist");
    };
    netlist
        .instances
        .iter()
        .map(|instance| (instance.name.clone(), kinds_of(&package, &instance.module)))
        .collect()
}

/// The ports of the block's schematic circuit.
fn ports() -> Vec<String> {
    port_kinds().into_iter().map(|(name, _, _)| name).collect()
}

/// Every diagnostic of reading and checking `bench` and `spec`, each as
/// `file:line:column: message`.
fn diagnostics(bench: &str, spec: &str) -> Vec<String> {
    let render = |diagnostic: &Diagnostic| {
        let (name, text) = match diagnostic.file {
            File::Bench => ("buffer.bench", bench),
            File::Spec | File::Look => ("buffer.spec", spec),
        };
        diagnostic
            .render(name, text)
            .lines()
            .next()
            .expect("a line")
            .to_string()
    };
    let (bench_model, spec_model) = match (read_bench(bench), read_spec(spec)) {
        (Ok(bench), Ok(spec)) => (bench, spec),
        (bench, spec) => {
            let mut all = Vec::new();
            for errors in [bench.err(), spec.err()].into_iter().flatten() {
                all.extend(errors.iter().map(render));
            }
            return all;
        }
    };
    let descriptors = FileDescriptorSet::decode_from_slice(
        &std::fs::read(runfile("DESCRIPTORS")).expect("the descriptors"),
    )
    .expect("a descriptor set");
    let described = |name: &str, variable: &str| {
        let description = std::fs::read(runfile(variable)).expect("the description");
        MeasurementType::from_description(name, &description).expect("a description")
    };
    let schema = Schema::new(
        descriptors,
        "blocks.buffer.BufferParameters",
        "blocks.buffer.BufferRequirements",
        "ledare.Condition",
        vec![
            described("energy_per_cycle", "ENERGY_PER_CYCLE"),
            described("logic_transfer", "LOGIC_TRANSFER"),
            described("propagation_delay", "PROPAGATION_DELAY"),
        ],
        &ports(),
    )
    .expect("the block's schema")
    // Its ports' directions and roles, and its children with theirs, as
    // the runner's schema carries them, of which its activity's driver's
    // gate is one.
    .with_port_kinds(port_kinds())
    .with_children(children());
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the block's files with `old`'s first occurrence in
/// the bench replaced by `new`.
fn bench_with(old: &str, new: &str) -> Vec<String> {
    let bench = text("BENCH");
    assert!(bench.contains(old), "{old:?} is in the bench");
    diagnostics(&bench.replacen(old, new, 1), &text("SPEC"))
}

#[test]
fn each_file_is_its_canonical_text() {
    // As the format's formatter writes it (docs/bench_format.md,
    // "Formatting"), which `bazel run //:format` runs.
    for (variable, file) in [("BENCH", File::Bench), ("SPEC", File::Spec)] {
        let written = text(variable);
        assert_eq!(
            format(&written, file),
            Ok(written.clone()),
            "{variable}'s file is canonical: bazel run //:format -- blocks/buffer formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
    let names: Vec<String> = children().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["X1", "X2"]);
    assert_eq!(
        port_kinds(),
        [
            ("a", "INPUT", "SIGNAL"),
            ("y", "OUTPUT", "SIGNAL"),
            ("vdd", "INOUT", "SUPPLY"),
            ("vss", "INOUT", "GROUND"),
        ]
        .map(|(name, direction, role)| (
            name.to_string(),
            direction.to_string(),
            role.to_string()
        ))
    );
}

#[test]
fn the_activity_s_driver_chains_copies_of_the_first_stage() {
    // Its gate the block's child X1, the inverter that its input drives,
    // which the block places (decisions/specs.md, "A logic block's driver
    // is an element of its fixture, ...").
    let refused = bench_with("child = part(\"X1\"),", "child = part(\"X9\"),");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].ends_with(
            "XDRIVER's gate is the block under test's child X9, which it doesn't place: its children are X1 and X2"
        ),
        "{refused:?}"
    );
}

#[test]
fn the_transfer_curve_sweeps_a_source() {
    assert_eq!(
        bench_with("source = source(\"VIN\"),", "source = source(\"in\"),"),
        [
            "buffer.bench:140:22: in is a net of transfer, where source binds a voltage source of the fixture: of its elements, VDD and VIN are"
        ]
    );
}
