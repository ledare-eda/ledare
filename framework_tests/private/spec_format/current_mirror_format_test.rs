// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The current mirror's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against current_mirror.proto's messages, the condition's,
//! OperatingPoint's schemas and the ports of the block's schematic; and that
//! what its port holds is refused where it would fail: its spread over a
//! target that is a number stated in 1, as a statistic over a number keeps
//! its unit, its spread over its target unstated, and the input current
//! that the ratio's test sweeps, an axis of the block's own, read where no
//! condition has it, by a test that sweeps none or by the DC state.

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
            File::Bench => ("current_mirror.bench", bench),
            File::Spec | File::Look => ("current_mirror.spec", spec),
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
    let description = std::fs::read(runfile("OPERATING_POINT")).expect("the description");
    let schema = Schema::new(
        descriptors,
        "blocks.current_mirror.CurrentMirrorParameters",
        "blocks.current_mirror.CurrentMirrorRequirements",
        "ledare.Condition",
        vec![
            MeasurementType::from_description("operating_point", &description)
                .expect("a description"),
        ],
        &ports(),
    )
    .expect("the mirror's schema");
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the mirror's files with `old`'s first occurrence in
/// the spec replaced by `new`.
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/current_mirror formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
    assert_eq!(ports(), ["iin", "iout", "vss"]);
}

#[test]
fn the_ratios_target_is_stated_in_a_per_a_for_its_spread() {
    // The ratio parameter, a count of the input's copies, is a number, to
    // which the ratio of currents is held as well as to its statement in
    // A/A, as like units cancel; the spec states it in A/A, the unit that
    // its report records (decisions/specs.md, "A ratio of two quantities of
    // one dimension is stated in that ratio's unit, ..."), and so that the
    // spread over it is an estimate of a number, as a statistic over a
    // quantity is, where over a number it keeps its unit, which to(...)
    // doesn't state.
    let refused = spec_with("target = q(\"1 A/A\") * p().ratio", "target = p().ratio");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains(
            "to(...) of an estimate states the unit of an estimate of a number, which a division by a quantity leaves, and this one is in its unit"
        ),
        "{refused:?}"
    );
}

#[test]
fn the_spread_over_its_target_is_stated_in_1() {
    // A statistic over a quantity, an estimate of a number, whose unit
    // (A/A)/(A/A), of dimension 1, the spec states, as Python's
    // `.stated("1")` does.
    let refused = spec_with(
        "to(3 * sigma(mirrors.currents[\"VOUT\"] / typical) / target, \"1\")",
        "3 * sigma(mirrors.currents[\"VOUT\"] / typical) / target",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains(
            "a statistic divided by a quantity is an estimate of a number, whose unit the spec states: write the value as to(..., \"(A/A)/(A/A)\")"
        ),
        "{refused:?}"
    );
}

#[test]
fn the_input_current_is_read_where_a_test_sweeps_it() {
    // The current's test measures the instance that reads the swept input,
    // and sweeps none.
    // As docs/bench_format.md shows it.
    let refused = spec_with("bench().highest_input", "bench().swept_input");
    assert_eq!(
        refused,
        [
            "current_mirror.spec:45:43: test current measures bench().swept_input, which reads condition()[\"iin\"] at the bench's 40:47, and its conditions don't sweep iin: sweep it in them, as sweep(\"iin\", ...), or measure an instance that reads none"
        ]
    );
    // The DC state reads it, which a check builds at a condition of its own.
    let refused = spec_with(
        "testbench(bench().mirror, input_current = typical)",
        "testbench(bench().mirror, input_current = condition()[\"iin\"])",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("the DC state typical_input reads condition()[\"iin\"]"),
        "{refused:?}"
    );
}
