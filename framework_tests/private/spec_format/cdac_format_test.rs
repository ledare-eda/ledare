// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The CDAC's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against cdac.proto's messages, the condition's, its own type's
//! schemas and the ports of the block's schematic; and that what its port
//! holds is refused where it would fail: a bottom plate that the fixture
//! doesn't have, the steps' DNL every one held as one measurement, its
//! label naming no key, and the spread read across each sample's list, not
//! outside one.

use std::path::PathBuf;

use buffa::Message;
use circuit_rust_proto::ledare::{Module, Package};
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

/// The top module of the block's schematic circuit.
fn top() -> Module {
    let bytes = std::fs::read(runfile("CIRCUIT")).expect("the circuit");
    let package = Package::decode_from_slice(&bytes).expect("a circuit");
    package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("the top module")
        .clone()
}

/// The ports of the block's schematic circuit.
fn ports() -> Vec<String> {
    top().ports.iter().map(|port| port.name.clone()).collect()
}

/// The declared port groups of the block's schematic circuit.
fn port_groups() -> Vec<(String, Vec<String>)> {
    circuit::port_groups::groups(&top())
        .into_iter()
        .map(|group| {
            (
                group.name.to_string(),
                group.ports.iter().map(|port| port.name.clone()).collect(),
            )
        })
        .collect()
}

/// The type `name`, of the description that the runfile `variable` names.
fn described(name: &str, variable: &str) -> MeasurementType {
    let description = std::fs::read(runfile(variable)).expect("the description");
    MeasurementType::from_description(name, &description).expect("a description")
}

/// Every diagnostic of reading and checking `bench` and `spec`, each as
/// `file:line:column: message`.
fn diagnostics(bench: &str, spec: &str) -> Vec<String> {
    diagnostics_with_groups(bench, spec, &ports(), port_groups())
}

fn diagnostics_with_groups(
    bench: &str,
    spec: &str,
    dut_ports: &[String],
    groups: Vec<(String, Vec<String>)>,
) -> Vec<String> {
    let render = |diagnostic: &Diagnostic| {
        let (name, text) = match diagnostic.file {
            File::Bench => ("cdac.bench", bench),
            File::Spec | File::Look => ("cdac.spec", spec),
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
        "blocks.cdac.CdacParameters",
        "blocks.cdac.CdacRequirements",
        "ledare.Condition",
        vec![described("capacitor_weights", "CAPACITOR_WEIGHTS")],
        dut_ports,
    )
    .expect("the array's schema")
    .with_port_groups(groups);
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the array's files with `old`'s first occurrence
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/cdac formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
    // Its five bits' bottom plates, LSB first, then the dummy's, which the
    // fixture holds, each by a source of its own.
    assert_eq!(ports(), ["top", "b0", "b1", "b2", "b3", "b4", "bd", "vss"]);
    assert_eq!(
        port_groups(),
        vec![(
            "bottom_plates".to_string(),
            ["b0", "b1", "b2", "b3", "b4", "bd"]
                .map(String::from)
                .to_vec()
        )]
    );
}

#[test]
fn swapped_bottom_plates_and_stale_six_bit_variant_are_refused() {
    let swapped = bench_with(
        "source(\"VB0\"),\n                    source(\"VB1\"),",
        "source(\"VB1\"),\n                    source(\"VB0\"),",
    );
    assert_eq!(swapped.len(), 2, "{swapped:?}");
    assert!(
        swapped[0].contains(
            "plates: port group \"bottom_plates\" member b0 expects a source on DUT.b0 (net b0), but VB1.p is on net b1"
        ),
        "{swapped:?}"
    );
    // A 6-bit DUT checked against the 5-bit fixture fails on both the missing
    // `b5` pin and the `bottom_plates` count mismatch.
    let six_bit_ports: Vec<String> = ["top", "b0", "b1", "b2", "b3", "b4", "b5", "bd", "vss"]
        .map(String::from)
        .to_vec();
    let six_bit_groups = vec![(
        "bottom_plates".to_string(),
        ["b0", "b1", "b2", "b3", "b4", "b5", "bd"]
            .map(String::from)
            .to_vec(),
    )];
    let stale = diagnostics_with_groups(
        &text("BENCH"),
        &text("SPEC"),
        &six_bit_ports,
        six_bit_groups,
    );
    assert!(
        stale.iter().any(|msg| msg.contains(
            "plates: port group \"bottom_plates\" has 7 members (b0, b1, b2, b3, b4, b5 and bd), but 6 sources were given"
        )),
        "{stale:?}"
    );
}

#[test]
fn a_bottom_plate_is_one_of_the_fixtures_sources() {
    let refused = bench_with("source(\"VBD\"),", "source(\"VBX\"),");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("VBX"), "{refused:?}");
}

#[test]
fn every_steps_dnl_is_one_measurement() {
    let refused = spec_with(
        "r().max_systematic,\n                    label = \"dnl\"",
        "r().max_systematic,\n                    label = \"dnl{}\"",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("worst(...)'s expectation is one measurement"),
        "{refused:?}"
    );
}

#[test]
fn the_spread_reads_across_each_samples_list() {
    let refused = spec_with(
        "worst(3 * sigma(weights.dnl[1:]))",
        "3 * sigma(weights.dnl[1:])",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0]
            .contains("weights.dnl is a list of quantities, of which an expression reads one"),
        "{refused:?}"
    );
}
