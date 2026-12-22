// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The Miller OTA's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against miller_ota.proto's messages, the condition's, its types'
//! schemas and the ports of the block's schematic; and that what its port
//! holds is refused where it would fail: the inputs' level a fraction of
//! the supply, the slew rate's limit a rate, and the output's ends' figures
//! of one dimension.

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
            File::Bench => ("miller_ota.bench", bench),
            File::Spec | File::Look => ("miller_ota.spec", spec),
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
        "blocks.miller_ota.MillerOtaParameters",
        "blocks.miller_ota.MillerOtaRequirements",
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/miller_ota formats it"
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
fn the_inputs_level_is_a_fraction_of_the_supply() {
    // The requirement is a fraction, of dimension 1, which the bench
    // multiplies by the supply at each condition.
    let refused = bench_with(
        "input_level = r().input_level_per_supply * condition().vdd",
        "input_level = r().input_level_per_supply",
    );
    // Each fixture's inputs' source, and its level shift, the output's
    // level less the inputs'.
    assert_eq!(refused.len(), 6, "{refused:?}");
    let sources = refused.iter().filter(|error| {
        error.contains("VIN's DC value, of a voltage source, is of dimension V, and this is in 1")
    });
    assert_eq!(sources.count(), 3, "{refused:?}");
}

#[test]
fn the_slew_rates_limit_is_a_rate() {
    let refused = spec_with(
        "full_scale / (slewing_fraction * r().max_settling_time), \"V/s\")",
        "full_scale * (slewing_fraction * r().max_settling_time), \"V/s\")",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("can't state V*s (at 15:20) in V/s"),
        "{refused:?}"
    );
}

#[test]
fn the_output_swings_ends_are_figures_of_one_dimension() {
    // Each end's figure is held to one limit, so the dict's figures are of
    // its dimension (decisions/specs.md, "An expectation's value of several
    // figures that the report names apart is `each(...)`, ...").
    let refused = spec_with(
        "each({\"low\": amplitude_db(low.dc_gain), \"high\": amplitude_db(high.dc_gain)})",
        "each({\"low\": amplitude_db(low.dc_gain), \"high\": high.phase_margin})",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("figures are of one dimension"),
        "{refused:?}"
    );
}

#[test]
fn a_fixture_ground_must_be_one_of_its_nets() {
    assert_eq!(
        bench_with("ground = net(\"vss\"),", "ground = net(\"gnd\"),"),
        [
            "miller_ota.bench:15:14: fixture follower has no net gnd: ground is one of its nets, fb, ibias, inn, inp, out, vdd and vss",
        ]
    );
}
