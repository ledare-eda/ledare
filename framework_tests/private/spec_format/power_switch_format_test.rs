// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The power switch's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against power_switch.proto's messages, the condition's,
//! OperatingPoint's and EnergyPerCycle's schemas and the ports of the
//! block's schematic; and that what its port holds is refused where it
//! would fail: the gate's pulse's times in s, the energy of a source that is
//! a voltage source of its fixture, and a supply's wiring held by a drop in
//! V alone.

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

/// The ports of the block's schematic circuit.
fn ports() -> Vec<String> {
    let bytes = std::fs::read(runfile("CIRCUIT")).expect("the circuit");
    let package = Package::decode_from_slice(&bytes).expect("a circuit");
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("the top module");
    top.ports.iter().map(|port| port.name.clone()).collect()
}

/// The type `name`, of the description that the runfile `variable` names.
fn described(name: &str, variable: &str) -> MeasurementType {
    let description = std::fs::read(runfile(variable)).expect("the description");
    MeasurementType::from_description(name, &description).expect("a description")
}

/// Every diagnostic of reading and checking `bench` and `spec`, each as
/// `file:line:column: message`.
fn diagnostics(bench: &str, spec: &str) -> Vec<String> {
    let render = |diagnostic: &Diagnostic| {
        let (name, text) = match diagnostic.file {
            File::Bench => ("power_switch.bench", bench),
            File::Spec | File::Look => ("power_switch.spec", spec),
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
    let schema = Schema::new(
        descriptors,
        "blocks.power_switch.PowerSwitchParameters",
        "blocks.power_switch.PowerSwitchRequirements",
        "ledare.Condition",
        vec![
            described("energy_per_cycle", "ENERGY_PER_CYCLE"),
            described("operating_point", "OPERATING_POINT"),
        ],
        &ports(),
    )
    .expect("the switch's schema");
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the switch's files with `old`'s first occurrence in
/// the bench replaced by `new`.
fn bench_with(old: &str, new: &str) -> Vec<String> {
    let bench = text("BENCH");
    assert!(bench.contains(old), "{old:?} is in the bench");
    diagnostics(&bench.replacen(old, new, 1), &text("SPEC"))
}

/// As `bench_with`, of the spec.
fn spec_with(old: &str, new: &str) -> Vec<String> {
    let spec = text("SPEC");
    assert!(spec.contains(old), "{old:?} is in the spec");
    diagnostics(&text("BENCH"), &spec.replacen(old, new, 1))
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/power_switch formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
    assert_eq!(ports(), ["sleep", "vdd", "vvdd", "vss"]);
}

#[test]
fn the_gates_pulse_is_of_times_in_s() {
    let refused = bench_with("rise = edge,", "rise = condition().vdd,");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("VSLEEP's pulse's rise, a time, is of dimension s, and this is in V"),
        "{refused:?}"
    );
}

#[test]
fn the_energy_is_of_a_voltage_source_of_its_fixture() {
    let refused = bench_with("source = source(\"VSLEEP\"),", "source = source(\"LOAD\"),");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("LOAD is a resistor of gate_cycle"),
        "{refused:?}"
    );
}

#[test]
fn a_supplys_wiring_is_held_by_a_drop() {
    // The guideline that the drop's budget holds, which only a figure in V
    // holds, a drop; the off current's budget holds none.
    let refused = spec_with(
        "label = \"supply_current_budget\",",
        "label = \"supply_current_budget\",\n                    holds = \"SUPPLY_WIRING\",",
    );
    assert_eq!(
        refused,
        [
            "power_switch.spec:61:29: supply_current_budget holds a supply's wiring, which only a drop of a supply or ground holds, in V, and this is in A"
        ]
    );
}

#[test]
fn a_wire_pin_must_exist_on_its_element() {
    assert_eq!(
        bench_with(
            "wire(net(\"sleep\"), [term(\"VSLEEP.p\"), port(\"DUT.sleep\")]),",
            "wire(net(\"sleep\"), [term(\"VSLEEP.x\"), port(\"DUT.sleep\")]),",
        ),
        [
            "power_switch.bench:15:9: connection `p` of `VSLEEP` is on no net: connect it with a wire, a label, or a port flag",
            "power_switch.bench:23:9: wire for net `sleep` names `VSLEEP.x`, but `VSLEEP` has no connection `x` (its connections are `p`, `n`)",
        ]
    );
}
