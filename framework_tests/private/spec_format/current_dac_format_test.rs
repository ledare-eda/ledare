// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The current DAC's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against current_dac.proto's messages, the condition's, its own
//! types' schemas and the ports of the block's schematic; and that what its
//! port holds is refused where it would fail: a table of output cases
//! without a case of a value that its test sweeps, the codes' currents
//! every one held as one measurement, its label naming no key, the
//! linearity's spread read across each sample's map, not outside one,
//! the transition's `points(...)` rows matching their columns and integer
//! dimensions, and the transition's sample times of another dimension.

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
    let render = |diagnostic: &Diagnostic| {
        let (name, text) = match diagnostic.file {
            File::Bench => ("current_dac.bench", bench),
            File::Spec | File::Look => ("current_dac.spec", spec),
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
        "blocks.current_dac.CurrentDacParameters",
        "blocks.current_dac.CurrentDacRequirements",
        "ledare.Condition",
        vec![
            described("code_transfer", "CODE_TRANSFER"),
            described("code_transition", "CODE_TRANSITION"),
        ],
        &ports(),
    )
    .expect("the amplifier's schema")
    .with_port_groups(port_groups());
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/current_dac formats it"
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
        [
            "ibias", "vdd", "vss", "outp", "outn", "a", "an", "b", "bn", "c", "cn"
        ]
    );
    assert_eq!(
        port_groups(),
        vec![(
            "controls".to_string(),
            ["a", "an", "b", "bn", "c", "cn"].map(String::from).to_vec()
        )]
    );
}

#[test]
fn sources_for_refuses_resistor_buffered_controls() {
    let refused = bench_with(
        "controls = [\n                source(\"VA\"),\n                source(\"VAN\"),\n                source(\"VB\"),\n                source(\"VBN\"),\n                source(\"VC\"),\n                source(\"VCN\"),\n            ],",
        "controls = sources_for(dut_port_group(\"controls\"), [source(\"VA\"), source(\"VAN\"), source(\"VB\"), source(\"VBN\"), source(\"VC\"), source(\"VCN\")], terminal = \"p\"),",
    );
    assert_eq!(refused.len(), 6, "{refused:?}");
    assert!(
        refused[0].contains(
            "controls: port group \"controls\" member a expects a source on DUT.a (net a), but VA.p is on net drivea"
        ),
        "{refused:?}"
    );
}

#[test]
fn a_table_of_output_cases_has_a_case_of_each_swept_value() {
    // The transfer's tables of the outputs' levels have a case of each
    // value that its test sweeps the output case to, and no default.
    let refused = spec_with(
        "sweep(\"output_case\", q(\"0 1\"), q(\"1 1\"), q(\"2 1\"), q(\"3 1\"), q(\"4 1\"))",
        "sweep(\"output_case\", q(\"0 1\"), q(\"1 1\"), q(\"2 1\"), q(\"3 1\"), q(\"4 1\"), q(\"6 1\"))",
    );
    assert_eq!(
        refused,
        [
            "current_dac.spec:64:42: outp_case, a table of output_case, has no case of 6, to which test transfer's conditions sweep it: a table has a case of each value of its axis, and no default",
            "current_dac.spec:64:42: outn_case, a table of output_case, has no case of 6, to which test transfer's conditions sweep it: a table has a case of each value of its axis, and no default",
        ]
    );
}

#[test]
fn every_codes_current_is_one_measurement() {
    let refused = spec_with(
        "worst(curve.current_budget), r().max_current, label = \"current_budget\"",
        "worst(curve.current_budget), r().max_current, label = \"current_budget{}\"",
    );
    assert_eq!(
        refused,
        [
            "current_dac.spec:79:79: current_budget{}: worst(...)'s expectation is one measurement, which records the key of the figure nearest failing beside its label: a label without {}, as \"current_budget\""
        ]
    );
}

#[test]
fn the_spread_reads_across_each_samples_map() {
    let refused = spec_with(
        "each(3 * sigma(curves.linearity)),\n                    r().max_matching_3sigma,\n                    label = \"{}_3sigma\",",
        "3 * sigma(curves.linearity),\n                    r().max_matching_3sigma,\n                    label = \"linearity_3sigma\",",
    );
    assert_eq!(
        refused,
        [
            "current_dac.spec:142:31: curves.linearity is a map of quantities, of which an expression reads one, as curves.linearity[\"VDD\"], or, as an expectation's value, every one, each(curves.linearity) or worst(curves.linearity)"
        ]
    );
}

#[test]
fn the_transitions_samples_are_times() {
    let refused = bench_with(
        "samples = [r().max_settling_time]",
        "samples = [r().max_sampled_error]",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("samples is of dimension s, and this is in LSB"),
        "{refused:?}"
    );
}

#[test]
fn the_transitions_points_rows_match_their_columns() {
    let ragged = spec_with("[q(\"4 1\"), q(\"3 1\")]", "[q(\"4 1\")]");
    assert_eq!(
        ragged,
        [
            "current_dac.spec:188:21: row 4 of points(\"transition\", ...) has 1 value, and it has 2 columns (before and after): give one value per column"
        ]
    );
    let wrong_dim = spec_with("[q(\"4 1\"), q(\"3 1\")]", "[q(\"4 1\"), q(\"3 V\")]");
    assert_eq!(
        wrong_dim,
        [
            "current_dac.spec:188:32: column after of points(\"transition\", ...) has values in 1 and in V, of two dimensions: a column's values are of one dimension"
        ]
    );
}
