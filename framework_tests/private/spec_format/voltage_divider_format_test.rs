// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage divider's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against voltage_divider.proto's messages, the condition's, the
//! PDK's descriptor's, OperatingPoint's schemas and the ports of the block's
//! schematic; that a ratio of voltages, in V/V, takes a target that is a
//! number, as like units cancel; and that what its port holds is refused
//! where it would fail: a statistic of anything but a ratio's samples that
//! holds resistors' size, and a resistance in ohm times a length.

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
            File::Bench => ("voltage_divider.bench", bench),
            File::Spec | File::Look => ("voltage_divider.spec", spec),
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
        "blocks.voltage_divider.VoltageDividerParameters",
        "blocks.voltage_divider.VoltageDividerRequirements",
        "ledare.Condition",
        vec![
            MeasurementType::from_description("operating_point", &description)
                .expect("a description"),
        ],
        &ports(),
    )
    .expect("the divider's schema");
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the divider's files with `old`'s first occurrence in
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/voltage_divider formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
    assert_eq!(ports(), ["vin", "out", "vss"]);
}

#[test]
fn a_ratio_of_voltages_takes_a_target_that_is_a_number() {
    // Like units cancel, so the ratio, of voltages, in V/V, is held to the
    // target, a ratio of counts, a number, as it is to its statement in V/V,
    // which the spec writes so that its report records the unit
    // (decisions/specs.md, "A ratio of two quantities of one dimension is
    // stated in that ratio's unit, ..."): only that statement is then read
    // nowhere.
    let refused = spec_with(
        "                    target_ratio,\n",
        "                    target,\n",
    );
    assert_eq!(
        refused,
        [
            "voltage_divider.spec:5:1: the formula target_ratio is read nowhere: read it, or remove it"
        ]
    );
}

#[test]
fn only_the_ratios_spread_holds_resistors_size() {
    let refused = spec_with(
        "3 * sigma(dividers.voltages[\"out\"] / condition().vdd) / target,",
        "mean(dividers.voltages[\"out\"] / condition().vdd) / target,",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains(
            "ratio_3sigma holds resistors' size, which only a spread of Monte Carlo samples holds"
        ),
        "{refused:?}"
    );
}

#[test]
fn the_squares_scale_a_sheet_resistance_per_square() {
    // A ratio of lengths, a number of squares, as a square is, which a
    // resistance per square makes a resistance, and a length doesn't.
    for squares in ["squares / q(\"1 sq\")", "squares * q(\"1 sq\")"] {
        assert_eq!(
            spec_with("\"ohm/sq\") * squares", &format!("\"ohm/sq\") * {squares}")),
            Vec::<String>::new(),
            "{squares}"
        );
    }
    let refused = spec_with(
        "\"ohm/sq\") * squares",
        "\"ohm/sq\") * squares * q(\"1 m\")",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("can't add"), "{refused:?}");
}

#[test]
fn a_wire_pin_must_exist_on_its_element() {
    let bench = text("BENCH");
    let old = "wire(net(\"vin\"), [term(\"VIN.p\"), port(\"DUT.vin\")]),";
    assert!(bench.contains(old), "{old:?} is in the bench");
    let refused = diagnostics(
        &bench.replacen(
            old,
            "wire(net(\"vin\"), [term(\"VIN.x\"), port(\"DUT.vin\")]),",
            1,
        ),
        &text("SPEC"),
    );
    assert_eq!(
        refused,
        [
            "voltage_divider.bench:8:9: connection `p` of `VIN` is on no net: connect it with a wire, a label, or a port flag",
            "voltage_divider.bench:11:9: wire for net `vin` names `VIN.x`, but `VIN` has no connection `x` (its connections are `p`, `n`)",
        ]
    );
}
