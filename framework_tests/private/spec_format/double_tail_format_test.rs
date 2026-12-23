// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The double tail's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against double_tail.proto's messages, the condition's, the schemas
//! of the comparators' types, and the ports of the block's schematic; and
//! that what its port holds is refused where it would fail: the latches'
//! nodes, which the cycles save, named outside the block under test, the
//! regeneration's warm-up a voltage rather than a count of steps, a DAC's
//! capacitor of another dimension, and the residuals held to a limit in J.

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
            File::Bench => ("double_tail.bench", bench),
            File::Spec | File::Look => ("double_tail.spec", spec),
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
        "blocks.double_tail.DoubleTailParameters",
        "blocks.double_tail.DoubleTailRequirements",
        "ledare.Condition",
        vec![
            described("comparator_cycles", "COMPARATOR_CYCLES"),
            described("comparator_offset", "COMPARATOR_OFFSET"),
            described("regeneration_offset", "REGENERATION_OFFSET"),
        ],
        &ports(),
    )
    .expect("the comparator's schema");
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the stage's files with `old`'s first occurrence in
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/double_tail formats it"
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
        ports(),
        ["inp", "inn", "clk", "clkb", "outp", "outn", "vdd", "vss"]
    );
}

#[test]
fn the_precharged_nets_are_inside_the_block() {
    let refused = bench_with(
        "precharged = [net(\"DUT/fn\"), net(\"DUT/fp\")],",
        "precharged = [net(\"fn\"), net(\"fp\")],",
    );
    assert_eq!(
        refused,
        [
            "double_tail.bench:203:27: fn isn't inside clocked's block under test, where precharged binds a net, a device's terminal or an instance's port inside the block under test, by its path, as net(\"DUT/tail\"), term(\"DUT/M1.g\") or port(\"DUT/X1.out\"): its block under test is DUT",
            "double_tail.bench:203:38: fp isn't inside clocked's block under test, where precharged binds a net, a device's terminal or an instance's port inside the block under test, by its path, as net(\"DUT/tail\"), term(\"DUT/M1.g\") or port(\"DUT/X1.out\"): its block under test is DUT"
        ]
    );
}

#[test]
fn the_warm_up_is_a_count() {
    // The warm-up cycle's input in the stage's steps above its middle: the
    // double tail's at its middle, where its DAC's top plates start.
    let refused = bench_with("warm_up = 0,", "warm_up = q(\"0 V\"),");
    assert_eq!(
        refused,
        ["double_tail.bench:294:23: warm_up is a number, and this is in V"]
    );
}

#[test]
fn the_dac_is_a_capacitance() {
    let refused = bench_with(
        "\"CDN\": capacitor(r().dac_capacitance, at = (32, 32), turn = 90),",
        "\"CDN\": capacitor(r().load * condition().vdd, at = (32, 32), turn = 90),",
    );
    assert_eq!(
        refused,
        ["double_tail.bench:112:26: CDN's capacitance is of dimension F, and this is in F*V"]
    );
}

#[test]
fn a_residual_is_a_voltage() {
    // Each repeating cycle's residual, by its position, held to the
    // kickback's limit in V, not to the energy's.
    let refused = spec_with(
        "worst(abs(cycles.residuals)),\n                    kickback,",
        "worst(abs(cycles.residuals)),\n                    r().max_energy,",
    );
    assert_eq!(
        refused,
        [
            "double_tail.spec:176:21: residual's value is in V and its limit in J, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
}
