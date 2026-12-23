// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The StrongARM's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against strongarm.proto's messages, the condition's, the schemas
//! of the comparators' types and of its own DecisionThreshold, and the
//! ports of the block's schematic; and that what its port holds is refused
//! where it would fail: a decision checked by its sign rather than by
//! whether it decided, clkb's source bound to a capacitor, and a steered
//! input that is no port.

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
            File::Bench => ("strongarm.bench", bench),
            File::Spec | File::Look => ("strongarm.spec", spec),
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
        "blocks.strongarm.StrongArmParameters",
        "blocks.strongarm.StrongArmRequirements",
        "ledare.Condition",
        vec![
            described("comparator_cycles", "COMPARATOR_CYCLES"),
            described("comparator_offset", "COMPARATOR_OFFSET"),
            described("decision_threshold", "DECISION_THRESHOLD"),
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/strongarm formats it"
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
fn a_decision_is_checked_by_its_bool() {
    // ComparatorCycles' `decided`, the Python's `_decided`; its decision,
    // -1, 0 or 1, is no condition.
    let refused = spec_with(
        "is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")",
        "is_true(worst(cycles.cycles.decision), label = \"correct_decisions\")",
    );
    assert_eq!(
        refused,
        [
            "strongarm.spec:120:31: correct_decisions: cycles.cycles.decision is a figure in 1, not a bool, a condition, which is_true holds true"
        ]
    );
}

#[test]
fn clkb_is_a_source_of_the_fixture() {
    // Whose charge each cycle's energy counts, as the supply's.
    let refused = bench_with(
        "other_clocks = [source(\"VCLKB\")],",
        "other_clocks = [source(\"CLP\")],",
    );
    assert_eq!(
        refused,
        [
            "strongarm.bench:133:29: CLP is a capacitor of clocked, where other_clocks binds a voltage source of the fixture: of its elements, VCLK, VCLKB, VDD, VINN and VINP are"
        ]
    );
}

#[test]
fn a_steered_input_is_a_port() {
    let refused = spec_with("steered = port(\"inp\"),", "steered = port(\"in\"),");
    assert_eq!(
        refused,
        [
            "strongarm.spec:91:23: the block under test has no port in: steered names one of its inputs, of inp, inn, clk, clkb, outp, outn, vdd and vss"
        ]
    );
}

#[test]
fn a_wire_pin_must_exist_on_its_element() {
    assert_eq!(
        bench_with(
            "wire(net(\"clk\"), [term(\"VCLK.p\"), port(\"DUT.clk\")]),",
            "wire(net(\"clk\"), [term(\"VCLK.x\"), port(\"DUT.clk\")]),",
        ),
        [
            "strongarm.bench:21:9: connection `p` of `VCLK` is on no net: connect it with a wire, a label, or a port flag",
            "strongarm.bench:86:9: wire for net `clk` names `VCLK.x`, but `VCLK` has no connection `x` (its connections are `p`, `n`)",
        ]
    );
}
