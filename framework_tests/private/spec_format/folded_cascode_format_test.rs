// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The folded cascode's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against folded_cascode.proto's messages, the condition's, its
//! types' schemas and the ports of the block's schematic; and that what its
//! port holds is refused where it would fail: the feedback factor, a ratio
//! of capacitances, made a number before a frequency is computed of it, the plate
//! that the settling's type steps a voltage source of its fixture, and the
//! slewing activity's most step a time.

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
            File::Bench => ("folded_cascode.bench", bench),
            File::Spec | File::Look => ("folded_cascode.spec", spec),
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
        "blocks.folded_cascode.FoldedCascodeParameters",
        "blocks.folded_cascode.FoldedCascodeRequirements",
        "ledare.Condition",
        vec![
            described("amplifier_offset", "AMPLIFIER_OFFSET"),
            described("open_loop_response", "OPEN_LOOP_RESPONSE"),
            described("operating_point", "OPERATING_POINT"),
            described("switched_capacitor_step", "SWITCHED_CAPACITOR_STEP"),
        ],
        &ports(),
    )
    .expect("the amplifier's schema");
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the amplifier's files with `old`'s first occurrence
/// in the bench replaced by `new`.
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/folded_cascode formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
    assert_eq!(ports(), ["inp", "inn", "out", "ibias", "vdd", "vss"]);
}

#[test]
fn the_feedback_factor_is_a_number() {
    // A ratio of capacitances is a number, as like units cancel
    // (decisions/specs.md, "Two units are of one dimension where a value
    // converts from one to the other; ..."): the least unity-gain frequency
    // over it is in Hz and amplitude_db takes it, as the spec writes it, and
    // a quotient by 1 F/F, which the spec once needed, divides it by 1.
    let beta =
        "beta = r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance)\n";
    for written in [
        "beta = r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance) / q(\"1 F/F\")\n",
        "beta = to(r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance), \"1\")\n",
    ] {
        assert_eq!(spec_with(beta, written), Vec::<String>::new(), "{written}");
    }
}

#[test]
fn the_settlings_plate_is_a_voltage_source_of_its_fixture() {
    let refused = bench_with("source = source(\"VSTEP\"),", "source = source(\"CS\"),");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("CS is a capacitor of step"),
        "{refused:?}"
    );
}

#[test]
fn the_slewings_most_step_is_a_time() {
    let refused = spec_with("max_step = phase * (1 / 200),", "max_step = 1 / 200,");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("an activity's most step is of dimension s"),
        "{refused:?}"
    );
}
