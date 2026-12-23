// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The resistor-load preamplifier's bench and spec in the format of benches
//! and specs (docs/bench_format.md): that each is its canonical text, and
//! reads and checks against resistor_preamp.proto's messages, the
//! condition's, the schemas of DifferentialLowPassResponse, InputRecovery,
//! OperatingPoint and SweptOffset and the ports of the block's schematic;
//! and that what its port holds is refused where it would fail: its bias
//! nodes' probes named by no path inside the block, and their figures held
//! apart (`each`) under a label without its key's `{}`.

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
            File::Bench => ("resistor_preamp.bench", bench),
            File::Spec | File::Look => ("resistor_preamp.spec", spec),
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
        "blocks.resistor_preamp.ResistorPreampParameters",
        "blocks.resistor_preamp.ResistorPreampRequirements",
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/resistor_preamp formats it"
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
fn a_probe_is_a_net_inside_the_block() {
    // The headroom's, the bench's second of them.
    let bench = text("BENCH");
    let probes = "probes = [net(\"DUT/tail\"), net(\"DUT/ref\")],";
    let at = bench.rfind(probes).expect("the headroom's probes");
    let mut changed = bench.clone();
    changed.replace_range(
        at..at + probes.len(),
        "probes = [net(\"tail\"), net(\"DUT/ref\")],",
    );
    let refused = diagnostics(&changed, &text("SPEC"));
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("tail isn't inside inputs's block under test"),
        "{refused:?}"
    );
}

#[test]
fn each_node_is_labelled_by_its_name() {
    let refused = spec_with("label = \"{}_voltage\"", "label = \"voltage\"");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("voltage: each(...)'s expectations are each labelled by its key"),
        "{refused:?}"
    );
}

#[test]
fn a_wire_pin_must_exist_on_its_element() {
    let bench = text("BENCH");
    let old = "wire(net(\"inp\"), [term(\"VINP.p\"), port(\"DUT.inp\")]),";
    assert!(bench.contains(old), "{old:?} is in the bench");
    let refused = diagnostics(
        &bench.replacen(
            old,
            "wire(net(\"inp\"), [term(\"VINP.x\"), port(\"DUT.inp\")]),",
            1,
        ),
        &text("SPEC"),
    );
    assert_eq!(
        refused,
        [
            "resistor_preamp.bench:18:9: connection `p` of `VINP` is on no net: connect it with a wire, a label, or a port flag",
            "resistor_preamp.bench:29:9: wire for net `inp` names `VINP.x`, but `VINP` has no connection `x` (its connections are `p`, `n`)",
        ]
    );
}
