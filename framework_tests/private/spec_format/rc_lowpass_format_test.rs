// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The RC low-pass's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against rc_lowpass.proto's messages, the condition's, the PDK's
//! descriptor's, LowPassResponse's and InputCapacitance's schemas and the
//! ports of the block's schematic; and that what its port holds is refused where it would
//! fail: the passband's gain, which LowPassResponse gives in V/V and the
//! spec converts to dB, held to a level of another dimension or converted
//! twice, the plates' floor stated in F from other than
//! an area, and InputCapacitance's source bound to a net.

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
            File::Bench => ("rc_lowpass.bench", bench),
            File::Spec | File::Look => ("rc_lowpass.spec", spec),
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
        "blocks.rc_lowpass.RcLowpassParameters",
        "blocks.rc_lowpass.RcLowpassRequirements",
        "ledare.Condition",
        vec![
            described("low_pass_response", "LOW_PASS_RESPONSE"),
            described("input_capacitance", "INPUT_CAPACITANCE"),
        ],
        &ports(),
    )
    .expect("the filter's schema");
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the filter's files with `old`'s first occurrence in
/// the spec replaced by `new`.
fn spec_with(old: &str, new: &str) -> Vec<String> {
    let spec = text("SPEC");
    assert!(spec.contains(old), "{old:?} is in the spec");
    diagnostics(&text("BENCH"), &spec.replacen(old, new, 1))
}

/// The diagnostics of the filter's files with `old`'s first occurrence in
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/rc_lowpass formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
    assert_eq!(ports(), ["in", "out", "vss"]);
}

#[test]
fn the_gain_in_v_per_v_is_held_in_db() {
    // LowPassResponse gives the gain in V/V, and the spec holds it in dB,
    // converted as a ratio of amplitudes, amplitude_db(...) (decisions/specs.md,
    // "A library type gives a figure in one unit, ..."); a level of a power
    // is no ratio's.
    assert_eq!(
        spec_with("q(\"0 dB\")", "q(\"0 dBm\")"),
        [
            "rc_lowpass.spec:28:21: passband_gain's value is in dB and its target in dBm, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    // A value in dB is converted no more.
    assert_eq!(
        spec_with("amplitude_db(response.gain)", "amplitude_db(q(\"0 dB\"))"),
        [
            "rc_lowpass.spec:27:21: can't take amplitude_db of dB (at 27:34): it is in dB already, which amplitude_db would state it in"
        ]
    );
    // Its band is a factor in dB, which a target in dB or a level takes, as
    // the run holds it; a target in V/V, as one that is a number, of one
    // dimension as like units cancel, a value in dB isn't compared with, and
    // the refusal names the conversions.
    for target in ["q(\"1 V/V\")", "1"] {
        assert_eq!(
            spec_with("q(\"0 dB\")", target),
            [format!(
                "rc_lowpass.spec:28:21: passband_gain's value is in dB and its target in {}, two dimensions: a number, or any value of no dimension, is linear, which a value in dB isn't compared with: state the limit in dB, as q(\"60 dB\"), or convert a ratio, as amplitude_db(x) or power_db(x) states one in dB, of amplitudes or of powers",
                if target == "1" { "1" } else { "V/V" }
            )],
            "{target}"
        );
    }
    assert_eq!(
        spec_with("q(\"0.05 dB\")", "q(\"0.05 Hz\")"),
        [
            "rc_lowpass.spec:29:30: passband_gain: a factor about a target in dB is in dB, factor = q(\"0.05 dB\"), not in Hz"
        ]
    );
}

#[test]
fn the_plates_floor_is_a_capacitance() {
    // The PDK's density times the plates' area, stated in F as the Python
    // spec stated it.
    assert_eq!(
        spec_with("p().c_length, \"F\")", "p().c_length / p().c_width, \"F\")"),
        [
            "rc_lowpass.spec:5:10: can't state (F/m^2)*m*m/m (at 5:13) in F: \"(F/m^2)*m*m/m\" doesn't convert to \"F\": they are of different dimensions; to(...) states a value in a unit of its own dimension"
        ]
    );
}

#[test]
fn the_input_capacitance_reads_a_voltage_source() {
    // InputCapacitance reads the current of the source that drives the
    // input, which the simulator saves of voltage sources alone.
    assert_eq!(
        bench_with(
            "source = \"VIN\",\n            frequency",
            "source = \"in\",\n            frequency"
        ),
        [
            "rc_lowpass.bench:42:22: in is a net of unloaded, where source binds a voltage source of the fixture, by its element's name: of its elements, VIN is one"
        ]
    );
}
