// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The mirror bank's bench and spec in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against mirror_bank.proto's messages, the condition's, its own
//! types' schemas and the ports and MOSFETs of the block's schematic; and
//! that what its port holds is refused where it would fail: a weight of a
//! MOSFET that the schematic doesn't have, a stepped ammeter that the
//! fixture doesn't have, a centre of each output's own beside one ratio,
//! the spread read outside each sample's map, each part's drift read but
//! through its statistic, and the coupling into ibias read without adding
//! its aggressors'.

use std::path::PathBuf;

use buffa::Message;
use circuit_rust_proto::ledare::{Module, Package, device, module};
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

/// The MOSFETs of the block's schematic circuit, by name.
fn mosfets() -> Vec<String> {
    let Some(module::Body::Netlist(netlist)) = &top().body else {
        panic!("a schematic's netlist");
    };
    netlist
        .devices
        .iter()
        .filter(|found| matches!(found.kind, Some(device::Kind::Mosfet(_))))
        .map(|found| found.name.clone())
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
            File::Bench => ("mirror_bank.bench", bench),
            File::Spec | File::Look => ("mirror_bank.spec", spec),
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
        "blocks.mirror_bank.MirrorBankParameters",
        "blocks.mirror_bank.MirrorBankRequirements",
        "ledare.Condition",
        vec![
            described("output_compliance", "OUTPUT_COMPLIANCE"),
            described("output_ratios", "OUTPUT_RATIOS"),
            described("output_step", "OUTPUT_STEP"),
        ],
        &ports(),
    )
    .expect("the bank's schema")
    .with_port_groups(port_groups())
    .with_mosfets(mosfets());
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

/// The diagnostics of the bank's files with `old`'s first occurrence in the
/// bench replaced by `new`.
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

/// That `found`, diagnostics, is one that holds `why`.
fn one_saying(found: &[String], why: &str) {
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains(why), "{found:?}");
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
            "{variable}'s file is canonical: bazel run //:format -- blocks/mirror_bank formats it"
        );
    }
}

#[test]
fn the_bench_and_the_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text("SPEC")),
        Vec::<String>::new()
    );
    // Its reference and its outputs, M1 to M4, which the bench weighs by
    // their multipliers over M0's.
    assert_eq!(ports(), ["ibias", "outa", "outb", "outc", "outd", "vss"]);
    assert_eq!(
        port_groups(),
        vec![(
            "outputs".to_string(),
            ["outa", "outb", "outc", "outd"].map(String::from).to_vec()
        )]
    );
    assert_eq!(mosfets(), ["M0", "M1", "M2", "M3", "M4"]);
}

#[test]
fn swapped_ammeters_and_wrong_terminal_are_refused() {
    let swapped = bench_with(
        "[source(\"AA\"), source(\"AB\"), source(\"AC\"), source(\"AD\")],\n                terminal = \"n\",",
        "[source(\"AB\"), source(\"AA\"), source(\"AC\"), source(\"AD\")],\n                terminal = \"n\",",
    );
    assert_eq!(swapped.len(), 2, "{swapped:?}");
    assert!(
        swapped[0].contains(
            "ammeters: port group \"outputs\" member outa expects a source on DUT.outa (net outa), but AB.n is on net outb"
        ),
        "{swapped:?}"
    );
    let wrong_terminal = bench_with(
        "[source(\"AA\"), source(\"AB\"), source(\"AC\"), source(\"AD\")],\n                terminal = \"n\",",
        "[source(\"AA\"), source(\"AB\"), source(\"AC\"), source(\"AD\")],\n                terminal = \"p\",",
    );
    assert_eq!(wrong_terminal.len(), 4, "{wrong_terminal:?}");
    assert!(
        wrong_terminal[0].contains(
            "ammeters: port group \"outputs\" member outa expects a source on DUT.outa (net outa), but AA.p is on net vo"
        ),
        "{wrong_terminal:?}"
    );
}

#[test]
fn a_weight_is_of_a_mosfet_of_the_schematic() {
    one_saying(
        &bench_with(
            "schematic().mosfets[\"M4\"].multiplier",
            "schematic().mosfets[\"M5\"].multiplier",
        ),
        "the block's schematic has no MOSFET M5: its MOSFETs are M0, M1, M2, M3 and M4",
    );
}

#[test]
fn the_stepped_ammeter_is_one_of_the_fixtures_sources() {
    one_saying(
        &bench_with("stepped = source(\"AD\")", "stepped = source(\"AX\")"),
        "AX",
    );
}

#[test]
fn each_outputs_centre_is_its_own_of_each_outputs_ratio() {
    one_saying(
        &spec_with(
            "each(point.ratios),\n                    each(point.weights),\n                    relative = r().max_ratio_error,\n                    label = \"ratio_{}\",",
            "point.ratios[\"outa\"],\n                    each(point.weights),\n                    relative = r().max_ratio_error,\n                    label = \"ratio_outa\",",
        ),
        "a limit of each key's own, each(...), is the limit of an expectation whose value is each(...)",
    );
}

#[test]
fn the_spread_reads_across_each_samples_map() {
    one_saying(
        &spec_with(
            "each(3 * sigma(points.normalized_ratios)),\n                    r().max_ratio_3sigma,\n                    label = \"ratio_3sigma_{}\",",
            "3 * sigma(points.normalized_ratios),\n                    r().max_ratio_3sigma,\n                    label = \"ratio_3sigma\",",
        ),
        "points.normalized_ratios is a map",
    );
}

#[test]
fn each_parts_drift_is_read_through_its_statistic() {
    // Each sample's spread over the temperatures, which a statistic alone
    // reads, the samples paired by their numbers (proposals/done/spec_reductions.md,
    // step 6).
    one_saying(
        &spec_with(
            "\"outa\": 3 * sigma(drift_outa),",
            "\"outa\": 3 * drift_outa,",
        ),
        "drift_outa is a value of each Monte Carlo sample of points, which an expression reads through a statistic, as sigma(drift_outa) or mean(drift_outa)",
    );
}

#[test]
fn the_coupling_adds_its_aggressors() {
    one_saying(
        &spec_with(
            "sum(abs(layout().coupling[\"ibias\"]))",
            "abs(layout().coupling[\"ibias\"])",
        ),
        "layout().coupling[\"ibias\"] is a map by aggressor",
    );
}

#[test]
fn a_wire_pin_must_exist_on_its_element() {
    assert_eq!(
        bench_with(
            "wire(net(\"ibias\"), [term(\"IBIAS.n\"), port(\"DUT.ibias\")]),",
            "wire(net(\"ibias\"), [term(\"IBIAS.x\"), port(\"DUT.ibias\")]),",
        ),
        [
            "mirror_bank.bench:16:9: connection `n` of `IBIAS` is on no net: connect it with a wire, a label, or a port flag",
            "mirror_bank.bench:30:9: wire for net `ibias` names `IBIAS.x`, but `IBIAS` has no connection `x` (its connections are `p`, `n`)",
        ]
    );
}
