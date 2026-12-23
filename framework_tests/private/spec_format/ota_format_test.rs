// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The OTA's bench and its two specs in the format of benches and specs
//! (docs/bench_format.md): that each is its canonical text, and reads and
//! checks against ota.proto's messages, the condition's, the measurement
//! types' schemas and the ports of the block's schematic, and that wrong
//! variants of them are refused with each error at its place. The runner
//! checks the OTA's blocks against them (ledare/spec/runner).
//!
//! The types are read from their descriptions, as `ledare_measurement`
//! writes them: the library's AmplifierOffset, OperatingPoint,
//! OpenLoopResponse, LoopGain and OutputNoise, and this package's
//! AmplifierSwing.

use std::path::PathBuf;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use spec_format::{
    Diagnostic, File, FileDescriptorSet, MeasurementType, Schema, check, format, read_bench,
    read_spec,
};

const CONDITION: &str = "ledare.Condition";
const PARAMETERS: &str = "blocks.ota.OtaParameters";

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

/// The ports of the block whose schematic circuit `variable` names.
fn ports(variable: &str) -> Vec<String> {
    let bytes = std::fs::read(runfile(variable)).expect("the circuit");
    let package = Package::decode_from_slice(&bytes).expect("a circuit");
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("the top module");
    top.ports.iter().map(|port| port.name.clone()).collect()
}

/// The descriptors of ota.proto's messages and the condition's, in one set.
fn descriptors() -> FileDescriptorSet {
    let bytes = std::fs::read(runfile("DESCRIPTORS")).expect("the descriptors");
    FileDescriptorSet::decode_from_slice(&bytes).expect("a descriptor set")
}

/// The six types that the bench instantiates, by their descriptions.
fn types() -> Vec<MeasurementType> {
    [
        ("amplifier_offset", "AMPLIFIER_OFFSET"),
        ("operating_point", "OPERATING_POINT"),
        ("open_loop_response", "OPEN_LOOP_RESPONSE"),
        ("loop_gain", "LOOP_GAIN"),
        ("output_noise", "OUTPUT_NOISE"),
        ("amplifier_swing", "AMPLIFIER_SWING"),
    ]
    .into_iter()
    .map(|(name, variable)| {
        let bytes = std::fs::read(runfile(variable)).expect("the description");
        MeasurementType::from_description(name, &bytes).expect("a description")
    })
    .collect()
}

/// A spec of the OTA's bench: the base OTA's or the low-offset OTA's.
struct Use {
    spec: &'static str,
    requirements: &'static str,
    circuit: &'static str,
}

const OTA: Use = Use {
    spec: "SPEC",
    requirements: "blocks.ota.OtaRequirements",
    circuit: "OTA_CIRCUIT",
};

const LOW_OFFSET: Use = Use {
    spec: "LOW_OFFSET_SPEC",
    requirements: "blocks.ota.OtaLowOffsetRequirements",
    circuit: "LOW_OFFSET_CIRCUIT",
};

/// Every diagnostic of reading and checking `bench` and `spec` as `of`,
/// each as `file:line:column: message`.
fn diagnostics(bench: &str, spec: &str, of: &Use) -> Vec<String> {
    let render = |diagnostic: &Diagnostic| {
        let (name, text) = match diagnostic.file {
            File::Bench => ("ota.bench", bench),
            File::Spec | File::Look => ("spec", spec),
        };
        diagnostic
            .render(name, text)
            .lines()
            .next()
            .expect("a line")
            .to_string()
    };
    let (read_bench, read_spec) = (read_bench(bench), read_spec(spec));
    let (bench_model, spec_model) = match (read_bench, read_spec) {
        (Ok(bench), Ok(spec)) => (bench, spec),
        (bench, spec) => {
            let mut all = Vec::new();
            for errors in [bench.err(), spec.err()].into_iter().flatten() {
                all.extend(errors.iter().map(render));
            }
            return all;
        }
    };
    let ports = ports(of.circuit);
    let schema = Schema::new(
        descriptors(),
        PARAMETERS,
        of.requirements,
        CONDITION,
        types(),
        &ports,
    )
    .expect("the OTA's schema");
    check(&bench_model, &spec_model, &schema)
        .iter()
        .map(render)
        .collect()
}

#[test]
fn each_file_is_its_canonical_text() {
    // As the format's formatter writes it (docs/bench_format.md,
    // "Formatting"), which `bazel run //:format` runs.
    for (variable, file) in [
        ("BENCH", File::Bench),
        (OTA.spec, File::Spec),
        (LOW_OFFSET.spec, File::Spec),
    ] {
        let written = text(variable);
        assert_eq!(
            format(&written, file),
            Ok(written.clone()),
            "{variable}'s file is canonical: bazel run //:format -- blocks/ota formats it"
        );
    }
}

#[test]
fn the_bench_and_the_base_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text(OTA.spec), &OTA),
        Vec::<String>::new()
    );
}

#[test]
fn the_bench_and_the_low_offset_spec_check() {
    assert_eq!(
        diagnostics(&text("BENCH"), &text(LOW_OFFSET.spec), &LOW_OFFSET),
        Vec::<String>::new()
    );
}

#[test]
fn the_files_with_crlf_lines_check_as_they_do() {
    let crlf = |text: String| text.replace('\n', "\r\n");
    assert_eq!(
        diagnostics(&crlf(text("BENCH")), &crlf(text(OTA.spec)), &OTA),
        Vec::<String>::new()
    );
    assert_eq!(
        diagnostics(
            &crlf(text("BENCH")),
            &crlf(text(LOW_OFFSET.spec)),
            &LOW_OFFSET
        ),
        Vec::<String>::new()
    );
}

#[test]
fn chains_that_would_overflow_the_parsers_stack_are_refused() {
    // In place of layout().area, each fitting the file's limit: a chain of
    // conditionals, of subscripts and of calls, read on the test's own
    // thread, of Rust's 2 MB stack, where Ruff's recursion would crash.
    let chains = [
        format!("{}1", "1 if True else ".repeat(5000)),
        format!("a{}", "[0]".repeat(50000)),
        format!("f{}", "()".repeat(100000)),
    ];
    let refused: Vec<Vec<String>> = chains
        .iter()
        .map(|chain| variant(Changed::Spec, "layout().area", chain))
        .collect();
    let message = "more than 256 operators, brackets and keywords in an expression and the brackets around it: compute a part of it apart";
    assert_eq!(
        refused,
        [
            vec![format!("spec:89:1916: {message}")],
            vec![format!("spec:89:785: {message}")],
            vec![format!("spec:89:534: {message}")],
        ]
    );
}

#[test]
fn a_statistic_over_a_quantity_checks_in_the_quotient_of_their_units() {
    // As it stands or converted by to(...), as a quantity is.
    for value in [
        "sigma(offsets.offset) / q(\"1 V\")",
        "to(sigma(offsets.offset) / q(\"1 V\"), \"V/V\")",
    ] {
        assert_eq!(
            variant(
                Changed::Spec,
                "label = \"offset_mean\",\n                ),",
                &format!(
                    "label = \"offset_mean\",\n                ),\n                at_most({value}, q(\"1 V/V\"), label = \"ratio\"),"
                ),
            ),
            Vec::<String>::new(),
            "{value}"
        );
    }
}

#[test]
fn the_least_gain_of_db_converts_as_a_value_in_db() {
    // `min_dc_gain` is a field of dB, which the checker types it in, as the
    // run reads the requirements' files: its ratio is amplitude_ratio's, and
    // amplitude_db of it is refused, as it is in dB already.
    let held = "amplitude_db(dc_gain.dc_gain),\n                    r().min_dc_gain,";
    assert_eq!(
        variant(
            Changed::Spec,
            held,
            "dc_gain.dc_gain,\n                    amplitude_ratio(r().min_dc_gain) * q(\"1 V/V\"),"
        ),
        Vec::<String>::new()
    );
    let refused = variant(
        Changed::Spec,
        held,
        "amplitude_db(dc_gain.dc_gain),\n                    amplitude_db(r().min_dc_gain),",
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains(
            "can't take amplitude_db of dB (at 31:34): it is in dB already, which amplitude_db \
             would state it in"
        ),
        "{refused:?}"
    );
}

#[test]
fn the_ports_are_the_drawings() {
    assert_eq!(
        ports(OTA.circuit),
        ["inp", "inn", "out", "ibias", "vdd", "vss"]
    );
    assert_eq!(ports(LOW_OFFSET.circuit), ports(OTA.circuit));
}

/// Which file a variant changes.
#[derive(Clone, Copy)]
enum Changed {
    Bench,
    Spec,
    LowOffsetSpec,
}

/// The diagnostics of the OTA's files with `old`'s first occurrence in
/// `changed` replaced by `new`.
fn variant(changed: Changed, old: &str, new: &str) -> Vec<String> {
    let (mut bench, mut spec, of) = match changed {
        Changed::Bench | Changed::Spec => (text("BENCH"), text(OTA.spec), &OTA),
        Changed::LowOffsetSpec => (text("BENCH"), text(LOW_OFFSET.spec), &LOW_OFFSET),
    };
    let target = match changed {
        Changed::Bench => &mut bench,
        Changed::Spec | Changed::LowOffsetSpec => &mut spec,
    };
    assert!(target.contains(old), "{old:?} is in the file");
    *target = target.replacen(old, new, 1);
    diagnostics(&bench, &spec, of)
}

#[test]
fn wrong_variants_are_refused_at_their_places() {
    use Changed::*;
    let cases: &[(Changed, &str, &str, &[&str])] = &[
        (
            Bench,
            "\"CL\": capacitor(r().load, at = (36, 18)),\n        \"LF\"",
            "\"CL\": capacitor(r().min_dc_gain, at = (36, 18)),\n        \"LF\"",
            // The requirement's field is of dB, which the checker types it in.
            &["ota.bench:13:25: CL's capacitance is of dimension F, and this is in dB"],
        ),
        (
            Bench,
            "follower,\n            inp = net(\"inp\"),",
            "follower,\n            inp = net(\"VIN\"),",
            &[
                "ota.bench:121:19: VIN is a voltage source of follower, where inp binds a net of the fixture: its nets are ibias, inn, inp, out, vdd and vss",
            ],
        ),
        (
            Bench,
            "held = net(\"out\"),\n            doc = \"\"\"\n                The follower's",
            "held = net(\"outp\"),\n            doc = \"\"\"\n                The follower's",
            &[
                "ota.bench:122:20: follower has no net outp, where held binds a net of the fixture: its nets are ibias, inn, inp, out, vdd and vss",
            ],
        ),
        (
            Bench,
            "output = net(\"out\"),\n            source = source(\"VIN\"),\n            start",
            "output = net(\"out\"),\n            source = source(\"CL\"),\n            start",
            &[
                "ota.bench:147:22: CL is a capacitor of follower, where source binds a voltage source of the fixture: of its elements, VDD and VIN are",
            ],
        ),
        (
            Bench,
            "currents = [source(\"VDD\")]",
            "currents = [source(\"VDD\"), source(\"LF\")]",
            &[
                "ota.bench:141:40: LF is an inductor of follower, where currents binds a voltage source of the fixture: of its elements, VDD and VIN are",
            ],
        ),
        (
            Bench,
            "inp = net(\"inp\"),\n            held = net(\"out\"),\n            doc = \"\"\"\n                The follower's",
            "inp = net(\"inp\"),\n            doc = \"\"\"\n                The follower's",
            &[
                "ota.bench:119:9: amplifier_offset needs held, a net of the fixture: give held = ...",
            ],
        ),
        (
            Bench,
            "per_decade = 20,",
            "points = 20,",
            &[
                "ota.bench:150:13: open_loop_response has no parameter points: its parameters are output, source, start, stop and per_decade",
            ],
        ),
        (
            Bench,
            "\"CL\": capacitor(r().load, at = (36, 18)),",
            "\"CL\": capacitor(r().load_capacitance, at = (36, 18)),",
            &[
                "ota.bench:13:25: r() has no field load_capacitance: its fields are load, min_dc_gain, min_unity_gain_frequency, min_phase_margin, max_offset_3sigma, max_systematic_offset, max_supply_current, max_area, max_output_low_per_supply, min_output_high_per_supply, lifetime and max_output_noise",
            ],
        ),
        (
            Bench,
            "        \"CF\": capacitor(q(\"1 F\"), at = (18, 30)),\n",
            "",
            &[
                "ota.bench:22:9: wire for net `inn` names `CF.a`, but `CF` is no part of the module",
                "ota.bench:36:9: label for net `vss` names `CF.b`, but `CF` is no part of the module",
            ],
        ),
        (
            Bench,
            "\"CF\": capacitor(q(\"1 F\"), at = (18, 30)),",
            "\"CF\": capacitor(q(\"1 F\"), at = (18, 30)),\n        \"RX\": resistor(q(\"1 ohm\"), at = (32, 30)),",
            &[
                "ota.bench:16:9: connection `a` of `RX` is on no net: connect it with a wire, a label, or a port flag",
                "ota.bench:16:9: connection `b` of `RX` is on no net: connect it with a wire, a label, or a port flag",
            ],
        ),
        (
            Bench,
            "ground = net(\"vss\")",
            "ground = net(\"gnd\")",
            &[
                "ota.bench:7:14: fixture follower has no net gnd: ground is one of its nets, ibias, inn, inp, out, vdd and vss",
            ],
        ),
        (
            Bench,
            "testbench(open_loop, common_mode = half_supply)",
            "open_loop",
            &[
                "ota.bench:166:13: fixture open_loop takes common_mode, of dimension V: write testbench(open_loop, common_mode = ...)",
            ],
        ),
        (
            Bench,
            "testbench(open_loop, common_mode = half_supply)",
            "testbench(open_loop, common_mode = p().bias_current)",
            &[
                "ota.bench:166:48: open_loop's parameter common_mode is of dimension V, and this is in A",
            ],
        ),
        (
            Bench,
            "half_supply = condition().vdd / 2",
            "half_supply = condition().vdd > 2",
            &[
                "ota.bench:4:15: a comparison is outside an expression of quantities: an expression holds numbers, quantities as q(\"0.95 V\"), names, `+ - * / **`, parentheses and calls of the functions",
            ],
        ),
        (
            Bench,
            "operating_point(\n",
            "dc_operating_point(\n",
            &[
                "ota.bench:139:27: no measurement type is named dc_operating_point: the bench's types are amplifier_offset, amplifier_swing, loop_gain, open_loop_response, operating_point and output_noise",
            ],
        ),
        (
            Bench,
            "corner = \"tt\"",
            "corner = \"typical\"",
            &["ota.bench:133:31: \"typical\" is no corner: the corners are tt, ff, ss, fs and sf"],
        ),
        (
            Bench,
            "wire(net(\"inp\"), [term(\"VIN.p\"), port(\"DUT.inp\")]),",
            "wire(net(\"inp\"), [term(\"VIN.x\"), port(\"DUT.inp\")]),",
            &[
                "ota.bench:12:9: connection `p` of `VIN` is on no net: connect it with a wire, a label, or a port flag",
                "ota.bench:18:9: wire for net `inp` names `VIN.x`, but `VIN` has no connection `x` (its connections are `p`, `n`)",
            ],
        ),
        (
            Bench,
            "per_decade = 20,",
            "per_decade = 20.5,",
            &["ota.bench:150:26: per_decade is an int32, a whole number, not 20.5"],
        ),
        // The loop as it was written before LoopGain, an OpenLoopResponse
        // with a flag that made it the loop gain (decisions/specs.md, "A
        // measurement type measures one thing of one kind of fixture; ...").
        (
            Bench,
            "\"loop\": loop_gain(\n            in_use,\n            output = net(\"out\"),\n            source = source(\"VIN\"),\n",
            "\"loop\": open_loop_response(\n            in_use,\n            output = net(\"out\"),\n            source = source(\"VIN\"),\n            closed = True,\n",
            &[
                "ota.bench:157:13: open_loop_response has no parameter closed: its parameters are output, source, start, stop and per_decade",
            ],
        ),
        (
            Spec,
            "bench().dc_gain",
            "bench().dc_gains",
            &[
                "spec:27:44: the bench has no measurement dc_gains: its measurements are dc_gain, fine_transfer_curve, loop, noise, nominal_offset, offset, supply_current and transfer_curve",
            ],
        ),
        (
            Spec,
            "at_least(loop.phase_margin, r().min_phase_margin",
            "at_least(loop.phase_margin, r().min_unity_gain_frequency",
            &[
                "spec:40:45: phase_margin's value is in deg and its limit in Hz, two dimensions: hold a figure to a limit of its own dimension",
            ],
        ),
        (
            Spec,
            "loop.phase_margin,",
            "loop.phase,",
            &[
                "spec:40:26: loop has no field phase: its fields are dc_gain, unity_gain_frequency and phase_margin",
            ],
        ),
        (
            Spec,
            "monte_carlo(bench().offset, samples = 50)",
            "bench().offset",
            &[
                "spec:95:35: sigma reads a population of Monte Carlo samples, and offsets is a measurement of one: measure monte_carlo(bench().offset, samples = 50)",
                "spec:97:30: mean reads a population of Monte Carlo samples, and offsets is a measurement of one: measure monte_carlo(bench().offset, samples = 50)",
            ],
        ),
        (
            Spec,
            "abs(mean(offsets.offset))",
            "abs(offsets.offset)",
            &[
                "spec:97:25: offsets is a population of Monte Carlo samples: an expression reads a statistic of its figures, as sigma(offsets.offset)",
            ],
        ),
        (
            Spec,
            "label = \"offset_mean\",\n                ),",
            "label = \"offset_mean\",\n                ),\n                at_most(-sigma(offsets.offset), q(\"1 V\"), label = \"negated\"),",
            &[
                "spec:101:25: a spread is never negated: its negation would make it negative, which passes any upper limit however large the spread is; take the size of what has a sign, abs(...)",
            ],
        ),
        (
            Spec,
            "supply_current.currents[\"VDD\"],\n                    r().max_supply_current",
            "supply_current.currents[\"VIN\"],\n                    r().max_supply_current",
            &[
                "spec:58:21: supply_current.currents has no \"VIN\": its instance reads currents of VDD",
            ],
        ),
        (
            Spec,
            "absolute = r().max_systematic_offset,\n                    label = \"systematic_offset\"",
            "absolute = r().max_supply_current,\n                    label = \"systematic_offset\"",
            &[
                "spec:65:32: systematic_offset's tolerance is a difference of its target's, in V, and this is in A",
            ],
        ),
        (
            Spec,
            "\"area\": test(",
            "\"test_area\": test(",
            &["spec:88:9: a test is named without test_, which its reports add: \"area\""],
        ),
        (
            Spec,
            "    no_activity = \"\"\"\n        biased at DC: an amplifier whose supply current is its bias, which its DC state carries\n    \"\"\",\n",
            "",
            &[
                "spec: a spec says whether its block has activities: declare activities = {...}, or no_activity = \"why\"",
            ],
        ),
        (
            Spec,
            "layout().area",
            "layout().size",
            &[
                "spec:89:31: the framework gives no layout().size: of layout() it gives layout().area, layout().width and layout().coupling",
            ],
        ),
        (
            Spec,
            "samples = 50",
            "samples = 1",
            &["spec:93:74: samples is a whole number of samples, at least 2, as 50"],
        ),
        (
            Spec,
            "bench().follower,\n            typical = True,",
            "bench().follower,\n            steered = port(\"inp\"),",
            &[
                "spec:8:9: exactly one DC state is typical = True: the one at which the block typically runs, where the symmetry test takes the drops",
                "spec:20:19: a state or an activity is steered, so the spec doesn't say why its use holds no input above the other: leave out no_steering",
            ],
        ),
        (
            LowOffsetSpec,
            "/ process().threshold_gradient",
            "/ process().current_factor_gradient",
            &[
                "spec:129:21: can't state V/(%/mm) (at 129:24) in m: \"V/(%/mm)\" doesn't convert to \"m\": they are of different dimensions; to(...) states a value in a unit of its own dimension",
            ],
        ),
        (
            LowOffsetSpec,
            "condition().supply_scale * nominal_offset.offset",
            "condition().supply_scale * nominal_offset.offset * nominal_offset.offset",
            &[
                "spec:69:21: can't subtract V*V (at 69:37) from V (at 69:21): a subtraction's operands are of one dimension",
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (changed, old, new, expected) in cases {
        let got = variant(*changed, old, new);
        if got != *expected {
            failures.push(format!(
                "{old:?} -> {new:?}:\n  expected {expected:#?}\n  got {got:#?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The confirmed bug of the decibels and ratios proposal: the OTA's least
/// gain is a field of dB (`min_dc_gain`), so 0.9 times it, which could mean
/// 0.9 of its dB, 90 % of the gain's amplitude or 90 % of its power, is
/// refused when the spec is checked, before anything simulates, as is the
/// gain in V/V held to it bare; each of its two readings, written, checks.
#[test]
fn a_number_scaling_the_least_gain_in_db_is_refused_when_the_spec_is_checked() {
    let held = "amplitude_db(dc_gain.dc_gain),\n                    r().min_dc_gain,";
    for spec in [Changed::Spec, Changed::LowOffsetSpec] {
        let (old, value) = match spec {
            Changed::LowOffsetSpec => (
                "at_least(amplitude_db(dc_gain.dc_gain), r().min_dc_gain,",
                "at_least(dc_gain.dc_gain, 0.9 * r().min_dc_gain,",
            ),
            _ => (
                held,
                "dc_gain.dc_gain,\n                    0.9 * r().min_dc_gain,",
            ),
        };
        let found = variant(spec, old, value);
        assert!(
            found
                .iter()
                .any(|d| d.contains("a number never scales a value in dB")),
            "{found:?}"
        );
    }
    let gain = "amplitude_db(dc_gain.dc_gain),\n                    r().min_dc_gain,";
    assert!(
        variant(
            Changed::Spec,
            gain,
            "dc_gain.dc_gain,\n                    r().min_dc_gain,"
        )[0]
        .contains("a value in dB and a linear value aren't compared"),
    );
    for written in [
        "amplitude_db(dc_gain.dc_gain),\n                    r().min_dc_gain ** 0.9,",
        "amplitude_db(dc_gain.dc_gain),\n                    amplitude_db(0.9 * amplitude_ratio(r().min_dc_gain)),",
    ] {
        assert_eq!(variant(Changed::Spec, gain, written), Vec::<String>::new());
    }
}
