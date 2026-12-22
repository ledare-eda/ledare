// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The preamplifier's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against preamp.proto's messages, the condition's, the schemas of
//! DifferentialLowPassResponse, InputRecovery, OperatingPoint and
//! SweptOffset and the ports of the block's schematic; and that what its
//! port holds is refused where it would fail: its differential response's
//! roles bound to what isn't of their kind, and its negative input's AC
//! phase of no angle.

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

/// Every diagnostic of reading and checking `bench` and `spec`, each as
/// `file:line:column: message`.
fn diagnostics(bench: &str, spec: &str) -> Vec<String> {
    let render = |diagnostic: &Diagnostic| {
        let (name, text) = match diagnostic.file {
            File::Bench => ("preamp.bench", bench),
            File::Spec | File::Look => ("preamp.spec", spec),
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
        "blocks.preamp.PreampParameters",
        "blocks.preamp.PreampRequirements",
        "ledare.Condition",
        vec![
            described(
                "differential_low_pass_response",
                "DIFFERENTIAL_LOW_PASS_RESPONSE",
            ),
            described("input_recovery", "INPUT_RECOVERY"),
            described("operating_point", "OPERATING_POINT"),
            described("swept_offset", "SWEPT_OFFSET"),
        ],
        &ports(),
    )
    .expect("the block's schema");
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/preamp formats it"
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
        ["inp", "inn", "outp", "outn", "ibias", "vdd", "vss"]
    );
}

#[test]
fn the_differential_response_reads_a_pair_of_outputs_and_of_sources() {
    assert_eq!(
        bench_with(
            "positive_output = net(\"outp\"),",
            "positive_output = net(\"VINP\"),"
        ),
        [
            "preamp.bench:68:31: VINP is a voltage source of inputs, where positive_output binds a net of the fixture: its nets are ibias, inn, inp, outn, outp, vdd and vss"
        ]
    );
    assert_eq!(
        bench_with(
            "negative_source = source(\"VINN\"),",
            "negative_source = source(\"outn\"),"
        ),
        [
            "preamp.bench:71:31: outn is a net of inputs, where negative_source binds a voltage source of the fixture: of its elements, VDD, VINN and VINP are"
        ]
    );
}

#[test]
fn the_negative_input_is_driven_180_degrees_apart() {
    // Its AC phase an angle (decisions/specs.md, "A source states its AC
    // drive's phase as `ac_phase`, ...").
    let refused = bench_with("ac_phase = q(\"180 deg\")", "ac_phase = q(\"180 V\")");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("VINN's AC phase is of dimension rad, and this is in V"),
        "{refused:?}"
    );
}
