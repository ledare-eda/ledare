// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The inverter's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against inverter.proto's messages, the condition's, the schemas
//! of LogicTransfer, PropagationDelay and EnergyPerCycle and the ports of
//! the block's schematic; and that what its port holds is refused where it
//! would fail: its activity's driver of a gate other than the block, and
//! its transfer curve's source bound to a net.

use std::path::PathBuf;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use spec_format::{
    Diagnostic, File, FileDescriptorSet, MeasurementType, Schema, check, format, read_bench,
    read_spec,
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

/// The ports of the block's schematic circuit, each its name, its
/// direction and its role, by circuit.proto's names.
fn port_kinds() -> Vec<(String, String, String)> {
    let bytes = std::fs::read(runfile("CIRCUIT")).expect("the circuit");
    let package = Package::decode_from_slice(&bytes).expect("a circuit");
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("the top module");
    top.ports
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

/// The ports of the block's schematic circuit.
fn ports() -> Vec<String> {
    port_kinds().into_iter().map(|(name, _, _)| name).collect()
}

/// Every diagnostic of reading and checking `bench` and `spec`, each as
/// `file:line:column: message`.
fn diagnostics(bench: &str, spec: &str) -> Vec<String> {
    let render = |diagnostic: &Diagnostic| {
        let (name, text) = match diagnostic.file {
            File::Bench => ("inverter.bench", bench),
            File::Spec | File::Look => ("inverter.spec", spec),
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
        "blocks.inverter.InverterParameters",
        "blocks.inverter.InverterRequirements",
        "ledare.Condition",
        vec![
            described("energy_per_cycle", "ENERGY_PER_CYCLE"),
            described("logic_transfer", "LOGIC_TRANSFER"),
            described("propagation_delay", "PROPAGATION_DELAY"),
        ],
        &ports(),
    )
    .expect("the block's schema")
    // Its ports' directions and roles, as the runner's schema carries
    // them, which its activity's driver is held to.
    .with_port_kinds(port_kinds());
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/inverter formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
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
fn the_activity_s_driver_chains_copies_of_the_block() {
    // Its gate the block under test, by its word (decisions/specs.md, "A
    // logic block's driver is an element of its fixture, ...").
    let refused = bench_with(
        "\"XDRIVER\": driver(\n            dut(),",
        "\"XDRIVER\": driver(\n            vsource(q(\"0 V\")),",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].ends_with("XDRIVER's gate is dut(...)"),
        "{refused:?}"
    );
}

#[test]
fn the_transfer_curve_sweeps_a_source() {
    assert_eq!(
        bench_with("source = source(\"VIN\"),", "source = source(\"in\"),"),
        [
            "inverter.bench:138:22: in is a net of transfer, where source binds a voltage source of the fixture: of its elements, VDD and VIN are"
        ]
    );
}

#[test]
fn a_wire_pin_must_exist_on_its_element() {
    assert_eq!(
        bench_with(
            "wire(net(\"in\"), [term(\"VIN.p\"), port(\"DUT.a\")]),",
            "wire(net(\"in\"), [term(\"VIN.x\"), port(\"DUT.a\")]),",
        ),
        [
            "inverter.bench:11:9: connection `p` of `VIN` is on no net: connect it with a wire, a label, or a port flag",
            "inverter.bench:20:9: wire for net `in` names `VIN.x`, but `VIN` has no connection `x` (its connections are `p`, `n`)",
        ]
    );
}
