// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Sign-off's test fixtures' benches and specs (this package): that each is
//! its canonical text, as `bazel run //:format` writes it, and that each
//! spec with its bench checks as a block's do, against the descriptors of
//! its messages and the condition's, no measurement type and the ports of
//! the blocks that the fixtures place it on; and that wrong copies of them
//! are refused, each error at its place.

use std::path::PathBuf;

use buffa::Message;
use spec_format::{
    Diagnostic, File, FileDescriptorSet, Schema, check, format, read_bench, read_spec,
};

const CONDITION: &str = "ledare.Condition";

/// The ports of the blocks that each bench's specs are placed on, in their
/// order, as their schematics state them: the inverter's
/// (electromigration/inverters.py), the loaded inverter's (testing.py), the
/// protected inverter's (diode_bias/protected.py) and the hot carriers'
/// stated inverter's alike; the differential pair's
/// (electromigration/electromigration_fixtures.py); and the current
/// mirror's (ledare/layout/check_test.py, `grouped_mirror`).
const INVERTER_PORTS: [&str; 4] = ["a", "y", "vdd", "vss"];
const PAIR_PORTS: [&str; 6] = ["inp", "inn", "outp", "outn", "tail", "vss"];
const MIRROR_PORTS: [&str; 3] = ["iin", "iout", "vss"];

/// A bench, its ports, and its messages' descriptors and full names.
struct Bench {
    file: &'static str,
    ports: &'static [&'static str],
    descriptors: &'static str,
    parameters: &'static str,
    requirements: &'static str,
}

const INVERTER: Bench = Bench {
    file: "inverter.bench",
    ports: &INVERTER_PORTS,
    descriptors: "INVERTER_DESCRIPTORS",
    parameters: "ledare.Length",
    requirements: "ledare.electromigration.testing.Use",
};

const PAIR: Bench = Bench {
    file: "pair.bench",
    ports: &PAIR_PORTS,
    descriptors: "INVERTER_DESCRIPTORS",
    parameters: "ledare.Length",
    requirements: "ledare.electromigration.testing.Use",
};

const MIRROR: Bench = Bench {
    file: "mirror.bench",
    ports: &MIRROR_PORTS,
    descriptors: "MIRROR_DESCRIPTORS",
    parameters: "ledare.NoParameters",
    requirements: "ledare.NoRequirements",
};

/// Every spec of the package with its bench, as BUILD.bazel's `_SPECS`
/// pairs them.
const SPECS: [(&str, &Bench); 12] = [
    ("diode_both.spec", &INVERTER),
    ("diode_idle.spec", &INVERTER),
    ("inverter_biased.spec", &INVERTER),
    ("inverter_idle.spec", &INVERTER),
    ("inverter_logic.spec", &INVERTER),
    ("mirror.spec", &MIRROR),
    ("mirror_unbiased.spec", &MIRROR),
    ("pair_balanced.spec", &PAIR),
    ("pair_one_way.spec", &PAIR),
    ("pair_slewing.spec", &PAIR),
    ("pair_steered.spec", &PAIR),
    ("pair_wrong.spec", &PAIR),
];

fn runfile(path: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is in the runfiles"))
}

/// The package's file `name`, read, by its path in the runfiles that the
/// build's glob of them gives.
fn text(name: &str) -> String {
    let given = std::env::var("FILES").expect("FILES is set");
    let path = given
        .split_whitespace()
        .find(|path| path.rsplit('/').next() == Some(name))
        .unwrap_or_else(|| panic!("{name} is a file of the package"));
    std::fs::read_to_string(runfile(path)).unwrap_or_else(|_| panic!("{name} reads"))
}

fn descriptors(variable: &str) -> FileDescriptorSet {
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    let bytes = std::fs::read(runfile(&path)).expect("the descriptors");
    FileDescriptorSet::decode_from_slice(&bytes).expect("a descriptor set")
}

/// Every diagnostic of reading and checking `bench` and `spec` as `of`'s,
/// on `ports`, each as `file:line:column: message`.
fn diagnostics(bench: &str, spec: &str, of: &Bench, ports: &[&str]) -> Vec<String> {
    let render = |diagnostic: &Diagnostic| {
        let (name, text) = match diagnostic.file {
            File::Bench => (of.file, bench),
            File::Spec | File::Look => ("spec", spec),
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
            return [bench.err(), spec.err()]
                .into_iter()
                .flatten()
                .flat_map(|errors| errors.iter().map(render).collect::<Vec<_>>())
                .collect();
        }
    };
    let ports: Vec<String> = ports.iter().map(|port| port.to_string()).collect();
    let schema = Schema::new(
        descriptors(of.descriptors),
        of.parameters,
        of.requirements,
        CONDITION,
        Vec::new(),
        &ports,
    )
    .expect("the fixtures' schema");
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The names of the files that the test checks, the benches' and the
/// specs', sorted.
fn checked() -> Vec<String> {
    let mut names: Vec<String> = [INVERTER.file, PAIR.file, MIRROR.file]
        .into_iter()
        .chain(SPECS.iter().map(|(name, _)| *name))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

/// What differs between `found`, the names of the package's files of
/// benches and specs, and the files that the test checks: each that the
/// test doesn't check, and each that it checks of no file, sorted; empty
/// where they are the same.
fn unchecked(found: &[String]) -> Vec<String> {
    let checked = checked();
    let mut problems: Vec<String> = found
        .iter()
        .filter(|name| !checked.contains(name))
        .map(|name| format!("{name} is no file that the test checks"))
        .collect();
    problems.extend(
        checked
            .iter()
            .filter(|name| !found.contains(name))
            .map(|name| format!("the test checks {name}, which isn't the package's")),
    );
    problems.sort();
    problems
}

/// The names of the package's files of benches and specs, as the build
/// globs them.
fn inventory() -> Vec<String> {
    let given = std::env::var("FILES").expect("FILES is set");
    let mut names: Vec<String> = given
        .split_whitespace()
        .map(|path| path.rsplit('/').next().expect("a file's name").to_string())
        .collect();
    names.sort();
    names
}

#[test]
fn every_file_of_the_package_is_one_that_the_test_checks() {
    assert_eq!(inventory().len(), 15);
    assert_eq!(unchecked(&inventory()), Vec::<String>::new());
    // A copy of the inventory with a spec more, which no case checks, and
    // one without a bench, which the cases check.
    let mut extra = inventory();
    extra.push("extra.spec".to_string());
    assert_eq!(
        unchecked(&extra),
        vec!["extra.spec is no file that the test checks"]
    );
    let fewer: Vec<String> = inventory()
        .into_iter()
        .filter(|name| name != "pair.bench")
        .collect();
    assert_eq!(
        unchecked(&fewer),
        vec!["the test checks pair.bench, which isn't the package's"]
    );
}

#[test]
fn each_file_is_its_canonical_text() {
    let mut files: Vec<(&str, File)> = [INVERTER.file, PAIR.file, MIRROR.file]
        .into_iter()
        .map(|name| (name, File::Bench))
        .collect();
    files.extend(SPECS.iter().map(|(name, _)| (*name, File::Spec)));
    assert_eq!(files.len(), 15);
    for (name, kind) in files {
        let written = text(name);
        assert_eq!(
            format(&written, kind),
            Ok(written.clone()),
            "{name} is canonical: bazel run //:format -- ledare/signoff/fixture_specs formats it"
        );
    }
}

#[test]
fn each_spec_checks_with_its_bench_on_its_blocks_ports() {
    for (spec, bench) in SPECS {
        assert_eq!(
            diagnostics(&text(bench.file), &text(spec), bench, bench.ports),
            Vec::<String>::new(),
            "{spec} on {}",
            bench.file
        );
    }
}

#[test]
fn a_spec_on_another_blocks_ports_is_refused() {
    // The inverter's DC state on the mirror's ports: each fixture of the
    // bench binds pins that the block lacks, and leaves its own on no net.
    let unbound = |line: u32, pin: &str| {
        format!(
            "inverter.bench:{line}:9: connection `{pin}` of `DUT` is on no net: connect it with a \
             wire, a label, or a port flag"
        )
    };
    let lacked = |line: u32, what: &str, net: &str, pin: &str| {
        format!(
            "inverter.bench:{line}:9: {what} for net `{net}` names `DUT.{pin}`, but `DUT` has \
             no connection `{pin}` (its connections are `iin`, `iout`, `vss`)"
        )
    };
    assert_eq!(
        diagnostics(
            &text(INVERTER.file),
            &text("inverter_biased.spec"),
            &INVERTER,
            &MIRROR_PORTS,
        ),
        vec![
            unbound(11, "iin"),
            unbound(11, "iout"),
            lacked(16, "wire", "a", "a"),
            lacked(20, "label", "y", "y"),
            lacked(22, "label", "vdd", "vdd"),
            unbound(33, "iin"),
            unbound(33, "iout"),
            lacked(51, "wire", "a", "a"),
            lacked(55, "label", "y", "y"),
            lacked(58, "label", "vdd", "vdd"),
        ]
    );
}

#[test]
fn a_steered_input_that_isnt_a_port_is_refused() {
    let wrong = text("pair_wrong.spec").replace("port(\"tail\")", "port(\"rail\")");
    assert_ne!(wrong, text("pair_wrong.spec"));
    assert_eq!(
        diagnostics(&text(PAIR.file), &wrong, &PAIR, &PAIR_PORTS),
        vec![
            "spec:9:23: the block under test has no port rail: steered names one of its \
             inputs, of inp, inn, outp, outn, tail and vss"
        ]
    );
}

#[test]
fn a_hook_of_no_fixture_of_its_bench_is_refused() {
    let wrong = text("mirror.spec").replace("bench().fed", "bench().unfed");
    assert_ne!(wrong, text("mirror.spec"));
    assert_eq!(
        diagnostics(&text(MIRROR.file), &wrong, &MIRROR, &MIRROR_PORTS),
        vec!["spec:6:33: the bench has no fixture unfed: its fixtures are fed"]
    );
}
