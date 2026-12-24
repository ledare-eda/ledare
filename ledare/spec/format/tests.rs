// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The reader's and the checker's tests, on a buffer of the tests' own
//! (format_test.proto), the descriptions of the library's types that its
//! bench instantiates, and a type of the tests' own. Each refusal is held to
//! its words and its place, `file:line:column: message`.

use crate::diagnostic::{Diagnostic, File};
use crate::model::{
    Bench, Expectation, Expression, Spec, argument, element, expectation, measure, source,
};
use buffa::Message;

use crate::names;
use crate::{
    FileDescriptorSet, MeasurementType, ROLES, Schema, TypeRole, check, check_bench, check_typed,
    read_bench, read_spec,
};

pub(crate) const BENCH: &str = r#"buffer = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14)),
        "CL": capacitor(r().load, at = (28, 14)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
        wire(net("out"), [port("DUT.out"), term("CL.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("CL.b")),
    ],
)

biased = fixture(
    parameters = [level := parameter("V")],
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(level, at = (6, 14)),
        "RL": resistor(q("10 kohm"), at = (28, 14)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
        wire(net("out"), [port("DUT.out"), term("RL.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("RL.b")),
    ],
)

bench(
    measurements = {
        "offset": amplifier_offset(buffer, inp = net("inp"), held = net("out")),
        "response": open_loop_response(
            buffer,
            output = net("out"),
            source = source("VIN"),
            start = q("1 Hz"),
            stop = q("1 GHz"),
            per_decade = 10,
        ),
        "levels": operating_point(buffer, voltages = [net("out")], currents = [source("VDD"), source("VIN")]),
        "swing": amplifier_swing(
            testbench(biased, level = condition().vdd / 2),
            source = source("VIN"),
            output = net("out"),
            span = q("0.1 V"),
            step = q("1 mV"),
            at = pvt(corner = "tt", temperature = 27, supply = 1.0),
        ),
        "settling": settling(buffer, source = source("VIN"), samples = [q("1 ns"), q("2 ns")]),
    },
)
"#;

pub(crate) const SPEC: &str = r#"spec(
    dc_states = {"buffer": dc_state(bench().buffer, typical = True)},
    no_activity = "biased at DC",
    no_steering = "a buffer of a DC level",
    tests = {
        "response": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125) * supplies(0.9, 1.1) * passive_corners(),
            measures = [response := bench().response, levels := bench().levels],
            expect = [
                at_least(response.dc_gain, r().min_gain, label = "gain"),
                between(
                    response.phase_margin,
                    r().min_phase_margin,
                    q("180 deg"),
                    label = "phase_margin",
                ),
                within(
                    levels.currents["VDD"],
                    p().bias_current * (1 + p().tail_ratio),
                    relative = 0.2,
                    label = "current",
                ),
                within(levels.voltages["out"], condition().vdd / 2, absolute = r().max_offset, label = "level"),
            ],
        ),
        "offset": test(
            measures = [
                offsets := monte_carlo(bench().offset, samples = 30),
                cases := gradients(bench().offset),
            ],
            expect = [
                at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_most(
                    threshold_sensitivity(cases.offset),
                    r().max_offset
                    / process().threshold_gradient,
                    label = "threshold",
                ),
            ],
        ),
        "area": test(expect = [at_most(layout().area, r().max_area, label = "area")]),
        "settled": test(
            measures = [
                step := bench().settling,
                steps := monte_carlo(bench().settling, samples = 30),
                shifts := gradients(bench().settling),
            ],
            expect = [at_most(step.kick, r().max_offset, label = "kick")],
        ),
    },
)
"#;

/// The descriptors of the tests' block and type and of the condition, in one
/// set.
fn descriptors() -> FileDescriptorSet {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("FORMAT_TEST_DESCRIPTORS").expect("the descriptors' path");
    let file = runfiles.rlocation(&path).expect("the descriptors");
    FileDescriptorSet::decode_from_slice(&std::fs::read(file).expect("the descriptors"))
        .expect("a descriptor set")
}

fn role(field: &str, reference: &str, repeated: bool) -> TypeRole {
    TypeRole {
        field: field.to_string(),
        reference: format!("ledare.{reference}"),
        repeated,
    }
}

/// The type `name` that its description, the runfile that `variable`
/// names, describes, as `ledare_measurement` wrote it.
fn described(name: &str, variable: &str) -> MeasurementType {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the description's path");
    let file = runfiles.rlocation(&path).expect("the description");
    let bytes = std::fs::read(file).expect("the description");
    MeasurementType::from_description(name, &bytes).expect("a description")
}

/// The types: the library's three, by their descriptions, and the tests'
/// own: the swing, whose span and step are required, the settling, whose
/// result an expectation of several reads across, and a loop broken at a
/// terminal.
fn types() -> Vec<MeasurementType> {
    vec![
        described("amplifier_offset", "AMPLIFIER_OFFSET"),
        described("operating_point", "OPERATING_POINT"),
        described("open_loop_response", "OPEN_LOOP_RESPONSE"),
        MeasurementType {
            name: "amplifier_swing".to_string(),
            parameters: "ledare.format_test.SwingParameters".to_string(),
            result: "ledare.format_test.SwingResult".to_string(),
            descriptors: descriptors(),
            roles: vec![
                role("source", "Source", false),
                role("output", "Net", false),
            ],
            search: false,
            max_stages: 1,
        },
        MeasurementType {
            name: "settling".to_string(),
            parameters: "ledare.format_test.SettlingParameters".to_string(),
            result: "ledare.format_test.SettlingResult".to_string(),
            descriptors: descriptors(),
            roles: vec![
                role("source", "Source", false),
                role("taps", "Net", true),
                role("channels", "Net", true),
                role("groups", "Net", true),
            ],
            search: false,
            max_stages: 1,
        },
        MeasurementType {
            name: "broken_loop".to_string(),
            parameters: "ledare.format_test.BreakParameters".to_string(),
            result: "ledare.format_test.SwingResult".to_string(),
            descriptors: descriptors(),
            roles: vec![role("broken_at", "Terminal", false)],
            search: false,
            max_stages: 1,
        },
    ]
}

fn ports() -> Vec<String> {
    ["inp", "out", "vdd", "vss"].map(String::from).to_vec()
}

/// The first line of each diagnostic, as a reader sees it.
fn rendered(diagnostics: &[Diagnostic], bench: &str, spec: &str) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let (path, text) = match diagnostic.file {
                File::Bench => ("bench", bench),
                File::Spec | File::Look => ("spec", spec),
            };
            let rendered = diagnostic.render(path, text);
            rendered.lines().next().expect("a line").to_string()
        })
        .collect()
}

/// Every diagnostic of reading and checking `bench` and `spec`. Each that
/// reads prints as a canonical text that reads back to its model
/// (print_tests.rs), so that every fixture of the tests holds the printer.
pub(crate) fn diagnostics(bench: &str, spec: &str) -> Vec<String> {
    let (read_bench, read_spec) = (read_bench(bench), read_spec(spec));
    if let Ok(model) = &read_bench {
        crate::print_tests::round_trips_bench(model);
    }
    if let Ok(model) = &read_spec {
        crate::print_tests::round_trips_spec(model);
    }
    let (bench_model, spec_model) = match (read_bench, read_spec) {
        (Ok(bench_model), Ok(spec_model)) => (bench_model, spec_model),
        (bench_read, spec_read) => {
            let mut all = Vec::new();
            for errors in [bench_read.err(), spec_read.err()].into_iter().flatten() {
                all.extend(rendered(&errors, bench, spec));
            }
            return all;
        }
    };
    let schema = schema();
    rendered(&check(&bench_model, &spec_model, &schema), bench, spec)
}

pub(crate) fn schema() -> Schema {
    Schema::new(
        descriptors(),
        "ledare.format_test.TestParameters",
        "ledare.format_test.TestRequirements",
        "ledare.Condition",
        types(),
        &ports(),
    )
    .expect("the tests' schema")
    // The block's source schematic's MOSFETs, which `schematic()` reads.
    .with_mosfets(["MN".to_string(), "MP".to_string()])
}

/// `text` with `old`, which it holds, replaced by `new`, once.
pub(crate) fn replaced(text: &str, old: &str, new: &str) -> String {
    assert!(text.contains(old), "{old:?} is in the text");
    text.replacen(old, new, 1)
}

fn bench_with(old: &str, new: &str) -> Vec<String> {
    diagnostics(&replaced(BENCH, old, new), SPEC)
}

fn spec_with(old: &str, new: &str) -> Vec<String> {
    diagnostics(BENCH, &replaced(SPEC, old, new))
}

// ---------------------------------------------------------------------------
// Reading.
// ---------------------------------------------------------------------------

#[test]
fn the_bench_and_the_spec_read_and_check() {
    assert_eq!(diagnostics(BENCH, SPEC), Vec::<String>::new());
}

#[test]
fn a_bench_reads_into_its_model_with_its_places() {
    let bench = read_bench(BENCH).expect("the bench reads");
    let names: Vec<&str> = bench.fixtures.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["buffer", "biased"]);
    let buffer = &bench.fixtures[0];
    // A fixture is placed at the name that binds it.
    assert_eq!((buffer.place.line, buffer.place.column), (1, 1));
    assert_eq!(buffer.wires.len(), 2);
    assert_eq!(buffer.labels.len(), 6);
    assert_eq!((buffer.elements[0].at.x, buffer.elements[0].at.y), (16, 10));
    let elements: Vec<&str> = buffer.elements.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(elements, ["DUT", "VDD", "VIN", "CL"]);
    let Some(element::Kind::VoltageSource(vin)) = &buffer.elements[2].kind else {
        panic!("VIN is a voltage source");
    };
    assert_eq!(vin.dc.text, "condition().vdd / 2");
    assert_eq!(vin.ac.text, "q(\"1 V\")");
    assert_eq!((vin.dc.place.line, vin.dc.place.column), (6, 24));
    assert_eq!(bench.fixtures[1].elements[3].name, "RL");
    assert_eq!(bench.fixtures[1].parameters[0].dimension, "V");
    let swing = &bench.measurements[3];
    assert_eq!(swing.r#type.name, "amplifier_swing");
    assert_eq!(swing.fixture.fixture.name, "biased");
    assert_eq!(
        swing.fixture.parameters[0].value.text,
        "condition().vdd / 2"
    );
    assert_eq!(swing.at.corner.name, "tt");
    assert_eq!(
        (swing.at.temperature, swing.at.supply),
        (Some(27.0), Some(1.0))
    );
    let levels = &bench.measurements[2];
    let Some(argument::Value::References(currents)) = &levels.arguments[1].value else {
        panic!("currents is a list of names");
    };
    let currents: Vec<&str> = currents.names.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(currents, ["VDD", "VIN"]);
}

#[test]
fn a_spec_reads_into_its_model() {
    let spec = read_spec(SPEC).expect("the spec reads");
    assert_eq!(spec.dc_states[0].name, "buffer");
    assert!(spec.dc_states[0].typical);
    assert_eq!(spec.no_activity.why, "biased at DC");
    let response = &spec.tests[0];
    assert_eq!(response.conditions.len(), 4);
    assert_eq!(response.measures[0].instance.name, "response");
    let Some(expectation::Limit::Between(range)) = &response.expectations[1].limit else {
        panic!("phase_margin is between two bounds");
    };
    assert_eq!(range.high.text, "q(\"180 deg\")");
    let offset = &spec.tests[1];
    assert!(matches!(
        offset.measures[0].population,
        Some(measure::Population::MonteCarlo(ref samples)) if samples.samples == 30
    ));
    // An expression over several lines keeps its text, which reads as it
    // does in its file's parentheses.
    let Some(expectation::Limit::AtMost(limit)) = &offset.expectations[1].limit else {
        panic!("threshold is at most a limit");
    };
    assert!(limit.text.contains('\n'));
}

#[test]
fn a_bench_binds_its_fixtures_and_then_calls_bench() {
    let shape = "a bench file binds its formulas, each as name = <expression>, then its fixtures, each as follower = fixture(...), and then calls bench(...): it has no other statement";
    assert_eq!(
        diagnostics("x += 1\nbench(measurements = {})\n", SPEC),
        [format!("bench:1:1: {shape}")]
    );
    // A binding of anything but a fixture is a formula, of an expression.
    assert_eq!(
        read_bench("x = vsource(1)\nbench(measurements = {})\n")
            .err()
            .map(|errors| rendered(&errors, "x = vsource(1)\n", "")),
        Some(vec![
            "bench:1:5: no function is named vsource: the functions are abs, amplitude_db, amplitude_ratio, exp, ln, log10, max, min, power_db, power_ratio, sqrt".to_string()
        ])
    );
    assert_eq!(
        diagnostics("", SPEC),
        [
            "bench:1:1: a bench file binds its formulas and its fixtures and then calls bench(...), which it lacks"
        ]
    );
    assert_eq!(
        diagnostics("bench(measurements = {}\n", SPEC),
        ["bench:2:1: Python syntax error: unexpected EOF while parsing"]
    );
    // Each name bound once, to a fixture, above bench(...).
    assert_eq!(
        bench_with("biased = fixture(", "buffer = fixture("),
        ["bench:23:1: buffer is bound twice: a name is bound once"]
    );
    assert_eq!(
        diagnostics(
            &format!(
                "{BENCH}\nlate = fixture(ground = net(\"vss\"), elements = {{\"DUT\": dut(at = (0, 0))}})\n"
            ),
            SPEC
        ),
        ["bench:70:1: a fixture is bound at the top of the file, above bench(...)"]
    );
    let one = "a fixture is bound to one name, as follower = fixture(...)";
    assert_eq!(
        bench_with("biased = fixture(", "biased, other = fixture("),
        [format!("bench:23:1: {one}")]
    );
    assert_eq!(
        bench_with("biased = fixture(", "biased = other = fixture("),
        [format!("bench:23:1: {one}")]
    );
    assert_eq!(
        bench_with("biased = fixture(", "Biased = fixture("),
        [
            "bench:23:1: \"Biased\" is no name of a fixture: a name is a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
        ]
    );
    // A formula is bound above the fixtures.
    assert_eq!(
        bench_with("biased = fixture(", "biased = vsource("),
        [
            "bench:23:1: biased is a formula bound below a fixture: a bench binds its formulas first, then its fixtures, so bind it above buffer"
        ]
    );
    // As an earlier version of the format wrote them, in bench(...).
    assert_eq!(
        bench_with(
            "bench(\n    measurements",
            "bench(\n    fixtures = {},\n    measurements"
        ),
        [
            "bench:47:5: fixtures are bound at the top of the file, each as follower = fixture(...), above bench(...)"
        ]
    );
    assert_eq!(
        diagnostics(BENCH, &format!("{SPEC}{SPEC}")),
        ["spec:52:1: a spec file has one spec(...)"]
    );
    assert_eq!(
        diagnostics(BENCH, &format!("x += 1\n{SPEC}")),
        [
            "spec:1:1: a spec file binds its formulas, each as name = <expression>, and then calls spec(...): it has no other statement"
        ]
    );
}

#[test]
fn a_comment_outside_the_file_comment_is_refused_where_it_stands() {
    let comment = "a comment: `#` lines belong at the top of a bench or spec; a note is a doc = \"...\" on the entry that it describes";
    let bench = BENCH.trim_end();
    assert_eq!(
        diagnostics(
            &format!("# A buffer's bench.\n{bench}\n# A trailing comment.\n"),
            SPEC
        ),
        [format!("bench:{}:1: {comment}", bench.lines().count() + 2)]
    );
    assert_eq!(
        bench_with(
            "ground = net(\"vss\"),",
            "ground = net(\"vss\"),  # its ground"
        ),
        [format!("bench:2:27: {comment}")]
    );
    assert_eq!(
        spec_with(
            "    tests = {\n",
            "    # Its tests.\n    tests = {  # each by its name\n"
        ),
        [
            format!("spec:5:5: {comment}"),
            format!("spec:6:16: {comment}"),
        ]
    );
    // In a string, `#` is the string's.
    assert_eq!(
        spec_with(
            "no_activity = \"biased at DC\"",
            "no_activity = \"biased at DC, # none\""
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_call_takes_its_words_arguments() {
    assert_eq!(
        bench_with(
            "ground = net(\"vss\"),",
            "ground = net(\"vss\"), earth = \"vss\","
        ),
        [
            "bench:2:26: fixture has no keyword earth: fixture's keywords are parameters, ground, elements, wires and labels"
        ]
    );
    assert_eq!(
        bench_with("    ground = net(\"vss\"),\n", ""),
        ["bench:1:10: fixture needs ground = ..."]
    );
    assert_eq!(
        bench_with(
            "vsource(condition().vdd, at = (6, 4)),",
            "vsource(condition().vdd, condition().vdd, at = (6, 4)),"
        ),
        ["bench:5:41: vsource takes one argument by position"]
    );
    assert_eq!(
        bench_with("\"CL\": capacitor(", "\"CL\": transistor("),
        [
            "bench:7:15: element CL is dut(...), vsource(...), isource(...), resistor(...), capacitor(...), inductor(...), driver(...), switch(...), vcvs(...) or vccs(...)"
        ]
    );
    assert_eq!(
        spec_with("label = \"gain\"", "label = \"gain\", label = \"gain\""),
        ["spec:10:74: label is given twice"]
    );
}

#[test]
fn measures_and_a_fixture_s_parameters_are_labelled_where_they_stand() {
    // Each is read by its bare name, so it is named bare where it stands,
    // as Stick labels a thing; a dict, the form of an earlier version, is
    // refused with what to write now.
    assert_eq!(
        spec_with(
            "[response := bench().response, levels := bench().levels]",
            "{\"response\": bench().response, \"levels\": bench().levels}"
        ),
        [
            "spec:8:24: measures are labelled where they stand, in a list, each name bare before :=: write \"response\": bench().response as response := bench().response, and the braces as brackets"
        ]
    );
    assert_eq!(
        bench_with("[level := parameter(\"V\")]", "{\"level\": \"V\"}"),
        [
            "bench:24:18: a fixture's parameters are labelled where they stand, in a list, each name bare before :=: write \"level\": \"V\" as level := parameter(\"V\"), and the braces as brackets"
        ]
    );
    assert_eq!(
        spec_with("levels := bench().levels]", "bench().levels]"),
        [
            "spec:8:55: each of measures is labelled with its name, as curve := bench().transfer_curve"
        ]
    );
    assert_eq!(
        spec_with("levels := bench().levels]", "response := bench().levels]"),
        ["spec:8:55: measures has response twice"]
    );
    assert_eq!(
        bench_with("level := parameter(\"V\")", "level := \"V\""),
        ["bench:24:28: parameter level is parameter(...)"]
    );
    assert_eq!(
        bench_with("parameter(\"V\")", "parameter(\"V\", \"A\")"),
        ["bench:24:43: parameter takes one argument by position"]
    );
}

#[test]
fn names_are_read_once_and_of_their_kinds() {
    assert_eq!(
        bench_with("\"CL\": capacitor", "\"Cl\": capacitor"),
        [
            "bench:7:9: \"Cl\" is no name of elements: a name is an element's name in the drawing: an upper-case letter, then upper-case letters and digits, as \"VDD\""
        ]
    );
    assert_eq!(
        bench_with("\"VIN\": vsource(level,", "\"VDD\": vsource(level,"),
        ["bench:29:9: elements has VDD twice"]
    );
    assert_eq!(
        spec_with("\"response\": test(", "\"test_response\": test("),
        ["spec:6:9: a test is named without test_, which its reports add: \"response\""]
    );
    // No name is reserved: a word stands before `(`, with its brackets, and
    // a bare name is one that the file binds, a word's too.
    let bench = BENCH
        .replace("level := parameter(\"V\")", "layout := parameter(\"V\")")
        .replace("vsource(level,", "vsource(layout,")
        .replace("biased, level =", "biased, layout =");
    let spec = SPEC
        .replace("offsets := monte_carlo", "mean := monte_carlo")
        .replace("sigma(offsets.offset)", "sigma(mean.offset)")
        .replace("cases := gradients", "layout := gradients")
        .replace(
            "threshold_sensitivity(cases.offset)",
            "threshold_sensitivity(layout.offset)",
        )
        .replace("levels := bench().levels", "max := bench().levels")
        .replace("levels.currents", "max.currents")
        .replace("levels.voltages", "max.voltages");
    assert_eq!(diagnostics(&bench, &spec), Vec::<String>::new());
}

#[test]
fn legacy_drawing_keyword_is_refused() {
    assert_eq!(
        bench_with(
            "    ground = net(\"vss\"),\n",
            "    drawing = \"\",\n    ground = net(\"vss\"),\n"
        ),
        [
            "bench:2:5: fixture has no keyword drawing: fixture's keywords are parameters, ground, elements, wires and labels"
        ]
    );
}

#[test]
fn values_are_of_their_shapes() {
    assert_eq!(
        bench_with("temperature = 27", "temperature = \"warm\""),
        ["bench:64:51: a temperature, in degC, is a number, as 27 or 0.9"]
    );
    assert_eq!(
        bench_with(
            "testbench(biased, level = condition().vdd / 2)",
            "testbench(biased)"
        ),
        ["bench:59:13: testbench(biased) gives no parameter: write biased alone"]
    );
    assert_eq!(
        spec_with("samples = 30", "samples = 1.5"),
        ["spec:28:66: samples is a whole number of samples, at least 2, as 50"]
    );
    assert_eq!(
        spec_with("bench().offset, samples", "offset, samples"),
        ["spec:28:40: a measurement of the bench is read by its name there, as bench().offset"]
    );
    assert_eq!(
        spec_with("bench().offset, samples", "bench(1).offset, samples"),
        [
            "spec:28:40: bench() takes no argument: a spec reads what its bench names, as bench().offset"
        ]
    );
    assert_eq!(
        spec_with(
            "conditions = corners(\"tt\", \"ss\")",
            "conditions = corners(\"tt\", \"ss\") - supplies(1.0)"
        ),
        [
            "spec:7:26: an axis of conditions is corners(...), passive_corners(...), temperatures(...), supplies(...), sweep(...), points(...) or a formula of conditions, by its name"
        ]
    );
    assert_eq!(
        diagnostics(
            BENCH,
            "spec(no_dc_state = \"none\", no_activity = \"none\", tests = {\"t\": test(expect = [])})",
        ),
        ["spec:1:78: a test expects something: expect is empty"]
    );
}

#[test]
fn a_form_of_an_earlier_version_is_refused_with_what_to_write() {
    // A fixture by a string, or called with its parameters.
    assert_eq!(
        bench_with("amplifier_offset(buffer,", "amplifier_offset(\"buffer\","),
        ["bench:48:36: a fixture is named by its name, not a string: write buffer"]
    );
    assert_eq!(
        bench_with(
            "testbench(biased, level = condition().vdd / 2)",
            "biased(level = condition().vdd / 2)"
        ),
        [
            "bench:59:13: biased(...) calls a name, which stands before no `(`: a fixture is given its parameters as testbench(biased, ...)"
        ]
    );
    assert_eq!(
        spec_with("dc_state(bench().buffer,", "dc_state(\"buffer\","),
        ["spec:2:37: a fixture is named by its name, not a string: write bench().buffer"]
    );
    assert_eq!(
        spec_with("dc_state(bench().buffer,", "dc_state(buffer,"),
        ["spec:2:37: a spec reads a fixture of its bench as bench().buffer"]
    );
    assert_eq!(
        spec_with(
            "dc_state(bench().buffer,",
            "dc_state(biased(level = q(\"1 V\")),"
        ),
        [
            "spec:2:37: biased(...) calls a name, which stands before no `(`: a fixture is given its parameters as testbench(bench().biased, ...)"
        ]
    );
    // A measurement by `bench.`, an instance's condition by condition(...).
    assert_eq!(
        spec_with("monte_carlo(bench().offset,", "monte_carlo(bench.offset,"),
        ["spec:28:40: bench is a word, which stands before `(`: write bench().offset"]
    );
    assert_eq!(
        bench_with("at = pvt(corner", "at = condition(corner"),
        [
            "bench:64:18: condition() is the condition that an expression reads: an instance's own is pvt(...), as at = pvt(corner = \"tt\", temperature = 27, supply = 1.0)"
        ]
    );
    // The names that expressions read as scopes, and pi.
    let word = "the word with its brackets";
    for (old, new, place, root, written) in [
        (
            "condition().vdd / 2, ac",
            "condition.vdd / 2, ac",
            "bench:6:24",
            "condition",
            "condition().vdd",
        ),
        (
            "capacitor(r().load,",
            "capacitor(requirements.load,",
            "bench:7:25",
            "requirements",
            "r().load",
        ),
        (
            "capacitor(r().load,",
            "capacitor(r.load,",
            "bench:7:25",
            "r",
            "r().load",
        ),
        (
            "capacitor(r().load,",
            "capacitor(parameters.load,",
            "bench:7:25",
            "parameters",
            "p().load",
        ),
    ] {
        assert_eq!(
            bench_with(old, new),
            [format!(
                "{place}: nothing is named {root} here: write {written}, {word}"
            )]
        );
    }
    assert_eq!(
        spec_with("at_most(layout().area,", "at_most(layout.area,"),
        [format!(
            "spec:41:40: nothing is named layout here: write layout().area, {word}"
        )]
    );
    assert_eq!(
        spec_with(
            "/ process().threshold_gradient",
            "/ process.threshold_gradient"
        ),
        [format!(
            "spec:36:23: nothing is named process here: write process().threshold_gradient, {word}"
        )]
    );
    assert_eq!(
        bench_with(
            "vsource(condition().vdd,",
            "vsource(condition().vdd * pi / pi,"
        ),
        [
            "bench:5:42: nothing is named pi here: write pi(), the constant, a word with its brackets",
            "bench:5:47: nothing is named pi here: write pi(), the constant, a word with its brackets",
        ]
    );
    // A word before `(` alone, with nothing in its brackets.
    assert_eq!(
        bench_with("capacitor(r().load,", "capacitor(r(),"),
        ["bench:7:25: r() is read by its fields, as r().load"]
    );
    assert_eq!(
        bench_with("capacitor(r().load,", "capacitor(r(1).load,"),
        ["bench:7:25: r() takes no argument: an expression reads its fields, as r().load"]
    );
    assert_eq!(
        bench_with("capacitor(r().load,", "capacitor(f().load,"),
        [
            "bench:7:25: an attribute or a key of anything but a name or a word: a path is a name's, as loop.phase_margin or currents[\"VDD\"], or a word's, of p(), r(), condition(), layout(), process(), pdk() and schematic()"
        ]
    );
}

#[test]
fn an_expression_converts_where_it_is_read() {
    assert_eq!(
        bench_with("condition().vdd / 2, ac", "condition().vdd >= 2, ac"),
        [
            "bench:6:24: a comparison is outside an expression of quantities: an expression holds numbers, quantities as q(\"0.95 V\"), names, `+ - * / **`, parentheses and calls of the functions"
        ]
    );
    // A unit that the registry lacks, at its place in its string.
    assert_eq!(
        bench_with("q(\"1 V\")", "q(\"1 Vx\")"),
        [
            "bench:6:55: unit \"Vx\": \"Vx\" is no unit of the registry's, nor one with a prefix: a quantity is q of a string of a number, a space and a unit, as q(\"0.95 V\")"
        ]
    );
    // A measure's map's key is a spec's expectation's, and no other name
    // of the file's has an element; a word's field is read by its key or
    // its position where it is a map or a list (below).
    assert_eq!(
        bench_with("vsource(level,", "vsource(level[\"x\"],"),
        [
            "bench:29:24: a subscript is outside an expression of quantities: an expression holds numbers, quantities as q(\"0.95 V\"), names, `+ - * / **`, parentheses and calls of the functions"
        ]
    );
    assert_eq!(
        bench_with("capacitor(r().load,", "capacitor(r().load[\"x\"],"),
        ["bench:7:25: r().load is a quantity, no map or list, of which no element is read"]
    );
    // A statistic is a spec's: a bench's expression has none.
    assert_eq!(
        bench_with(
            "vsource(condition().vdd, at = (6, 4)),",
            "vsource(sigma(condition().vdd), at = (6, 4)),"
        ),
        [
            "bench:5:24: no function is named sigma: the functions are abs, amplitude_db, amplitude_ratio, exp, ln, log10, max, min, power_db, power_ratio, sqrt"
        ]
    );
    // A statistic of an expression of its population's figures, each of
    // its sample's, is typed as any expression.
    assert_eq!(
        spec_with("3 * sigma(offsets.offset)", "3 * sigma(offsets.offset + 1)"),
        [
            "spec:32:35: can't add V (at 32:35) to 1 (at 32:52): an addition's operands are of one dimension"
        ]
    );
    // It takes one argument.
    assert_eq!(
        spec_with("3 * sigma(offsets.offset)", "3 * sigma(offsets.offset, 1)"),
        [
            "spec:32:29: sigma takes one figure of a population of Monte Carlo samples, or an expression of its figures, as sigma(offsets.offset)"
        ]
    );
}

#[test]
fn a_file_too_deep_is_refused_before_it_is_parsed() {
    let deep = format!(
        "bench(measurements = {}{{}}{})",
        "[".repeat(70),
        "]".repeat(70)
    );
    assert_eq!(
        diagnostics(&deep, SPEC),
        ["bench:1:85: a file nests at most 64 brackets"]
    );
    let long = format!(
        "bench(measurements = {{\"a\": {}}})",
        vec!["x"; 300].join(" + ")
    );
    assert_eq!(
        diagnostics(&long, SPEC),
        [
            "bench:1:1046: more than 256 operators, brackets and keywords in an expression and the brackets around it: compute a part of it apart"
        ]
    );
    let large = format!(
        "bench(measurements = {{}})\n{}",
        "\n".repeat(crate::MOST_LENGTH)
    );
    assert_eq!(
        diagnostics(&large, SPEC),
        [format!(
            "bench:1:1: a file is at most 262144 bytes long, as it is written and as the format writes it, and this is {}: a bench or a spec is a few kilobytes",
            large.len()
        )]
    );
}

#[test]
fn python_s_own_words_are_no_names() {
    use crate::names::{identifier_refusal, is_identifier, is_name};
    // Soft keywords are names; Python's own words aren't, nor what
    // normalizes to one, nor to another name.
    assert!(is_name("match") && is_name("case") && is_name("type") && is_identifier("_"));
    assert!(!is_name("if") && !is_identifier("in") && !is_identifier("None"));
    assert_eq!(
        identifier_refusal("ｉｆ").as_deref(),
        Some(
            "ｉｆ reads as if, one of Python's own words, which no name can be: name it otherwise"
        )
    );
    assert_eq!(
        identifier_refusal("ﬁx").as_deref(),
        Some("ﬁx reads as fix, another name: write fix")
    );
    assert_eq!(
        identifier_refusal("class").as_deref(),
        Some("class is one of Python's own words, which no name can be: name it otherwise")
    );
    assert_eq!(
        identifier_refusal("123").as_deref(),
        Some("\"123\" is no name that a file can write: a name is an identifier, as follower")
    );
    assert_eq!(
        identifier_refusal("((")
            .as_deref()
            .map(|why| why.starts_with("\"((\" is no name")),
        Some(true)
    );
    // Each kind of name, as written, or as Ruff normalizes an identifier:
    // a fixture's binding, a measurement, a fixture's parameter, a type, a
    // fixture's reference, a type's parameter, a fixture's parameter given,
    // a name of an expression's; a test, a measure, a DC state, what a
    // spec reads of its bench and a field of a result.
    let own = |diagnostics: Vec<String>| {
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].contains("one of Python's own words"),
            "{diagnostics:?}"
        );
        diagnostics[0].clone()
    };
    for (old, new) in [
        ("buffer = fixture(", "ｉｆ = fixture("),
        ("\"offset\": amplifier_offset", "\"in\": amplifier_offset"),
        (
            "level := parameter(\"V\")",
            "ｃｌａｓｓ := parameter(\"V\")",
        ),
        ("amplifier_offset(buffer", "ｃｌａｓｓ(buffer"),
        ("amplifier_offset(buffer", "amplifier_offset(ｉｆ"),
        ("inp = net(\"inp\")", "ｉｎ = \"inp\""),
        ("biased, level =", "biased, ｉｎ ="),
        ("vsource(level,", "vsource(ｉｆ,"),
    ] {
        own(bench_with(old, new));
    }
    for (old, new) in [
        ("\"response\": test(", "\"if\": test("),
        ("offsets := monte_carlo", "ｆｏｒ := monte_carlo"),
        ("\"buffer\": dc_state", "\"while\": dc_state"),
        ("bench().offset", "bench().ｉｆ"),
        ("response.dc_gain", "response.ｉｆ"),
    ] {
        own(spec_with(old, new));
    }
    // A fixture bound to a soft keyword, and a measure so named, read and
    // check.
    let bench = BENCH
        .replace("level := parameter(\"V\")", "type := parameter(\"V\")")
        .replace("vsource(level,", "vsource(type,")
        .replace("biased, level =", "biased, type =");
    let spec = SPEC
        .replace("offsets := monte_carlo", "match := monte_carlo")
        .replace("sigma(offsets.offset)", "sigma(match.offset)");
    assert_eq!(diagnostics(&bench, &spec), Vec::<String>::new());
}

#[test]
fn a_model_s_names_are_held_to_python_s_words_too() {
    // As a GUI edits the proto: each name that the printer writes bare, or
    // as a key, that no file can write.
    let mut bench = read_bench(BENCH).expect("the bench reads");
    bench.fixtures[1].parameters[0].name = "if".to_string();
    bench.measurements[0].name = "in".to_string();
    bench.measurements[0].r#type.get_or_insert_default().name = "class".to_string();
    bench.measurements[0]
        .fixture
        .get_or_insert_default()
        .fixture
        .get_or_insert_default()
        .name = "ｉｆ".to_string();
    bench.measurements[0].arguments[0].name = "for".to_string();
    bench.measurements[3]
        .fixture
        .get_or_insert_default()
        .parameters[0]
        .name = "while".to_string();
    let mut spec = read_spec(SPEC).expect("the spec reads");
    spec.tests[0].name = "if".to_string();
    spec.tests[1].measures[0]
        .instance
        .get_or_insert_default()
        .name = "None".to_string();
    spec.dc_states[0]
        .fixture
        .get_or_insert_default()
        .fixture
        .get_or_insert_default()
        .name = "ｃｌａｓｓ".to_string();
    let own = |diagnostics: Vec<Diagnostic>| {
        diagnostics
            .iter()
            .filter(|d| d.message.contains("one of Python's own words"))
            .count()
    };
    assert_eq!(own(crate::structure::bench(&bench)), 6);
    assert_eq!(own(crate::structure::spec(&spec)), 3);
}

// ---------------------------------------------------------------------------
// Checking.
// ---------------------------------------------------------------------------

#[test]
fn every_value_is_of_its_dimension() {
    assert_eq!(
        bench_with("capacitor(r().load,", "capacitor(r().min_gain,"),
        ["bench:7:25: CL's capacitance is of dimension F, and this is in V/V"]
    );
    assert_eq!(
        bench_with("resistor(q(\"10 kohm\"),", "resistor(q(\"10 kA\"),"),
        ["bench:30:24: RL's resistance is of dimension ohm, and this is in kA"]
    );
    assert_eq!(
        bench_with("ac = q(\"1 V\")", "ac = q(\"1 A\")"),
        [
            "bench:6:50: VIN's AC magnitude, of a voltage source, is of dimension V, and this is in A"
        ]
    );
    assert_eq!(
        bench_with(
            "stop = q(\"1 GHz\")",
            "stop = q(\"1 GHz\") * condition().vdd"
        ),
        ["bench:54:20: stop is of dimension Hz, and this is in GHz*V"]
    );
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = q(\"10 Hz\")"),
        ["bench:55:26: per_decade is a number, and this is in Hz"]
    );
    assert_eq!(
        bench_with("level = condition().vdd / 2", "level = p().bias_current"),
        ["bench:59:39: biased's parameter level is of dimension V, and this is in A"]
    );
    // The evaluator's own errors name each operand's place in the file.
    assert_eq!(
        bench_with(
            "vsource(condition().vdd,",
            "vsource(condition().vdd + r().load,"
        ),
        [
            "bench:5:24: can't add V (at 5:24) to F (at 5:42): an addition's operands are of one dimension"
        ]
    );
}

/// The buffer's VIN driven by a pulse, as the power switch's gate is: from
/// 0 V to the supply, each time in s.
const PULSED: &str = r#"ac = q("1 V"), transient = pulse(q("0 V"), condition().vdd, delay = q("1e-9 s"), rise = q("100e-12 s"), fall = q("100e-12 s"), width = q("9.9e-9 s"), period = q("42e-9 s")),"#;

fn pulsed_with(old: &str, new: &str) -> Vec<String> {
    diagnostics(
        &replaced(&replaced(BENCH, "ac = q(\"1 V\"),", PULSED), old, new),
        SPEC,
    )
}

/// The buffer's activity, its transient's most step stated.
const BOUNDED: &str = r#"activities = {"run": activity(bench().buffer, stop = q("2 us"), step = q("1 ns"), max_step = q("1 ns"), period = q("1 us"))},"#;

#[test]
fn an_activitys_most_step_is_a_time_where_it_states_one() {
    let spec = replaced(SPEC, "no_activity = \"biased at DC\",", BOUNDED);
    assert_eq!(diagnostics(BENCH, &spec), Vec::<String>::new());
    let model = read_spec(&spec).expect("it reads");
    assert_eq!(model.activities[0].max_step.text, "q(\"1 ns\")");
    // Left out, the transient states none.
    let unbounded = replaced(&spec, "max_step = q(\"1 ns\"), ", "");
    assert_eq!(diagnostics(BENCH, &unbounded), Vec::<String>::new());
    assert!(
        read_spec(&unbounded).expect("it reads").activities[0]
            .max_step
            .as_option()
            .is_none()
    );
    let refused = diagnostics(
        BENCH,
        &replaced(&spec, "max_step = q(\"1 ns\")", "max_step = q(\"1 V\")"),
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].ends_with("an activity's most step is of dimension s, and this is in V"),
        "{refused:?}"
    );
}

#[test]
fn a_sources_transient_is_a_pulse_of_its_levels_and_times() {
    assert_eq!(pulsed_with("", ""), Vec::<String>::new());
    let bench = read_bench(&replaced(BENCH, "ac = q(\"1 V\"),", PULSED)).expect("it reads");
    let Some(element::Kind::VoltageSource(vin)) = &bench.fixtures[0].elements[2].kind else {
        panic!("VIN is a voltage source");
    };
    let Some(source::Transient::Pulse(pulse)) = &vin.transient else {
        panic!("VIN's transient is a pulse");
    };
    assert_eq!(
        [
            &pulse.initial.text,
            &pulse.pulsed.text,
            &pulse.delay.text,
            &pulse.period.text
        ],
        [
            "q(\"0 V\")",
            "condition().vdd",
            "q(\"1e-9 s\")",
            "q(\"42e-9 s\")"
        ]
    );
    // Its levels are of its source's dimension, and its times of s.
    assert_eq!(
        pulsed_with("condition().vdd, delay", "r().load, delay"),
        [
            "bench:6:88: VIN's pulse's pulsed level, of a voltage source, is of dimension V, and this is in F"
        ]
    );
    assert_eq!(
        pulsed_with("width = q(\"9.9e-9 s\")", "width = q(\"9.9e-9 V\")"),
        ["bench:6:180: VIN's pulse's width, a time, is of dimension s, and this is in V"]
    );
    // Every time is written, and nothing else.
    assert_eq!(
        pulsed_with(", period = q(\"42e-9 s\")", ""),
        ["bench:6:72: pulse needs period = ..."]
    );
    assert_eq!(
        pulsed_with("q(\"0 V\"), condition().vdd,", "q(\"0 V\"),"),
        ["bench:6:72: pulse takes 2 arguments by position, not 1"]
    );
    assert_eq!(
        pulsed_with("transient = pulse(", "transient = sine("),
        ["bench:6:72: a source's transient is pulse(...) or piecewise_linear(...)"]
    );
}

/// The buffer's VIN driven by a piecewise linear waveform, as a
/// comparator's inputs are: at 0 V until 1 ns, then up to the supply in
/// 100 ps, each time in s.
const STEPPED: &str = r#"ac = q("1 V"), transient = piecewise_linear([(q("0 s"), q("0 V")), (q("1e-9 s"), q("0 V")), (q("1.1e-9 s"), condition().vdd)]),"#;

fn stepped_with(old: &str, new: &str) -> Vec<String> {
    diagnostics(
        &replaced(&replaced(BENCH, "ac = q(\"1 V\"),", STEPPED), old, new),
        SPEC,
    )
}

#[test]
fn a_sources_transient_is_a_piecewise_linear_waveform_of_its_points() {
    assert_eq!(stepped_with("", ""), Vec::<String>::new());
    let bench = read_bench(&replaced(BENCH, "ac = q(\"1 V\"),", STEPPED)).expect("it reads");
    let Some(element::Kind::VoltageSource(vin)) = &bench.fixtures[0].elements[2].kind else {
        panic!("VIN is a voltage source");
    };
    let Some(source::Transient::PiecewiseLinear(waveform)) = &vin.transient else {
        panic!("VIN's transient is a piecewise linear waveform");
    };
    let points: Vec<(&str, &str)> = waveform
        .points
        .iter()
        .map(|point| (point.time.text.as_str(), point.value.text.as_str()))
        .collect();
    assert_eq!(
        points,
        [
            ("q(\"0 s\")", "q(\"0 V\")"),
            ("q(\"1e-9 s\")", "q(\"0 V\")"),
            ("q(\"1.1e-9 s\")", "condition().vdd"),
        ]
    );
    // Its values are of its source's dimension, and its times of s.
    assert_eq!(
        stepped_with("(q(\"1e-9 s\"), q(\"0 V\"))", "(q(\"1e-9 V\"), q(\"0 V\"))"),
        [
            "bench:6:113: VIN's piecewise linear waveform's time of point 1, a time, is of dimension s, and this is in V"
        ]
    );
    assert_eq!(
        stepped_with("condition().vdd)]", "r().load)]"),
        [
            "bench:6:153: VIN's piecewise linear waveform's value of point 2, of a voltage source, is of dimension V, and this is in F"
        ]
    );
    // A list of one pair or more, each in parentheses.
    assert_eq!(
        stepped_with(
            "piecewise_linear([(q(\"0 s\"), q(\"0 V\")), ",
            "piecewise_linear([q(\"0 s\"), "
        ),
        [
            "bench:6:90: each of a piecewise linear waveform's points is a (time, value) pair: its points are a list of (time, value) pairs, as [(q(\"0 s\"), q(\"0 V\")), (q(\"1 ns\"), q(\"1 V\"))]"
        ]
    );
    assert_eq!(
        stepped_with(
            ", (q(\"1.1e-9 s\"), condition().vdd)",
            ", (q(\"1.1e-9 s\"), condition().vdd, q(\"1 V\"))"
        ),
        [
            "bench:6:137: each of a piecewise linear waveform's points is a (time, value) pair: its points are a list of (time, value) pairs, as [(q(\"0 s\"), q(\"0 V\")), (q(\"1 ns\"), q(\"1 V\"))]"
        ]
    );
    assert_eq!(
        stepped_with(
            "piecewise_linear([(q(\"0 s\"), q(\"0 V\")), (q(\"1e-9 s\"), q(\"0 V\")), (q(\"1.1e-9 s\"), condition().vdd)])",
            "piecewise_linear([])"
        ),
        [
            "bench:6:89: a piecewise linear waveform has a point at least: its points are a list of (time, value) pairs, as [(q(\"0 s\"), q(\"0 V\")), (q(\"1 ns\"), q(\"1 V\"))]"
        ]
    );
    assert_eq!(
        stepped_with(
            "piecewise_linear([(q(\"0 s\"), q(\"0 V\")), (q(\"1e-9 s\"), q(\"0 V\")), (q(\"1.1e-9 s\"), condition().vdd)])",
            "piecewise_linear(q(\"0 V\"))"
        ),
        [
            "bench:6:89: a piecewise linear waveform's points are a list of (time, value) pairs, as [(q(\"0 s\"), q(\"0 V\")), (q(\"1 ns\"), q(\"1 V\"))]"
        ]
    );
}

#[test]
fn a_bench_and_a_formula_read_an_element_of_a_list_of_the_blocks() {
    // An element of a list of quantities of the block's parameters or
    // requirements, by its position, from the end where it is negative, or
    // of a map of them by its key, as a spec's expectation reads one, in a
    // bench's values and a spec's formulas alike.
    let level = "vsource(condition().vdd / 2,";
    for read in [
        "p().steps[0]",
        "p().steps[-1]",
        "p().steps[2] / 2",
        "p().levels[\"low\"]",
        "p().lengths[0] * q(\"1 V/m\")",
    ] {
        assert_eq!(
            bench_with(level, &format!("vsource({read},")),
            Vec::<String>::new(),
            "{read}"
        );
    }
    let spec = SPEC
        .replace("spec(\n", "last = p().steps[-1]\n\nspec(\n")
        .replace(
            "condition().vdd / 2, absolute = r().max_offset",
            "condition().vdd / 2 + last, absolute = r().max_offset",
        );
    assert_eq!(diagnostics(BENCH, &spec), Vec::<String>::new());
    // One element, a list's by an integer and a map's by a string: the
    // collection whole or a range of a list is several, which only an
    // expectation's value of several reads, and a list has no keys, a map
    // no positions, nor their elements fields or elements.
    for (read, error) in [
        (
            "p().steps",
            "bench:6:24: p().steps is a list of quantities, of which an expression reads one, as p().steps[0]",
        ),
        (
            "p().steps[1:]",
            "bench:6:24: p().steps is a list of quantities, of which an expression reads one, as p().steps[0]",
        ),
        (
            "p().steps[\"a\"]",
            "bench:6:24: p().steps is a list, which is read by its position, an integer, as p().steps[0], not by a key",
        ),
        (
            "p().steps[0.5]",
            "bench:6:34: a map is read by its key, a string, as currents[\"VDD\"], and a list by its position, an integer, as error[0], or by a range of them, as cycles[1:]",
        ),
        (
            "p().steps[0][1]",
            "bench:6:24: p().steps is a list of quantities, each element a quantity, no map or list, of which no element is read",
        ),
        (
            "p().levels",
            "bench:6:24: p().levels is a map of quantities, of which an expression reads one, as p().levels[\"VDD\"]",
        ),
        (
            "p().levels[0]",
            "bench:6:24: p().levels is a map, which is read by its key, a string, as p().levels[\"VDD\"], and has no order of its own to read a position or a range of",
        ),
        (
            "p().lengths[0].nm * q(\"1 V\")",
            "bench:6:24: p().lengths[0] is a length, which an expression reads whole, as a quantity of length",
        ),
        (
            "p().lengths * q(\"1 V/m\")",
            "bench:6:24: p().lengths is a list of lengths, of which an expression reads one, as p().lengths[0]",
        ),
        (
            "p().sizes[0]",
            "bench:6:24: p().sizes is a message, whose fields an expression reads by name, not by a key or a position: its fields are width",
        ),
    ] {
        assert_eq!(
            bench_with(level, &format!("vsource({read},")),
            [error],
            "{read}"
        );
    }
}

#[test]
fn every_name_exists_and_reads_a_figure() {
    assert_eq!(
        bench_with("r().load", "r().load_capacitance"),
        [
            "bench:7:25: r() has no field load_capacitance: its fields are load, min_gain, min_phase_margin, max_offset, max_area, anything, sample_times, windows, codes, fractions, min_gain_db and max_power"
        ]
    );
    assert_eq!(
        bench_with("r().load", "r().anything"),
        [
            "bench:7:25: r().anything is of dimension any, which no check can type: an expression reads a figure of a stated dimension"
        ]
    );
    assert_eq!(
        bench_with("r().load", "p().sizes"),
        [
            "bench:7:25: p().sizes is a message, which an expression reads a figure of: its fields are width"
        ]
    );
    assert_eq!(
        bench_with("r().load", "p().steps"),
        [
            "bench:7:25: p().steps is a list of quantities, of which an expression reads one, as p().steps[0]"
        ]
    );
    assert_eq!(
        bench_with("vsource(condition().vdd,", "vsource(condition().corner,"),
        ["bench:5:24: condition().corner is a string, which an expression can't read"]
    );
    assert_eq!(
        bench_with("vsource(level,", "vsource(levels,"),
        [
            "bench:29:24: nothing is named levels here: an expression reads the fields of p(), r(), condition() and schematic(), as p().bias_current, and the names of the fixture's parameters, level"
        ]
    );
    // A nested message's figure, the framework's condition().supply_scale.
    assert_eq!(
        bench_with(
            "vsource(level,",
            "vsource(level * p().sizes.width / p().sizes.width * condition().supply_scale,"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        bench_with("vsource(condition().vdd,", "vsource(layout().area,"),
        [
            "bench:5:24: a spec's expectations alone read layout(): a bench measures what is simulated"
        ]
    );
}

#[test]
fn a_fixture_resolves_its_elements_connections_and_ground() {
    assert_eq!(
        bench_with(
            "wire(net(\"out\"), [port(\"DUT.out\"), term(\"CL.a\")]),",
            "wire(net(\"out\"), [port(\"DUT.out\"), term(\"C2.a\")]),",
        ),
        [
            "bench:7:9: connection `a` of `CL` is on no net: connect it with a wire, a label, or a port flag",
            "bench:11:9: wire for net `out` names `C2.a`, but `C2` is no part of the module",
        ]
    );
    assert_eq!(
        bench_with(
            "        \"DUT\": dut(at = (16, 10)),",
            "        \"DUT\": dut(at = (16, 10)),\n        \"DUT2\": dut(at = (16, 20)),",
        ),
        [
            "bench:5:9: a fixture places the block under test once",
            "bench:5:9: connection `inp` of `DUT2` is on no net: connect it with a wire, a label, or a port flag",
            "bench:5:9: connection `out` of `DUT2` is on no net: connect it with a wire, a label, or a port flag",
            "bench:5:9: connection `vdd` of `DUT2` is on no net: connect it with a wire, a label, or a port flag",
            "bench:5:9: connection `vss` of `DUT2` is on no net: connect it with a wire, a label, or a port flag",
        ]
    );
    assert_eq!(
        bench_with("        label(net(\"vss\"), at = port(\"DUT.vss\")),\n", ""),
        [
            "bench:4:9: connection `vss` of `DUT` is on no net: connect it with a wire, a label, or a port flag"
        ]
    );
    assert_eq!(
        bench_with(
            "        label(net(\"vss\"), at = port(\"DUT.vss\")),",
            "        label(net(\"vss\"), at = port(\"DUT.vss\")),\n        label(net(\"ibias\"), at = port(\"DUT.ibias\")),",
        ),
        [
            "bench:19:9: label for net `ibias` names `DUT.ibias`, but `DUT` has no connection `ibias` (its connections are `inp`, `out`, `vdd`, `vss`)"
        ]
    );
    assert_eq!(
        bench_with("ground = net(\"vss\")", "ground = net(\"gnd\")"),
        [
            "bench:2:14: fixture buffer has no net gnd: ground is one of its nets, inp, out, vdd and vss"
        ]
    );
}

#[test]
fn every_role_is_bound_to_its_kind_in_the_fixture() {
    assert_eq!(
        bench_with("inp = net(\"inp\")", "inp = net(\"VIN\")"),
        [
            "bench:48:50: VIN is a voltage source of buffer, where inp binds a net of the fixture: its nets are inp, out, vdd and vss"
        ]
    );
    // Another kind than the role's, and a bare name, are refused before what
    // they name is asked.
    assert_eq!(
        bench_with("inp = net(\"inp\")", "inp = source(\"VIN\")"),
        ["bench:48:50: inp takes a net, and `source(\"VIN\")` is a source"]
    );
    assert_eq!(
        bench_with("inp = net(\"inp\")", "inp = \"inp\""),
        ["bench:48:50: inp takes a net, not a string: write `net(\"inp\")`"]
    );
    assert_eq!(
        bench_with(
            "source = source(\"VIN\"),\n            start",
            "source = source(\"out\"),\n            start"
        ),
        [
            "bench:52:22: out is a net of buffer, where source binds a voltage source of the fixture: of its elements, VDD and VIN are"
        ]
    );
    assert_eq!(
        bench_with(
            "currents = [source(\"VDD\"), source(\"VIN\")]",
            "currents = [source(\"VDD\"), source(\"VDD\")]"
        ),
        ["bench:57:95: currents binds VDD twice"]
    );
    assert_eq!(
        bench_with(
            "inp = net(\"inp\"), held = net(\"out\")",
            "inp = net(\"inp\")"
        ),
        ["bench:48:9: amplifier_offset needs held, a net of the fixture: give held = ..."]
    );
    assert_eq!(
        bench_with("inp = net(\"inp\")", "inp = [net(\"inp\")]"),
        ["bench:48:50: inp is a role, which binds a net of the fixture: write inp = net(\"out\")"]
    );
    assert_eq!(
        bench_with(
            "currents = [source(\"VDD\"), source(\"VIN\")]",
            "currents = source(\"VDD\")"
        ),
        [
            "bench:57:79: currents is a role, which binds a voltage source of the fixture: write currents = [source(\"VDD\")]"
        ]
    );
    assert_eq!(
        bench_with("            span = q(\"0.1 V\"),\n", ""),
        ["bench:58:9: amplifier_swing needs span, a quantity of dimension V: give span = ..."]
    );
    assert_eq!(
        bench_with("start = q(\"1 Hz\")", "start = \"1 Hz\""),
        [
            "bench:53:21: start is a quantity of dimension Hz: write it as an expression, as q(\"1 Hz\")"
        ]
    );
    assert_eq!(
        bench_with("amplifier_offset(buffer", "amplifier_offset(buffers"),
        ["bench:48:36: the bench has no fixture buffers: its fixtures are biased and buffer"]
    );
    assert_eq!(
        bench_with(
            "testbench(biased, level = condition().vdd / 2)",
            "testbench(biased, level = condition().vdd / 2, depth = q(\"1 m\"))"
        ),
        ["bench:59:60: fixture biased has no parameter depth: it takes level"]
    );
    assert_eq!(
        bench_with("supply = 1.0", "supply = -1.0"),
        ["bench:64:18: a supply is a fraction of the nominal one, above 0, not -1"]
    );
}

#[test]
fn a_bench_gives_a_level_for_a_linear_value_and_no_value_in_db() {
    // A level stands for a value of its linear unit, a type's parameter's,
    // a fixture's parameter's or an element's, converted as a comparison
    // converts it; a value in dB stands for none, as dB converts to no
    // linear unit.
    for (written, given) in [
        (
            "            span = q(\"0.1 V\"),\n",
            "            span = q(\"-20 dBV\"),\n",
        ),
        (
            "testbench(biased, level = condition().vdd / 2)",
            "testbench(biased, level = q(\"-6 dBV\"))",
        ),
    ] {
        assert_eq!(bench_with(written, given), Vec::<String>::new(), "{given}");
    }
    assert_eq!(
        bench_with(
            "            span = q(\"0.1 V\"),\n",
            "            span = q(\"20 dB\"),\n"
        ),
        ["bench:62:20: span is of dimension V, and this is in dB"]
    );
    assert_eq!(
        bench_with(
            "testbench(biased, level = condition().vdd / 2)",
            "testbench(biased, level = q(\"6 dB\"))"
        ),
        ["bench:59:39: biased's parameter level is of dimension V, and this is in dB"]
    );
}

#[test]
fn every_name_that_a_spec_reads_exists_in_its_bench() {
    assert_eq!(
        spec_with("bench().response,", "bench().responses,"),
        [
            "spec:8:45: the bench has no measurement responses: its measurements are levels, offset, response, settling and swing"
        ]
    );
    assert_eq!(
        spec_with("response.dc_gain", "response.gain"),
        [
            "spec:10:26: response has no field gain: its fields are dc_gain, unity_gain_frequency and phase_margin"
        ]
    );
    assert_eq!(
        spec_with("levels.currents[\"VDD\"]", "levels.currents[\"VSS\"]"),
        ["spec:18:21: levels.currents has no \"VSS\": its instance reads currents of VDD and VIN"]
    );
    assert_eq!(
        spec_with("levels.voltages[\"out\"]", "levels.voltages.out"),
        [
            "spec:23:24: levels.voltages is a map of quantities, of which an expression reads one, as levels.voltages[\"out\"], or, as an expectation's value, every one, each(levels.voltages) or worst(levels.voltages)"
        ]
    );
    assert_eq!(
        spec_with("at_least(response.dc_gain", "at_least(levels.dc_gain"),
        ["spec:10:26: levels has no field dc_gain: its fields are voltages and currents"]
    );
    assert_eq!(
        spec_with("at_least(response.dc_gain", "at_least(swing.dc_gain"),
        [
            "spec:10:26: nothing is named swing here: an expression reads the fields of p(), r(), condition(), schematic(), layout(), process() and pdk(), as p().bias_current, and the names of the test's measures, levels and response"
        ]
    );
}

#[test]
fn a_statistic_reads_a_population_of_its_kind() {
    assert_eq!(
        spec_with("3 * sigma(offsets.offset)", "3 * sigma(cases.offset)"),
        [
            "spec:32:35: sigma reads a population of Monte Carlo samples, and cases is a population of gradients' cases: measure monte_carlo(bench().offset, samples = 50)"
        ]
    );
    assert_eq!(
        spec_with(
            "threshold_sensitivity(cases.offset)",
            "threshold_sensitivity(offsets.offset)"
        ),
        [
            "spec:34:43: threshold_sensitivity reads a population of gradients' cases, and offsets is a population of Monte Carlo samples: measure gradients(bench().offset)"
        ]
    );
    assert_eq!(
        spec_with("3 * sigma(offsets.offset)", "3 * offsets.offset"),
        [
            "spec:32:29: offsets is a population of Monte Carlo samples: an expression reads a statistic of its figures, as sigma(offsets.offset)"
        ]
    );
    // A sensitivity's unit is its figure's over its gradient's.
    assert_eq!(
        spec_with(
            "r().max_offset\n                    / process().threshold_gradient",
            "r().max_offset"
        ),
        [
            "spec:35:21: threshold's value is in V/(V/m) and its limit in V, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
}

#[test]
fn an_expectations_value_and_limit_share_a_dimension() {
    assert_eq!(
        spec_with(
            "at_least(response.dc_gain, r().min_gain",
            "at_least(response.dc_gain, r().min_phase_margin"
        ),
        [
            "spec:10:44: gain's value is in V/V and its limit in rad, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    assert_eq!(
        spec_with("q(\"180 deg\")", "q(\"180 Hz\")"),
        [
            "spec:14:21: phase_margin's value is in deg and its upper bound in Hz, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    assert_eq!(
        spec_with("0.2,", "q(\"0.2 A\"),"),
        [
            "spec:20:32: current: a relative tolerance is a fraction of its target's magnitude, a number, not a value in A"
        ]
    );
    assert_eq!(
        spec_with(
            "condition().vdd / 2, absolute = r().max_offset",
            "condition().vdd / 2, absolute = r().max_area"
        ),
        ["spec:23:80: level's tolerance is a difference of its target's, in V, and this is in m^2"]
    );
    // A level's tolerance is a difference of levels: dB of a dBm figure.
    assert_eq!(
        spec_with(
            "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset",
            "within(q(\"1 dBm\"), q(\"2 dBm\"), factor = q(\"1 dB\")"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_limits_units_are_held_as_the_run_holds_them_where_they_are_known() {
    // A tolerance is in a unit of its target's differences of its kind,
    // which converts into it, as the expectation core holds it
    // (ledare/spec/bounds.rs): of a gain in V/V, held about 0 V/V, a ratio
    // and not a tolerance in dB, and about 1 V, any unit of V's.
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset";
    assert_eq!(
        spec_with(
            level,
            "within(response.dc_gain, q(\"0 V/V\"), absolute = q(\"0.05 dB\")"
        ),
        [
            "spec:23:65: level: a tolerance in dB bounds a ratio, a factor about a target in dB or a level, not an absolute band about a target in V/V: hold the value and its target in dB, not the tolerance in V/V"
        ]
    );
    assert_eq!(
        spec_with(
            level,
            "within(levels.voltages[\"out\"], q(\"1 V\"), absolute = q(\"10 mV\")"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        spec_with(
            level,
            "within(levels.voltages[\"out\"], q(\"1 V\"), absolute = q(\"10 mA\")"
        ),
        [
            "spec:23:69: level: an absolute tolerance about a target in V is in a unit of its differences, as V, not in mA"
        ]
    );
    // A gain in dB held about a target in dB, by a factor in dB; a gain in
    // V/V about one in dB shares no comparison with it.
    assert_eq!(
        spec_with(
            level,
            "within(amplitude_db(response.dc_gain), q(\"0 dB\"), factor = q(\"0.05 dB\")"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        spec_with(
            level,
            "within(response.dc_gain, q(\"0 dB\"), factor = q(\"0.05 dB\")"
        ),
        [
            "spec:23:42: level's value is in V/V and its target in dB, two dimensions: a value in dB and a linear value aren't compared: amplitude_db(x) or power_db(x) states a ratio in dB, and amplitude_ratio(g) or power_ratio(g) a value in dB as a ratio, of amplitudes or of powers"
        ]
    );
    // A target in dB takes a factor alone, and one in degC an absolute
    // band alone.
    assert_eq!(
        spec_with(
            level,
            "within(amplitude_db(response.dc_gain), q(\"0 dB\"), absolute = q(\"0.05 dB\")"
        ),
        [
            "spec:23:56: level: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute"
        ]
    );
    assert_eq!(
        spec_with(level, "within(q(\"30 degC\"), q(\"27 degC\"), factor = 1.1"),
        [
            "spec:23:38: level: a band about a target in degC is absolute, with a tolerance in K, absolute = q(\"1 K\"), not factor, as a ratio of temperatures in degC depends on where their zero is"
        ]
    );
    // A unit that `to` states is the run's too, and a tolerance converts
    // into it.
    for target in ["mV", "V"] {
        assert_eq!(
            spec_with(
                level,
                &format!(
                    "within(levels.voltages[\"out\"], to(condition().vdd / 2, \"{target}\"), absolute = q(\"10 mV\")"
                )
            ),
            Vec::<String>::new()
        );
    }
    // A formula keeps the unit that its expression has in place, as the
    // runner evaluates it there.
    let with_formula = |formula: &str, tolerance: &str| {
        let spec = replaced(
            SPEC,
            "spec(\n",
            &format!("reference = {formula}\n\nspec(\n"),
        );
        diagnostics(
            BENCH,
            &replaced(
                &spec,
                "condition().vdd / 2, absolute = r().max_offset",
                &format!("reference, absolute = {tolerance}"),
            ),
        )
    };
    for (formula, tolerance) in [
        ("condition().vdd / 2", "q(\"10 mV\")"),
        ("condition().vdd / 2", "q(\"0.01 V\")"),
        ("r().max_offset", "q(\"10 mV\")"),
    ] {
        assert_eq!(with_formula(formula, tolerance), Vec::<String>::new());
    }
    assert_eq!(
        with_formula("condition().vdd / 2", "q(\"10 ms\")"),
        [
            "spec:25:70: level: an absolute tolerance about a target in V is in a unit of its differences, as V, not in ms"
        ]
    );
    // A range's upper bound converts into its lower bound's unit within its
    // kind, and not across kinds.
    assert_eq!(
        spec_with(
            "r().min_phase_margin,\n                    q(\"180 deg\")",
            "q(\"0.5 rad\"),\n                    q(\"180 deg\")"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        spec_with(
            "at_least(response.dc_gain, r().min_gain, label = \"gain\")",
            "between(levels.voltages[\"out\"], q(\"1 V\"), q(\"0 dBV\"), label = \"gain\")"
        ),
        [
            "spec:10:59: gain: a range's bounds are in units of one kind that convert into each other, not in V and dBV"
        ]
    );
    // A relative band about a level, or about a temperature, whose 0 is no
    // zero of the quantity.
    let current =
        "levels.currents[\"VDD\"],\n                    p().bias_current * (1 + p().tail_ratio),";
    assert_eq!(
        spec_with(
            current,
            "amplitude_db(response.dc_gain),\n                    q(\"40 dB\"),"
        ),
        [
            "spec:19:21: current: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not relative"
        ]
    );
}

#[test]
fn a_ratio_converts_to_db_and_back_where_the_spec_says_which() {
    let gain = "at_least(response.dc_gain, r().min_gain";
    // A gain in V/V held in dB, to a requirement in dB or a limit in dB; a
    // ratio of a value in dB; and a requirement in dB that composes by
    // ratio, its two readings of 0.9 each written.
    for value in [
        "at_least(amplitude_db(response.dc_gain), r().min_gain_db",
        "at_least(power_db(response.dc_gain), q(\"20 dB\")",
        "at_least(response.dc_gain, amplitude_ratio(q(\"40 dB\")) * q(\"1 V/V\")",
        "at_least(amplitude_db(response.dc_gain), amplitude_db(100)",
        "at_least(amplitude_db(response.dc_gain), r().min_gain_db / q(\"3 dB\")",
        "at_least(amplitude_db(response.dc_gain), r().min_gain_db ** 0.9",
        "at_least(amplitude_db(response.dc_gain), amplitude_db(0.9 * amplitude_ratio(r().min_gain_db))",
        "at_least(amplitude_db(response.dc_gain) * q(\"6 dB\"), r().min_gain_db",
    ] {
        assert_eq!(spec_with(gain, value), Vec::<String>::new(), "{value}");
    }
    // A value in dB takes any number as its exponent, a formula's too, as
    // its unit is dB whatever the exponent.
    let spec = replaced(SPEC, "spec(\n", "share = 0.9\n\nspec(\n");
    let spec = replaced(
        &spec,
        gain,
        "at_least(amplitude_db(response.dc_gain), r().min_gain_db ** share",
    );
    assert_eq!(diagnostics(BENCH, &spec), Vec::<String>::new());
    // The confirmed bug: a number scaling a requirement in dB, which could
    // mean 0.9 of its dB, 90 % of the gain's amplitude or of its power, is
    // refused before anything simulates, as the field is in dB.
    let found = spec_with(
        gain,
        "at_least(amplitude_db(response.dc_gain), 0.9 * r().min_gain_db",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(
            "can't multiply 1 (at 10:58) by dB (at 10:64): a number never scales a value in dB, as 0.9 * x could mean 0.9 of its dB, 90 % of its amplitude or 90 % of its power: write x ** 0.9 for 0.9 of its dB, or amplitude_db(0.9 * amplitude_ratio(x)) or power_db(0.9 * power_ratio(x)) for 90 % of its amplitude or of its power"
        ),
        "{found:?}"
    );
    // A gain in V/V and a limit in dB, a gain in dB and a bare number, and
    // to() between them, are refused, each naming what converts them.
    assert_eq!(
        spec_with(gain, "at_least(response.dc_gain, r().min_gain_db"),
        [
            "spec:10:44: gain's value is in V/V and its limit in dB, two dimensions: a value in dB and a linear value aren't compared: amplitude_db(x) or power_db(x) states a ratio in dB, and amplitude_ratio(g) or power_ratio(g) a value in dB as a ratio, of amplitudes or of powers"
        ]
    );
    assert_eq!(
        spec_with(gain, "at_least(amplitude_db(response.dc_gain), 60"),
        [
            "spec:10:58: gain's value is in dB and its limit in 1, two dimensions: a number, or any value of no dimension, is linear, which a value in dB isn't compared with: state the limit in dB, as q(\"60 dB\"), or convert a ratio, as amplitude_db(x) or power_db(x) states one in dB, of amplitudes or of powers"
        ]
    );
    let found = spec_with(
        gain,
        "at_least(to(response.dc_gain, \"dB\"), r().min_gain_db",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("amplitude_db(x) or power_db(x) states a ratio in dB"),
        "{found:?}"
    );
    // A level meets a linear value of its dimension in a comparison.
    assert_eq!(
        spec_with(
            "at_least(response.dc_gain, r().min_gain, label = \"gain\")",
            "at_most(q(\"1 mW\"), r().max_power, label = \"gain\")"
        ),
        Vec::<String>::new()
    );
    // Like units cancel: a ratio of currents is held to a limit in V/V, a
    // number to a gain's, a gain times a ratio of capacitances to it, and a
    // voltage times a ratio of voltages to a limit in V.
    for value in [
        "at_least(levels.currents[\"VDD\"] / levels.currents[\"VIN\"], r().min_gain",
        "at_least(response.dc_gain, 100",
        "at_least(response.dc_gain, q(\"100 A/A\")",
        "at_least(response.dc_gain * (q(\"1 pF\") / q(\"4 pF\")), r().min_gain",
        "at_least(to(response.dc_gain * (q(\"1 pF\") / q(\"4 pF\")), \"V/V\"), r().min_gain",
    ] {
        assert_eq!(spec_with(gain, value), Vec::<String>::new(), "{value}");
    }
    assert_eq!(
        spec_with(
            "within(levels.voltages[\"out\"], condition().vdd / 2,",
            "within(levels.voltages[\"out\"] * response.dc_gain, condition().vdd / 2,"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        spec_with(
            "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset",
            "within(amplitude_db(response.dc_gain), q(\"0 dB\"), factor = q(\"0.05 dB\")"
        ),
        Vec::<String>::new()
    );
    // A conversion of a number is a quantity in dB, as a formula too, so
    // that a band about it is a factor in dB.
    let spec = replaced(SPEC, "spec(\n", "floor = amplitude_db(1000)\n\nspec(\n");
    let spec = replaced(
        &spec,
        "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset",
        "within(amplitude_db(response.dc_gain), floor, factor = q(\"1 dB\")",
    );
    assert_eq!(diagnostics(BENCH, &spec), Vec::<String>::new());
    let spec = replaced(&spec, "factor = q(\"1 dB\")", "relative = 0.1");
    assert_eq!(
        diagnostics(BENCH, &spec),
        [
            "spec:25:56: level: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not relative"
        ]
    );
    // What a conversion doesn't take, each refusal naming what does.
    assert_eq!(
        spec_with(gain, "at_least(amplitude_db(q(\"40 dB\")), r().min_gain"),
        [
            "spec:10:26: can't take amplitude_db of dB (at 10:39): it is in dB already, which amplitude_db would state it in"
        ]
    );
    assert_eq!(
        spec_with(
            gain,
            "at_least(amplitude_db(levels.voltages[\"out\"]), r().min_gain"
        ),
        [
            "spec:10:26: can't take amplitude_db of V (at 10:39): amplitude_db takes a ratio, a number or a quantity of no dimension, as 2, 50 % or 2 V/V; to(x, \"dBV\") states a value of V's dimension as a level against its reference"
        ]
    );
    assert_eq!(
        spec_with(gain, "at_least(power_db(q(\"-10 dBm\")), r().min_gain"),
        [
            "spec:10:26: can't take power_db of dBm (at 10:35): a level, against a reference, is no ratio, and to(...) converts it, as to(x, \"W\") to its linear unit"
        ]
    );
    for value in [
        "at_least(amplitude_ratio(response.dc_gain), r().min_gain",
        "at_least(power_ratio(2), r().min_gain",
    ] {
        let found = spec_with(gain, value);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains(
                "it takes a value in dB, as q(\"6 dB\"), and a number or a quantity of no dimension is a ratio already"
            ),
            "{found:?}"
        );
    }
}

#[test]
fn a_measures_figures_are_exact_in_their_fields_stated_units() {
    // A measurement type returns each quantity figure in the unit that its
    // result's field states (`program.py`'s `_checked` and the runner's
    // `figures.rs`), so the checker holds limits that read a measure's figure
    // to the run's exact-unit rules.
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, label = \"level\")";
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    // Refused: a tolerance of another kind than a measured target's stated
    // unit takes.
    assert_eq!(
        spec_with(
            level,
            "within(response.dc_gain, response.dc_gain, absolute = q(\"10 dB\"), label = \"g\")"
        ),
        [
            "spec:23:71: g: a tolerance in dB bounds a ratio, a factor about a target in dB or a level, not an absolute band about a target in V/V: hold the value and its target in dB, not the tolerance in V/V"
        ]
    );
    assert_eq!(
        spec_with(
            level,
            "within(amplitude_db(response.dc_gain), amplitude_db(response.dc_gain) * q(\"0 dB\"), factor = q(\"1 V/V\"), label = \"g\")"
        ),
        [
            "spec:23:109: g: a factor about a target in dB is in dB, factor = q(\"0.05 dB\"), not in V/V"
        ]
    );
    // Refused: range bounds of two kinds on a measured bound's stated unit.
    assert_eq!(
        spec_with(
            level,
            "between(levels.voltages[\"out\"], levels.voltages[\"out\"], q(\"0 dBV\"), label = \"g\")"
        ),
        [
            "spec:23:73: g: a range's bounds are in units of one kind that convert into each other, not in V and dBV"
        ]
    );
    // Refused: keyed map, list element, phase_margin (in deg), and crossings
    // (`each`), each typed exactly in its field's stated unit.
    assert_eq!(
        spec_with(
            level,
            "within(levels.voltages[\"out\"], levels.voltages[\"out\"], factor = q(\"1 dB\"), label = \"v\")"
        ),
        [
            "spec:23:81: v: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in dB"
        ]
    );
    assert_eq!(
        spec_with(
            kick,
            "within(step.errors[0], step.errors[0], absolute = q(\"1 dB\"), label = \"e\")"
        ),
        [
            "spec:48:73: e: a tolerance in dB bounds a ratio, a factor about a target in dB or a level, not an absolute band about a target in 1: hold the value and its target in dB, not the tolerance in 1"
        ]
    );
    assert_eq!(
        spec_with(
            level,
            "within(response.phase_margin, response.phase_margin, factor = q(\"0.1 rad\"), label = \"pm\")"
        ),
        [
            "spec:23:79: pm: a factor about a target in deg is a number of at least 1, factor = 1.1, not a value in rad"
        ]
    );
    assert_eq!(
        spec_with(
            kick,
            "within(each(step.levels), each(step.levels), factor = q(\"1 dB\"), label = \"v_{}\")"
        ),
        [
            "spec:48:77: v_{}: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in dB"
        ]
    );
    assert_eq!(
        spec_with(
            kick,
            "between(each(step.levels), each(step.levels), q(\"0 dBV\"), label = \"v_{}\")"
        ),
        [
            "spec:48:69: v_{}: a range's bounds are in units of one kind that convert into each other, not in V and dBV"
        ]
    );
    // Accepted: a tolerance or a bound in any unit of its kind that
    // converts.
    for accepted in [
        "within(response.dc_gain, response.dc_gain, absolute = q(\"10 mV/V\"), label = \"g\")",
        "between(response.dc_gain, q(\"1 mV/V\"), response.dc_gain, label = \"g\")",
        "within(levels.voltages[\"out\"], levels.voltages[\"out\"], absolute = q(\"10 mV\"), label = \"v\")",
        "within(response.phase_margin, response.phase_margin, absolute = q(\"0.1 rad\"), label = \"pm\")",
    ] {
        assert_eq!(
            spec_with(level, accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    for accepted in [
        "within(step.errors[0], step.errors[0], absolute = q(\"1 %\"), label = \"e\")",
        "within(each(step.levels), each(step.levels), absolute = q(\"10 mV\"), label = \"v_{}\")",
        "between(each(step.levels), each(step.levels), q(\"5000 mV\"), label = \"v_{}\")",
    ] {
        assert_eq!(
            spec_with(kick, accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    // Accepted: target converted explicitly with `to(...)`, matching stated
    // unit, tolerance reading `r()`, a relative band across `each(...)`,
    // exact lengths (`ledare.Length`) on a result, and gradient sensitivities.
    for accepted in [
        "within(amplitude_db(response.dc_gain), amplitude_db(response.dc_gain), factor = q(\"10 dB\"), label = \"g\")",
        "within(response.dc_gain, response.dc_gain, absolute = q(\"10 V/V\"), label = \"g\")",
        "within(response.dc_gain, response.dc_gain, absolute = r().min_gain, label = \"g\")",
        "within(levels.voltages[\"out\"], levels.voltages[\"out\"], absolute = r().max_offset, label = \"v\")",
        "between(response.phase_margin, response.phase_margin, q(\"180 deg\"), label = \"pm\")",
    ] {
        assert_eq!(
            spec_with(level, accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    for accepted in [
        "within(each(step.levels), each(step.levels), relative = r().fractions[0], label = \"v_{}\")",
        "within(each(step.errors), each(step.errors), relative = r().fractions[0], label = \"e_{}\")",
        "within(step.taps[\"out\"], step.taps[\"out\"], absolute = q(\"1 nm\"), label = \"t\")",
        "between(step.taps[\"out\"], step.taps[\"out\"], q(\"100 nm\"), label = \"t\")",
        "within(each(step.taps), each(step.taps), absolute = q(\"1 nm\"), label = \"t_{}\")",
    ] {
        assert_eq!(
            diagnostics(
                &replaced(
                    BENCH,
                    "samples = [q(\"1 ns\"), q(\"2 ns\")]",
                    "samples = [q(\"1 ns\"), q(\"2 ns\")], taps = [net(\"out\")]"
                ),
                &replaced(SPEC, kick, accepted)
            ),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    // A statistic's unit is still not fixed (gradient sensitivities normalize
    // their samples' unit at run time).
    assert_eq!(
        spec_with(
            "at_most(\n                    threshold_sensitivity(cases.offset),\n                    r().max_offset\n                    / process().threshold_gradient,\n                    label = \"threshold\",\n                )",
            "within(threshold_sensitivity(cases.offset), threshold_sensitivity(cases.offset), absolute = q(\"1 mV/(V/m)\"), label = \"threshold\")"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn fixed_numbers_reference_level_tolerances_and_tables_check_statically() {
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, label = \"level\")";
    let area = "at_most(layout().area, r().max_area, label = \"area\")";
    // Exact lengths (`ledare.Length` and PDK `*_nm`) and `layout()` figures
    // stay unfixed statically (lengths typed in `m`, `layout()` file-backed in
    // `BlockUnderTest`), matching `origin/main`.
    for accepted in [
        "between(p().unit_length, p().unit_length, q(\"1 um\"), label = \"l\")",
        "within(p().unit_length, pdk().grid_nm, absolute = q(\"1 um\"), label = \"l\")",
        "between(p().unit_length, pdk().resistor_classes[\"poly_high\"].min_width_nm, q(\"1 um\"), label = \"l\")",
    ] {
        assert_eq!(
            spec_with(level, accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    for accepted in [
        "between(layout().area, layout().area, q(\"100 um^2\"), label = \"area\")",
        "within(layout().width, layout().width, absolute = q(\"10 um\"), label = \"width\")",
        "between(layout().width, layout().width, q(\"1 um\"), label = \"width\")",
        "within(layout().coupling[\"ibias\"][\"outa\"], layout().coupling[\"ibias\"][\"outa\"], absolute = q(\"1 fF\"), label = \"c\")",
    ] {
        assert_eq!(
            spec_with(area, accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    // `schematic().mosfets[...].multiplier` and `condition().supply_scale` are
    // always numbers in `1`, so a target of them times a voltage is exact,
    // and takes no factor in dB, which only a target in dB or a level takes.
    assert_eq!(
        spec_with(
            level,
            "within(levels.voltages[\"out\"], schematic().mosfets[\"MN\"].multiplier * q(\"1 V\"), factor = q(\"1 dB\"), label = \"v\")"
        ),
        [
            "spec:23:106: v: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in dB"
        ]
    );
    assert_eq!(
        spec_with(
            level,
            "within(levels.voltages[\"out\"], condition().supply_scale * q(\"1 V\"), factor = q(\"1 dB\"), label = \"v\")"
        ),
        [
            "spec:23:94: v: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in dB"
        ]
    );
    // `process()` gradients come from the target's `BlockUnderTest` file, so
    // they stay unfixed statically.
    assert_eq!(
        spec_with(
            level,
            "between(process().threshold_gradient, process().threshold_gradient, q(\"1 mV/mm\"), label = \"g\")"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        spec_with(
            level,
            "between(process().current_factor_gradient, process().current_factor_gradient, q(\"1 1/m\"), label = \"g\")"
        ),
        Vec::<String>::new()
    );
    // Targets and tolerances of levels: about a level, a factor in dB
    // alone; about a linear target, a tolerance of its kind, never a level
    // or a ratio's dB.
    for (expect, words) in [
        (
            "within(q(\"1 V\"), q(\"2 V\"), absolute = q(\"1 dBV\"), label = \"v\")",
            "spec:23:55: v: an absolute tolerance about a target in V is in a unit of its differences, as V, not in dBV",
        ),
        (
            "within(q(\"1 dBV\"), q(\"2 dBV\"), factor = q(\"1 dBV\"), label = \"v\")",
            "spec:23:57: v: a factor about a target in dBV is in dB, factor = q(\"0.05 dB\"), not in dBV",
        ),
        (
            "within(q(\"0 dBm\"), q(\"0 dBm\"), factor = q(\"1 mW\"), label = \"p\")",
            "spec:23:57: p: a factor about a target in dBm is in dB, factor = q(\"0.05 dB\"), not in mW",
        ),
        (
            "within(q(\"0 dBm\"), q(\"0 dBm\"), absolute = q(\"1 dB\"), label = \"p\")",
            "spec:23:36: p: a band about a target in dBm is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not absolute",
        ),
        (
            "within(q(\"1 dBV\"), q(\"1 V\"), absolute = q(\"1 dB\"), label = \"v\")",
            "spec:23:57: v: a tolerance in dB bounds a ratio, a factor about a target in dB or a level, not an absolute band about a target in V: hold the value and its target in dB, not the tolerance in V",
        ),
        (
            "within(levels.voltages[\"out\"], q(\"1 V\"), absolute = q(\"1 dB\"), label = \"v\")",
            "spec:23:69: v: a tolerance in dB bounds a ratio, a factor about a target in dB or a level, not an absolute band about a target in V: hold the value and its target in dB, not the tolerance in V",
        ),
    ] {
        assert_eq!(spec_with(level, expect), [words], "{expect}");
    }
    for accepted in [
        "within(q(\"1 dBV\"), q(\"2 dBV\"), factor = q(\"1 dB\"), label = \"v\")",
        "within(levels.voltages[\"out\"], q(\"0 dBV\"), factor = q(\"1 dB\"), label = \"v\")",
        "within(q(\"1 W\"), q(\"0 dBm\"), factor = q(\"1 dB\"), label = \"p\")",
        "within(q(\"1 dBV\"), q(\"2 V\"), absolute = q(\"1 V\"), label = \"v\")",
        "within(q(\"0 dBm\"), q(\"1 mW\"), relative = 0.1, label = \"p\")",
    ] {
        assert_eq!(
            spec_with(level, accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    // A table whose cases are all fixed in one unit is exact statically; one
    // with mixed case units or an unfixed case stays unfixed statically.
    let uniform = format!(
        "target = {{0: q(\"1 V\"), 1: q(\"2 V\")}}[condition()[\"mode\"]]\n{}",
        SPEC.replace(
            "passive_corners(),",
            "passive_corners() * sweep(\"mode\", q(\"0 1\"), q(\"1 1\")),"
        )
        .replace(
            level,
            "within(levels.voltages[\"out\"], target, factor = q(\"1 dB\"), label = \"level\")"
        )
    );
    assert_eq!(
        diagnostics(BENCH, &uniform),
        [
            "spec:24:65: level: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in dB"
        ]
    );
    let uniform_ok = uniform.replace("q(\"1 dB\")", "1.1");
    assert_eq!(diagnostics(BENCH, &uniform_ok), Vec::<String>::new());
    let mixed = uniform.replace("0: q(\"1 V\")", "0: q(\"1000 mV\")");
    assert_eq!(diagnostics(BENCH, &mixed), Vec::<String>::new());
    let unfixed_case = uniform.replace("0: q(\"1 V\")", "0: r().max_offset");
    assert_eq!(diagnostics(BENCH, &unfixed_case), Vec::<String>::new());
}

#[test]
fn nested_to_exactness_follows_expression_structure() {
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, label = \"level\")";
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    // Refused: nested `to(...)` determines the expression's unit through `+`,
    // `-`, `*`, `/`, unary `+`/`-`, `abs`, `min`, `max`, `sqrt`, `**`, and
    // through a formula: a target in V, exact, takes no factor in dB.
    assert_eq!(
        spec_with(
            level,
            "within(amplitude_db(response.dc_gain), to(r().min_gain_db, \"dB\") * q(\"0 dB\"), factor = q(\"1 V/V\"), label = \"g\")"
        ),
        [
            "spec:23:104: g: a factor about a target in dB is in dB, factor = q(\"0.05 dB\"), not in V/V"
        ]
    );
    let in_db = |column: usize| {
        vec![format!(
            "spec:23:{column}: v: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in dB"
        )]
    };
    for (target, column) in [
        ("2 * to(r().max_offset, \"V\")", 86),
        ("to(r().max_offset, \"V\") / 2", 86),
        ("+to(r().max_offset, \"V\")", 83),
        ("abs(-to(r().max_offset, \"V\"))", 88),
        ("min(to(r().max_offset, \"V\"), q(\"1 V\"))", 97),
        ("to(r().max_offset, \"V\") + q(\"1 mV\")", 94),
    ] {
        assert_eq!(
            spec_with(
                level,
                &format!(
                    "within(levels.voltages[\"out\"], {target}, factor = q(\"1 dB\"), label = \"v\")"
                )
            ),
            in_db(column),
            "{target}"
        );
    }
    assert_eq!(
        spec_with(
            level,
            "within(amplitude_db(response.dc_gain), to(r().min_gain_db, \"dB\") * q(\"0 dB\"), relative = 0.1, label = \"g\")"
        ),
        [
            "spec:23:56: g: a band about a target in dB is a factor, with a tolerance in dB, factor = q(\"0.05 dB\"), not relative"
        ]
    );
    // Accepted: matching tolerances, and expressions that read any unfixed
    // operand outside `to(...)` (left or right of `+`, any arg of `min`, or
    // multiplying by an unfixed dimensionless quantity), which may be a
    // level at the run, of a file that states its field so.
    for accepted in [
        "within(amplitude_db(response.dc_gain), to(r().min_gain_db, \"dB\") * q(\"0 dB\"), factor = q(\"1 dB\"), label = \"g\")",
        "within(levels.voltages[\"out\"], 2 * to(r().max_offset, \"V\"), factor = 1.1, label = \"v\")",
        "within(levels.voltages[\"out\"], min(to(r().max_offset, \"V\"), q(\"1 V\")), absolute = q(\"10 mV\"), label = \"v\")",
        "within(levels.voltages[\"out\"], min(to(r().max_offset, \"V\"), r().max_offset), factor = q(\"1 dB\"), label = \"v\")",
        "within(levels.voltages[\"out\"], to(r().max_offset, \"V\") + r().max_offset, factor = q(\"1 dB\"), label = \"v\")",
        "within(levels.voltages[\"out\"], r().max_offset + to(r().max_offset, \"V\"), factor = q(\"1 dB\"), label = \"v\")",
        "within(levels.voltages[\"out\"], min(r().max_offset, to(r().max_offset, \"V\")), factor = q(\"1 dB\"), label = \"v\")",
    ] {
        assert_eq!(
            spec_with(level, accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    // A protobuf `double` field is always a number (`1`), so multiplying by it
    // preserves exactness; an unfixed dimensionless quantity (`condition()["frac"]`,
    // which a sweep may state in `1` or `%`) stays unfixed statically.
    assert_eq!(
        spec_with(
            kick,
            "within(step.kick, r().fractions[0] * q(\"1 V\"), factor = q(\"1 dB\"), label = \"v\")"
        ),
        [
            "spec:48:79: v: a factor about a target in V is a number of at least 1, factor = 1.1, not a value in dB"
        ]
    );
    let swept_frac = SPEC
        .replace(
            "passive_corners(),",
            "passive_corners() * sweep(\"frac\", q(\"1 1\")),",
        )
        .replace(
            level,
            "within(levels.voltages[\"out\"], condition()[\"frac\"] * q(\"1 V\"), factor = q(\"1 dB\"), label = \"v\")",
        );
    assert_eq!(diagnostics(BENCH, &swept_frac), Vec::<String>::new());
}

#[test]
fn a_statistic_of_samples_in_db_or_of_levels_is_refused() {
    let spec_for = |expect: &str| {
        SPEC.replace(
            "offsets := monte_carlo(bench().offset, samples = 30),\n                cases := gradients(bench().offset),",
            "offsets := monte_carlo(bench().offset, samples = 30),\n                cases := gradients(bench().offset),\n                gains := monte_carlo(bench().response, samples = 30),\n                gain_cases := gradients(bench().response),",
        )
        .replace(
            "at_most(3 * sigma(offsets.offset), r().max_offset, label = \"offset_3sigma\"),",
            expect,
        )
    };
    let refused = |expect: &str| diagnostics(BENCH, &spec_for(expect));
    for (expect, statistic, unit) in [
        (
            "at_most(sigma(amplitude_db(gains.dc_gain)), q(\"1 dB\"), label = \"g\"),",
            "sigma",
            "dB",
        ),
        (
            "at_least(mean(amplitude_db(gains.dc_gain)), q(\"40 dB\"), label = \"g\"),",
            "mean",
            "dB",
        ),
        (
            "at_most(threshold_sensitivity(amplitude_db(gain_cases.dc_gain)), q(\"1 1/(V/m)\"), label = \"g\"),",
            "threshold_sensitivity",
            "dB",
        ),
        (
            "at_most(current_factor_sensitivity(amplitude_db(gain_cases.dc_gain)), q(\"1 1/(%/mm)\"), label = \"g\"),",
            "current_factor_sensitivity",
            "dB",
        ),
        (
            "at_most(sigma(to(offsets.offset, \"dBV\")), q(\"10 mV\"), label = \"o\"),",
            "sigma",
            "dBV",
        ),
        (
            "at_most(mean(to(offsets.offset, \"dBV\")), q(\"10 mV\"), label = \"o\"),",
            "mean",
            "dBV",
        ),
        // A level over a level, a gain in dB.
        (
            "at_most(sigma(to(offsets.offset, \"dBV\") / to(offsets.offset, \"dBV\")), q(\"1 dB\"), label = \"g\"),",
            "sigma",
            "dB",
        ),
    ] {
        let found = refused(expect);
        assert_eq!(found.len(), 1, "{expect}: {found:?}");
        let words = bounds::statistic_unit(statistic, unit)
            .unwrap_err()
            .to_string();
        assert!(found[0].ends_with(&words), "{expect}: {found:?}");
    }
    // A statistic of gains in V/V, in their normative unit, 1, as the core
    // makes it, held to a limit in dB shares no comparison with it, as a
    // statistic of a power in W does with a limit in dBm.
    assert_eq!(
        refused("at_least(mean(gains.dc_gain), q(\"40 dB\"), label = \"g\"),"),
        [
            "spec:34:47: g's value is in 1 and its limit in dB, two dimensions: a value in dB and a linear value aren't compared: amplitude_db(x) or power_db(x) states a ratio in dB, and amplitude_ratio(g) or power_ratio(g) a value in dB as a ratio, of amplitudes or of powers"
        ]
    );
    // Accepted: samples in their linear unit, what the refusals name, and a
    // statistic in V held to a limit in dBV, as a level meets a linear value
    // of its dimension in a comparison.
    for accepted in [
        "at_most(sigma(gains.dc_gain), q(\"10 V/V\"), label = \"g\"),",
        "at_least(mean(gains.dc_gain), amplitude_ratio(q(\"40 dB\")) * q(\"1 V/V\"), label = \"g\"),",
        "at_most(threshold_sensitivity(gain_cases.dc_gain), q(\"1 (V/V)/(V/m)\"), label = \"g\"),",
        "at_most(sigma(amplitude_ratio(amplitude_db(gains.dc_gain))), q(\"10 1\"), label = \"g\"),",
        "at_most(mean(to(to(offsets.offset, \"dBV\"), \"V\")), q(\"10 mV\"), label = \"o\"),",
        "at_most(abs(mean(offsets.offset)), q(\"-40 dBV\"), label = \"o\"),",
    ] {
        assert_eq!(
            diagnostics(BENCH, &spec_for(accepted)),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
}

/// A geometric statistic, of the samples' logarithms, takes samples in dB
/// and levels, and linear ones: `geometric_mean` in their unit and
/// `geometric_sigma` a factor, in `1` or in dB; its arithmetic is its list,
/// a geometric sigma's power by a positive number, and every other
/// operation is refused before anything simulates, naming what it takes.
#[test]
fn a_geometric_statistic_takes_its_own_arithmetic() {
    let spec_for = |expect: &str| {
        SPEC.replace(
            "offsets := monte_carlo(bench().offset, samples = 30),\n                cases := gradients(bench().offset),",
            "offsets := monte_carlo(bench().offset, samples = 30),\n                cases := gradients(bench().offset),\n                gains := monte_carlo(bench().response, samples = 30),",
        )
        .replace(
            "at_most(3 * sigma(offsets.offset), r().max_offset, label = \"offset_3sigma\"),",
            expect,
        )
    };
    for accepted in [
        // The worked example: three sigma of a gain's spread, in dB.
        "at_most(geometric_sigma(amplitude_db(gains.dc_gain)) ** 3, q(\"0.3 dB\"), label = \"gain_3sigma\"),",
        "at_most(geometric_sigma(gains.dc_gain) ** 3, 1.05, label = \"g\"),",
        "at_most(geometric_sigma(gains.dc_gain) ** p().tail_ratio, q(\"105 %\"), label = \"g\"),",
        "at_most(geometric_sigma(gains.dc_gain) ** 3 ** 2, 1.05, label = \"g\"),",
        "at_least(geometric_mean(gains.dc_gain), q(\"100 V/V\"), label = \"g\"),",
        "at_least(geometric_mean(amplitude_db(gains.dc_gain)), q(\"40 dB\"), label = \"g\"),",
        "at_least(geometric_mean(to(offsets.offset, \"dBV\")), q(\"-40 dBV\"), label = \"o\"),",
        "at_least(geometric_mean(to(offsets.offset, \"dBV\")), q(\"10 mV\"), label = \"o\"),",
        "at_most(geometric_sigma(to(offsets.offset, \"dBV\")), q(\"1 dB\"), label = \"o\"),",
    ] {
        assert_eq!(
            diagnostics(BENCH, &spec_for(accepted)),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    let takes = bounds::GEOMETRIC_TAKES;
    for (refused, lead) in [
        (
            "at_most(3 * geometric_sigma(gains.dc_gain), 1.05, label = \"g\"),",
            "a geometric sigma is a factor, and n sigma of it is its power by n, not its product with n",
        ),
        (
            "at_most(3 * geometric_sigma(amplitude_db(gains.dc_gain)), q(\"0.3 dB\"), label = \"g\"),",
            "a geometric sigma is a factor, and n sigma of it is its power by n, not its product with n",
        ),
        (
            "at_most(geometric_sigma(amplitude_db(gains.dc_gain)) / 2, q(\"0.3 dB\"), label = \"g\"),",
            "a geometric sigma is a factor, and n sigma of it is its power by n, not its product with n",
        ),
        (
            "at_most(geometric_sigma(amplitude_db(gains.dc_gain)) / q(\"3 dB\"), q(\"0.3 dB\"), label = \"g\"),",
            "a geometric sigma takes no product or quotient",
        ),
        (
            "at_most(geometric_sigma(amplitude_db(gains.dc_gain)) * q(\"3 dB\"), q(\"0.3 dB\"), label = \"g\"),",
            "a geometric sigma takes no product or quotient",
        ),
        (
            "at_most(geometric_sigma(gains.dc_gain) ** 0, 1.05, label = \"g\"),",
            "a geometric sigma's power is by a positive finite number",
        ),
        (
            "at_most(geometric_sigma(gains.dc_gain) ** -3, 1.05, label = \"g\"),",
            "a geometric sigma's power is by a positive finite number",
        ),
        (
            "at_most(geometric_sigma(gains.dc_gain) ** q(\"3 1\"), 1.05, label = \"g\"),",
            "a geometric sigma's power is by a number, not by a quantity or a statistic",
        ),
        (
            "at_most(-geometric_sigma(gains.dc_gain), 1.05, label = \"g\"),",
            "a geometric sigma isn't negated",
        ),
        (
            "at_most(geometric_sigma(gains.dc_gain) - 1, 0.05, label = \"g\"),",
            "a geometric sigma takes no sum or difference",
        ),
        (
            "at_least(2 * geometric_mean(gains.dc_gain), q(\"100 V/V\"), label = \"g\"),",
            "geometric_mean(...) takes no product or quotient",
        ),
        (
            "at_least(geometric_mean(gains.dc_gain) - q(\"1 V/V\"), q(\"100 V/V\"), label = \"g\"),",
            "geometric_mean(...) takes no sum or difference",
        ),
        (
            "at_least(abs(geometric_mean(gains.dc_gain)), q(\"100 V/V\"), label = \"g\"),",
            "geometric_mean(...) takes no absolute value",
        ),
        (
            "at_least(to(geometric_mean(to(offsets.offset, \"dBV\")), \"V\"), q(\"10 mV\"), label = \"o\"),",
            "geometric_mean(...) takes no to(...)",
        ),
        (
            "at_least(geometric_mean(gains.dc_gain) ** 2, q(\"100 V/V\"), label = \"g\"),",
            "geometric_mean(...) takes no power",
        ),
        (
            "at_least(amplitude_db(geometric_mean(gains.dc_gain)), q(\"40 dB\"), label = \"g\"),",
            "geometric_mean(...) is no function's argument",
        ),
        (
            "at_least(geometric_mean(gains.dc_gain) * geometric_sigma(gains.dc_gain) ** 3, q(\"100 V/V\"), label = \"g\"),",
            "two statistics don't combine",
        ),
        (
            "at_most(3 * sigma(gains.dc_gain) + geometric_sigma(gains.dc_gain), q(\"1 V/V\"), label = \"g\"),",
            "two statistics don't combine",
        ),
    ] {
        let found = diagnostics(BENCH, &spec_for(refused));
        assert_eq!(found.len(), 1, "{refused}: {found:?}");
        assert!(
            found[0].contains(lead) && found[0].ends_with(takes),
            "{refused}: {found:?}"
        );
    }
    // A geometric spread holds no guideline.
    let held = diagnostics(
        BENCH,
        &spec_for(
            "at_most(geometric_sigma(gains.dc_gain) ** 3, 1.05, label = \"g\", holds = \"RESISTOR_SIZE\"),",
        ),
    );
    assert_eq!(
        held,
        [
            "spec:33:89: g holds RESISTOR_SIZE, and a geometric spread, geometric_sigma(...), holds no guideline, as sign-off reads a guideline of a standard deviation's bound, sigma(...)"
        ]
    );
    // A factor is never in its samples' unit: of gains in V/V it is a
    // number, which a limit in V/V holds as like units cancel, `V/V` a
    // spelling of 1 as `%` is of 0.01; of offsets in dBV a value in dB, which
    // a limit in dBV doesn't hold.
    assert_eq!(
        diagnostics(
            BENCH,
            &spec_for(
                "at_most(geometric_sigma(gains.dc_gain) ** 3, q(\"1.05 V/V\"), label = \"g\"),"
            )
        ),
        Vec::<String>::new()
    );
    let in_dbv = diagnostics(
        BENCH,
        &spec_for(
            "at_most(geometric_sigma(to(offsets.offset, \"dBV\")), q(\"1 dBV\"), label = \"o\"),",
        ),
    );
    assert!(
        in_dbv.len() == 1
            && in_dbv[0].contains("o's value is in dB and its limit in dBV, two dimensions"),
        "{in_dbv:?}"
    );
}

/// Helper for unit-checking regressions that need custom requirement/result
/// dimensions (`UnitProbeRequirements` / `UnitProbeResult` in
/// `format_test.proto`).
fn unit_probe_diagnostics(formulas: &str, expect: &str) -> Vec<String> {
    let bench = r#"
follower = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(condition().vdd / 2, at = (6, 14)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
    ],
    labels = [
        label(net("out"), at = port("DUT.out")),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
    ],
)

bench(
    measurements = {
        "probe": unit_probe(follower, source = source("VIN"), output = net("out"), span = q("1 V"), step = q("0.1 V")),
    },
)
"#;
    let spec = format!(
        r#"{formulas}spec(
    dc_states = {{"typical": dc_state(bench().follower, typical = True)}},
    no_activity = "probe",
    tests = {{
        "check": test(
            conditions = corners("tt"),
            measures = [
                samples := monte_carlo(bench().probe, samples = 30),
                cases := gradients(bench().probe),
            ],
            expect = [
                {expect}
            ],
        ),
    }},
)
"#
    );
    let mut all_types = types();
    all_types.push(MeasurementType {
        name: "unit_probe".to_string(),
        parameters: "ledare.format_test.SwingParameters".to_string(),
        result: "ledare.format_test.UnitProbeResult".to_string(),
        descriptors: descriptors(),
        roles: vec![
            role("source", "Source", false),
            role("output", "Net", false),
        ],
        search: false,
        max_stages: 1,
    });
    let schema = Schema::new(
        descriptors(),
        "ledare.format_test.TestParameters",
        "ledare.format_test.UnitProbeRequirements",
        "ledare.Condition",
        all_types,
        &ports(),
    )
    .expect("unit probe schema")
    .with_mosfets(["MN".to_string(), "MP".to_string()]);
    let bench_model = read_bench(bench).expect("unit probe bench reads");
    let spec_model = read_spec(&spec).expect("unit probe spec reads");
    rendered(&check(&bench_model, &spec_model, &schema), bench, &spec)
}

#[test]
fn a_compound_logarithmic_unit_takes_no_arithmetic_and_no_statistic() {
    // A slope in dB/% takes no arithmetic, and no arithmetic makes one: a
    // product by a fraction, whose unit a file's spelling would choose, is
    // refused, as is a statistic of samples in it.
    let words = "dB/% is a compound unit with a logarithmic part, which takes no arithmetic: compare it, or hold it to a limit or a range in its unit";
    for refused in [
        "at_most(q(\"10 dB/%\") * r().fraction_pct, q(\"10 dB\"), label = \"s\"),",
        "at_most(q(\"10 dB/%\") * r().fraction_one, q(\"10 dB\"), label = \"s\"),",
        "at_most(-max(q(\"1 dB/%\"), q(\"2 dB/%\")), q(\"10 dB/%\"), label = \"s\"),",
        "at_most(abs(q(\"1 dB/%\")), q(\"10 dB/%\"), label = \"s\"),",
    ] {
        let found = unit_probe_diagnostics("", refused);
        assert_eq!(found.len(), 1, "{refused}: {found:?}");
        assert!(found[0].contains(words), "{refused}: {found:?}");
    }
    let found = unit_probe_diagnostics(
        "",
        "at_most(sigma(samples.slope), q(\"10 dB/%\"), label = \"s\"),",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(
            "a compound unit with a logarithmic part, as no statistic or sensitivity does"
        ),
        "{found:?}"
    );
    // It is compared with another in it, as min and max order it.
    for accepted in [
        "at_most(max(q(\"1 dB/%\"), q(\"2 dB/%\")), q(\"10 dB/%\"), label = \"s\"),",
        "between(q(\"1 dB/%\"), q(\"-1 dB/%\"), q(\"2 dB/%\"), label = \"s\"),",
    ] {
        assert_eq!(
            unit_probe_diagnostics("", accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
}

#[test]
fn within_exact_bounds_and_unfixed_operand_parity_with_main() {
    // Exact bounds: a factor in dB about a level target and a linear
    // tolerance about a linear target are accepted even where the value's
    // kind differs, as the value converts into its target's unit.
    for accepted in [
        "within(q(\"1 V\"), q(\"0 dBV\"), factor = q(\"1 dB\"), label = \"v\"),",
        "within(r().max_offset, q(\"0 dBV\"), factor = q(\"1 dB\"), label = \"v\"),",
        "within(q(\"1 dBV\"), q(\"2 V\"), absolute = q(\"1 V\"), label = \"v\"),",
    ] {
        assert_eq!(
            unit_probe_diagnostics("", accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }
    let no_band = |named: &str, unit: &str| {
        format!(
            "{named} in {unit} takes no within, as a unit with a logarithmic part over another names no tolerance: state the ends of its range, between(value, low, high)"
        )
    };
    for (expect, words) in [
        (
            "within(q(\"1 V\"), q(\"0 dBV\"), factor = q(\"1 A\"), label = \"v\"),",
            "spec:12:55: v: a factor about a target in dBV is in dB, factor = q(\"0.05 dB\"), not in A".to_string(),
        ),
        (
            "within(q(\"27 K\"), q(\"27 K\"), absolute = q(\"1 degC\"), label = \"t\"),",
            "spec:12:57: t: an absolute tolerance about a target in K is in a unit of its differences, as K, not in degC".to_string(),
        ),
        (
            "within(q(\"25 degC\"), q(\"25 degC\"), absolute = q(\"1 degC\"), label = \"t\"),",
            "spec:12:63: t: an absolute tolerance about a target in degC is in a unit of its differences, as K, not in degC".to_string(),
        ),
        // A compound unit with a logarithmic part takes no band, as a value
        // or as a target.
        (
            "within(q(\"1 W/Hz\"), q(\"0 dBm/Hz\"), factor = q(\"1 dB\"), label = \"d\"),",
            format!("spec:12:37: {}", no_band("d: a target", "dBm/Hz")),
        ),
        (
            "within(q(\"1 dBm/Hz\"), q(\"1 W/Hz\"), absolute = q(\"1 W/Hz\"), label = \"d\"),",
            format!("spec:12:24: {}", no_band("d: a value", "dBm/Hz")),
        ),
    ] {
        assert_eq!(unit_probe_diagnostics("", expect), [words], "{expect}");
    }

    // Property-style parity check: for every regression spec where an
    // expression or limit bound reads any unfixed operand, the checker result
    // equals `origin/main`'s result (empty or the exact `origin/main` message).
    let main_parity_cases: &[(&str, &str, Option<&str>)] = &[
        // Round 2 finding 1: subtraction of an unfixed voltage (`2 dBV` at run
        // time gives `2 dB`) as a factor about `0 dBV`.
        (
            "",
            "within(q(\"1 V\"), q(\"0 dBV\"), factor = r().max_offset - q(\"1 V\"), label = \"v\"),",
            None,
        ),
        // Round 2 finding 2: nested level subtraction reading an unfixed name
        // `x` is non-exact and matches `origin/main`.
        (
            "x = r().max_offset\n\n",
            "within(q(\"1 V\"), x, absolute = q(\"5 dBV\") / (q(\"2 dBV\") / to(x - x, \"dBV\")), label = \"v\"),",
            None,
        ),
        // Round 2 finding 3: 94-char `g^34*1*...*1` multiplied by `g^2` and
        // exact length (`m` on main -> 100 chars; `nm` would be 101 chars),
        // directly, via formula, and inside `to(...)`.
        (
            "",
            "at_most(r().long_mass * q(\"1 g^2\") * p().unit_length, q(\"1 g^36*m\"), label = \"s\"),",
            None,
        ),
        (
            "w = p().unit_length\n\n",
            "at_most(r().long_mass * q(\"1 g^2\") * w, q(\"1 g^36*m\"), label = \"s\"),",
            None,
        ),
        (
            "",
            "at_most(to(r().long_mass * q(\"1 g^2\") * p().unit_length, \"g^36*m\"), q(\"1 g^36*m\"), label = \"s\"),",
            None,
        ),
        // Round 1 finding 1: a slope multiplied by an unfixed `%` or `1`,
        // which a compound unit with a logarithmic part takes no part in.
        (
            "",
            "at_most(q(\"10 dB/%\") * r().fraction_pct, q(\"10 dB/%\"), label = \"s\"),",
            Some(
                "dB/% is a compound unit with a logarithmic part, which takes no arithmetic: compare it, or hold it to a limit or a range in its unit",
            ),
        ),
        // Round 1 finding 2 & `within` with unfixed bounds: identical to main,
        // but for a value of a density in dB, which takes no band.
        (
            "",
            "within(q(\"1 dB/Hz\"), q(\"2 dB/Hz\"), absolute = q(\"1 dB\"), label = \"d\"),",
            Some(
                "d: a value in dB/Hz takes no within, as a unit with a logarithmic part over another names no tolerance: state the ends of its range, between(value, low, high)",
            ),
        ),
        (
            "",
            "within(q(\"1 (V/V)/Hz\"), r().density_goal, absolute = q(\"1 dB\"), label = \"d\"),",
            Some("d's tolerance is a difference of its target's, in (V/V)/Hz, and this is in dB"),
        ),
        (
            "",
            "within(q(\"1 V\"), r().max_offset, absolute = q(\"1 dB\"), label = \"v\"),",
            Some("v's tolerance is a difference of its target's, in V, and this is in dB"),
        ),
        (
            "",
            "within(q(\"1 V\"), r().max_offset, absolute = q(\"1 dBV\"), label = \"v\"),",
            None,
        ),
        (
            "",
            "within(q(\"1 V\"), r().max_offset, absolute = q(\"5 mV\"), label = \"v\"),",
            None,
        ),
        (
            "",
            "within(q(\"1 V\"), q(\"0 dBV\"), factor = r().max_offset, label = \"v\"),",
            None,
        ),
        // A level's value about a target in V: the tolerance is of the
        // target's differences, which the run reads it in.
        (
            "",
            "within(q(\"1 dBV\"), r().max_offset, absolute = q(\"1 mV\"), label = \"v\"),",
            None,
        ),
        (
            "",
            "within(q(\"1 F\"), r().max_load, absolute = q(\"1 dB\"), label = \"c\"),",
            Some("c's tolerance is a difference of its target's, in F, and this is in dB"),
        ),
        (
            "",
            "within(q(\"1 m\"), r().span, absolute = q(\"1 dB\"), label = \"l\"),",
            Some("l's tolerance is a difference of its target's, in m, and this is in dB"),
        ),
        (
            "",
            "within(q(\"25 degC\"), r().target_temp, absolute = q(\"1 K\"), label = \"t\"),",
            None,
        ),
        (
            "",
            "within(q(\"25 degC\"), r().target_temp, absolute = q(\"1 dB\"), label = \"t\"),",
            Some("t's tolerance is a difference of its target's, in K, and this is in dB"),
        ),
        (
            "",
            "within(q(\"25 degC\"), r().target_temp, absolute = q(\"1 degC\"), label = \"t\"),",
            Some("t's tolerance is a difference of its target's, in K, and this is in degC"),
        ),
        (
            "",
            "within(q(\"25 degC\"), r().target_temp, relative = 0.1, label = \"t\"),",
            Some(
                "t: a band about a target in degC is absolute, with a tolerance in K, absolute = q(\"1 K\"), not relative, as a ratio of temperatures in degC depends on where their zero is",
            ),
        ),
        (
            "",
            "between(p().unit_length, r().span, q(\"1 um\"), label = \"l\"),",
            None,
        ),
        // Round 1 finding 3: exact lengths with unfixed operands use `m` as
        // `origin/main` did (avoiding false scale errors and preserving `m` in
        // dimension-mismatch diagnostics).
        (
            "",
            "at_most(r().span_power * p().unit_length * p().unit_length, q(\"1 m^18\"), label = \"s\"),",
            None,
        ),
        (
            "part = r().span_power * p().unit_length\n\n",
            "at_most(part * p().unit_length, q(\"1 m^18\"), label = \"s\"),",
            None,
        ),
        (
            "",
            "at_most(r().span * q(\"1 ym^16\") * p().unit_length * p().unit_length, q(\"1 m^19\"), label = \"s\"),",
            None,
        ),
        (
            "",
            "at_most(r().span_power * p().unit_length * p().unit_length, q(\"1 V\"), label = \"s\"),",
            Some(
                "s's value is in ym^16*m*m and its limit in V, two dimensions: hold a figure to a limit of its own dimension",
            ),
        ),
        // Round 3 finding 2: `current_factor_sensitivity` over a length-based
        // 46-factor sample expression stays within the 100-char grammar bound
        // because exact lengths remain typed in `m` (not `nm`).
        (
            "",
            "at_most(current_factor_sensitivity(p().unit_length * q(\"1 1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1*1\") * cases.fraction), q(\"1e-2 m^2\"), label = \"s\"),",
            None,
        ),
        // Round 3 finding 4: non-exact `within` fallback names exact lengths
        // in `m`, identical to `origin/main`.
        (
            "",
            "within(q(\"1 V\"), r().max_offset, absolute = p().unit_length, label = \"v\"),",
            Some("v's tolerance is a difference of its target's, in V, and this is in m"),
        ),
        // Round 3 note 5: negating a `to(..., "dBV")` conversion is still
        // refused at check time as on `origin/main` (never replaced with a
        // literal).
        (
            "",
            "at_most(-to(r().max_offset + to(p().unit_length * q(\"1 V/m\"), \"V\"), \"dBV\"), q(\"1 dBV\"), label = \"v\"),",
            Some(
                "a level has no negation: it composes with a gain in dB, level * gain or level / gain",
            ),
        ),
    ];
    for &(formulas, expect, want_suffix) in main_parity_cases {
        let found = unit_probe_diagnostics(formulas, expect);
        match want_suffix {
            None => assert_eq!(found, Vec::<String>::new(), "{formulas}{expect}"),
            Some(suffix) => {
                assert_eq!(found.len(), 1, "{formulas}{expect}: {found:?}");
                assert!(
                    found[0].ends_with(suffix),
                    "{formulas}{expect}: got {:?}, want suffix {:?}",
                    found[0],
                    suffix
                );
            }
        }
    }
    // Round 3 finding 1: five tables each alternating `p().unit_length` and
    // `q("1 m")` do not split into 2^5 = 32 unit combinations because lengths
    // stay typed in `m` as on `origin/main`.
    let five_tables = r#"
x0 = {0: p().unit_length, 1: q("1 m")}[condition()["a0"]]
x1 = {0: p().unit_length, 1: q("1 m")}[condition()["a1"]]
x2 = {0: p().unit_length, 1: q("1 m")}[condition()["a2"]]
x3 = {0: p().unit_length, 1: q("1 m")}[condition()["a3"]]
x4 = {0: p().unit_length, 1: q("1 m")}[condition()["a4"]]

spec(
    dc_states = {"nominal": dc_state(bench().buffer, typical = True)},
    no_activity = "biased at DC",
    no_steering = "a buffer of a DC level",
    tests = {
        "probe": test(
            conditions = sweep("a0", q("0 1"), q("1 1")) * sweep("a1", q("0 1"), q("1 1")) * sweep("a2", q("0 1"), q("1 1")) * sweep("a3", q("0 1"), q("1 1")) * sweep("a4", q("0 1"), q("1 1")),
            expect = [at_most(x0 + x1 + x2 + x3 + x4, q("6 m"), label = "case")],
        ),
    },
)
"#;
    assert_eq!(diagnostics(BENCH, five_tables), Vec::<String>::new());
    // Dimensional exponent overflow stays refused statically.
    let overflow =
        unit_probe_diagnostics("", "at_most(r().span ** 100, q(\"1 m\"), label = \"s\"),");
    assert!(
        overflow
            .iter()
            .any(|d| d.contains("an exponent is an integer from 1 to 99")),
        "{overflow:?}"
    );
}

#[test]
fn a_statistic_takes_no_samples_in_db_of_levels_or_of_a_compound_unit() {
    // `mean` and `sigma` are the arithmetic mean and the standard
    // deviation, which samples in dB and levels, which compose by ratio,
    // take none of; a sensitivity of either would be in a compound unit
    // with a logarithmic part, which no arithmetic makes; and a compound
    // unit takes no statistic. Each is refused before a run, as the kind is
    // the typing's, each refusal saying what to write.
    for (unit, sample_mc, sample_grad) in [
        (
            "dB",
            "amplitude_db(samples.gain)",
            "amplitude_db(cases.gain)",
        ),
        (
            "dBV",
            "to(samples.fraction * q(\"1 V\"), \"dBV\")",
            "to(cases.fraction * q(\"1 V\"), \"dBV\")",
        ),
        ("dB/%", "samples.slope", "cases.slope"),
    ] {
        for (stat, sample) in [
            ("sigma", sample_mc),
            ("mean", sample_mc),
            ("threshold_sensitivity", sample_grad),
            ("current_factor_sensitivity", sample_grad),
        ] {
            let refused = unit_probe_diagnostics(
                "",
                &format!("at_most({stat}({sample}), q(\"1 {unit}\"), label = \"s\"),"),
            );
            assert_eq!(refused.len(), 1, "{stat} ({unit}): {refused:?}");
            let expected = bounds::statistic_unit(stat, unit).unwrap_err().to_string();
            assert!(
                refused[0].ends_with(&expected),
                "{stat} ({unit}): got {:?}, want suffix {:?}",
                refused[0],
                expected
            );
        }
    }
    // What the refusals name: of samples in dB the statistic of their
    // ratios, of levels the statistic of their linear values.
    for accepted in [
        "at_most(sigma(amplitude_ratio(amplitude_db(samples.gain))), q(\"1 1\"), label = \"s\"),",
        "at_most(mean(to(to(samples.fraction * q(\"1 V\"), \"dBV\"), \"V\")), q(\"1 V\"), label = \"s\"),",
        "at_most(threshold_sensitivity(amplitude_ratio(amplitude_db(cases.gain))), q(\"1 1/(V/m)\"), label = \"s\"),",
    ] {
        assert_eq!(
            unit_probe_diagnostics("", accepted),
            Vec::<String>::new(),
            "{accepted}"
        );
    }

    // For a unit whose normative spelling exceeds the grammar's bounds (`g^34`),
    // say so and suggest no respelling.
    for (stat, sample_expr) in [
        ("sigma", "samples.fraction * q(\"1 g^34\")"),
        ("mean", "samples.fraction * q(\"1 g^34\")"),
        ("threshold_sensitivity", "cases.fraction * q(\"1 g^34\")"),
        (
            "current_factor_sensitivity",
            "cases.fraction * q(\"1 g^34\")",
        ),
    ] {
        let refused = unit_probe_diagnostics(
            "",
            &format!("at_most({stat}({sample_expr}), q(\"1 g^34\"), label = \"s\"),"),
        );
        assert_eq!(refused.len(), 1, "{stat} (g^34): {refused:?}");
        assert!(
            refused[0].ends_with(&format!(
                "{stat}: samples in g^34 establish no normative unit: its normative spelling exceeds the unit grammar's bounds"
            )),
            "{stat} (g^34): got {:?}",
            refused[0]
        );
        assert!(
            !refused[0].contains("to("),
            "{stat} (g^34) must not suggest a respelling: {:?}",
            refused[0]
        );
    }
}

#[test]
fn a_spec_answers_its_hooks_either_way() {
    assert_eq!(
        spec_with("    no_activity = \"biased at DC\",\n", ""),
        [
            "spec: a spec says whether its block has activities: declare activities = {...}, or no_activity = \"why\""
        ]
    );
    assert_eq!(
        spec_with(
            "no_activity = \"biased at DC\",",
            "no_activity = \"biased at DC\",\n    no_dc_state = \"none\","
        ),
        [
            "spec:4:19: the spec declares DC states, so it doesn't say why it has none: leave out no_dc_state"
        ]
    );
    assert_eq!(
        spec_with("typical = True", "typical = False"),
        [
            "spec:2:18: exactly one DC state is typical = True: the one at which the block typically runs, where the symmetry test takes the drops"
        ]
    );
    assert_eq!(
        spec_with(
            "dc_state(bench().buffer, typical = True)}",
            "dc_state(bench().buffer, typical = True), \"high\": dc_state(bench().buffer, steered = port(\"inq\"))}"
        ),
        [
            "spec:2:113: the block under test has no port inq: steered names one of its inputs, of inp, out, vdd and vss",
            "spec:4:19: a state or an activity is steered, so the spec doesn't say why its use holds no input above the other: leave out no_steering",
        ]
    );
    assert_eq!(
        spec_with(
            "    no_activity = \"biased at DC\",\n",
            "    activities = {\"cycling\": activity(bench().buffer, stop = q(\"10 us\"), step = q(\"1 ns\"), period = q(\"1 V\"), steered = port(\"inp\"))},\n",
        ),
        [
            "spec:3:101: an activity's period is of dimension s, and this is in V",
            "spec:4:19: a state or an activity is steered, so the spec doesn't say why its use holds no input above the other: leave out no_steering",
        ]
    );
    assert_eq!(
        spec_with("dc_state(bench().buffer", "dc_state(bench().biased"),
        [
            "spec:2:45: fixture biased takes level, of dimension V: write testbench(bench().biased, level = ...)"
        ]
    );
}

#[test]
fn a_condition_names_corners_that_exist() {
    assert_eq!(
        spec_with("corners(\"tt\", \"ss\")", "corners(\"tt\", \"slow\")"),
        ["spec:7:40: \"slow\" is no corner: they are tt, ff, ss, fs and sf"]
    );
    assert_eq!(
        spec_with("supplies(0.9, 1.1)", "supplies(0.9, 0)"),
        ["spec:7:73: a supply is a fraction of the nominal one, above 0, not 0"]
    );
}

#[test]
fn a_bench_checks_alone() {
    let schema = schema();
    let bench = read_bench(BENCH).expect("the bench reads");
    assert_eq!(check_bench(&bench, &schema), Vec::new());
    let wrong =
        read_bench(&replaced(BENCH, "per_decade = 10", "per_decade = 10.5")).expect("it reads");
    let diagnostics = check_bench(&wrong, &schema);
    assert_eq!(
        rendered(&diagnostics, BENCH, SPEC),
        ["bench:55:26: per_decade is an int32, a whole number, not 10.5"]
    );
}

#[test]
fn a_model_that_no_file_was_read_into_checks_without_places() {
    // As a GUI would make one: no place on anything.
    let mut bench = read_bench(BENCH).expect("the bench reads");
    let Some(element::Kind::Capacitor(cl)) = &mut bench.fixtures[0].elements[3].kind else {
        panic!("CL is a capacitor");
    };
    cl.value = Expression {
        text: "r().min_gain".to_string(),
        ..Default::default()
    }
    .into();
    let spec = Spec::default();
    let schema = schema();
    let diagnostics = check(&bench, &spec, &schema);
    let bench_diagnostics: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|d| d.file == File::Bench)
        .collect();
    assert_eq!(bench_diagnostics.len(), 1);
    assert_eq!(bench_diagnostics[0].at, None);
    assert_eq!(
        bench_diagnostics[0].message,
        "CL's capacitance is of dimension F, and this is in V/V"
    );
    assert_eq!(
        bench_diagnostics[0].render("bench", ""),
        "bench: CL's capacitance is of dimension F, and this is in V/V\n"
    );
    let _ = Bench::default();
}

#[test]
fn a_diagnostic_renders_with_its_line_and_carets() {
    let text = replaced(BENCH, "capacitor(r().load,", "capacitor(r().min_gain,");
    let bench = read_bench(&text).expect("it reads");
    let diagnostics = check_bench(&bench, &schema());
    assert_eq!(
        diagnostics[0].render("ota.bench", &text),
        "ota.bench:7:25: CL's capacitance is of dimension F, and this is in V/V\n        \"CL\": capacitor(r().min_gain, at = (28, 14)),\n                        ^^^^^^^^^^^^\n"
    );
}

#[test]
fn a_schema_names_messages_that_its_descriptors_have() {
    let new = |parameters: &str, types: Vec<MeasurementType>, ports: &[String]| {
        Schema::new(
            descriptors(),
            parameters,
            "ledare.format_test.TestRequirements",
            "ledare.Condition",
            types,
            ports,
        )
        .err()
    };
    assert_eq!(
        new("ledare.format_test.Missing", types(), &ports()),
        Some("the descriptors have no message ledare.format_test.Missing".to_string())
    );
    let twice = vec![types()[0].clone(), types()[0].clone()];
    assert_eq!(
        new("ledare.format_test.TestParameters", twice, &ports()),
        Some("two measurement types are named amplifier_offset".to_string())
    );
    assert_eq!(
        new("ledare.format_test.TestParameters", types(), &[]),
        Some("the block under test has no ports".to_string())
    );
}

#[test]
fn a_types_description_states_the_roles_of_its_parameters() {
    let with = |roles: Vec<TypeRole>| {
        let mut types = types();
        types[0].roles = roles;
        Schema::new(
            descriptors(),
            "ledare.format_test.TestParameters",
            "ledare.format_test.TestRequirements",
            "ledare.Condition",
            types,
            &ports(),
        )
        .err()
    };
    assert_eq!(
        with(vec![role("inp", "Net", false)]),
        Some("amplifier_offset's parameters' field held is a role, which its description doesn't name".to_string())
    );
    assert_eq!(
        with(vec![role("inp", "Net", true), role("held", "Net", false)]),
        Some("amplifier_offset's description says that its role inp is repeated ledare.Net, which its parameters' field isn't".to_string())
    );
    assert_eq!(
        with(vec![role("inp", "Net", false), role("held", "Net", false), role("tail", "Net", false)]),
        Some("amplifier_offset's description names a role tail, which its parameters, ledare.measurements.AmplifierOffsetParameters, lack".to_string())
    );
    assert_eq!(
        with(vec![role("inp", "Element", false), role("held", "Net", false)]),
        Some("amplifier_offset's role inp is a ledare.Element, which the format's checker doesn't recognize: it recognizes ledare.Net, ledare.Source, ledare.Probe and ledare.Terminal".to_string())
    );
}

/// A fixture of a logic gate, its input driven by copies of itself from
/// `src`, its driver's gate `gate`.
fn driven(gate: &str) -> String {
    format!(
        r#"driven = fixture(
    ground = net("vss"),
    elements = {{
        "DUT": dut(at = (28, 10)),
        "XDRIVER": {gate},
        "VDD": vsource(condition().vdd, at = (4, 4)),
        "VIN": vsource(q("0 V"), at = (4, 14)),
    }},
    wires = [
        wire(net("src"), [term("VIN.p"), port("XDRIVER.a")]),
        wire(net("a"), [port("XDRIVER.y"), port("DUT.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("XDRIVER.vdd")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("XDRIVER.vss")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("y"), at = port("DUT.y")),
    ],
)

bench(
    measurements = {{
        "levels": operating_point(driven, voltages = [net("y")]),
    }},
)
"#
    )
}

#[test]
fn a_driver_chains_copies_of_the_block_by_a_logic_gates_ports() {
    // Its connections a, y, vdd and vss, each copy's: of a block whose ports are
    // a logic gate's, and printed as it reads.
    // Its interface, each port's direction and role, where the schema
    // carries them as the runner's does: its input a, its output y, its
    // supply and its ground.
    let gate = |a: &str, y: &str| {
        Schema::new(
            descriptors(),
            "ledare.format_test.TestParameters",
            "ledare.format_test.TestRequirements",
            "ledare.Condition",
            types(),
            &["a", "y", "vdd", "vss"].map(String::from),
        )
        .expect("a gate's schema")
        .with_port_kinds(
            [
                ("a", a, "SIGNAL"),
                ("y", y, "SIGNAL"),
                ("vdd", "INOUT", "SUPPLY"),
                ("vss", "INOUT", "GROUND"),
            ]
            .map(|(name, direction, role)| {
                (name.to_string(), direction.to_string(), role.to_string())
            }),
        )
    };
    let text = driven("driver(dut(), at = (16, 10))");
    let bench = read_bench(&text).expect("it reads");
    crate::print_tests::round_trips_bench(&bench);
    assert_eq!(check_bench(&bench, &gate("INPUT", "OUTPUT")), Vec::new());
    // A gate whose names are a gate's, its interface reversed, `out("a")`
    // and `inp("y")`, whose copies would chain backwards, is refused.
    assert_eq!(
        rendered(&check_bench(&bench, &gate("OUTPUT", "INPUT")), &text, ""),
        [
            "bench:5:9: XDRIVER chains copies of the block under test as a logic gate, a an input, y an output, vdd a supply and vss a ground, and its a is an output and its y is an input"
        ]
    );
    let driver = &bench.fixtures[0].elements[1];
    assert!(matches!(driver.kind, Some(element::Kind::Driver(_))));
    // Of the tests' block, whose ports are a buffer's, it is refused.
    assert_eq!(
        rendered(&check_bench(&bench, &schema()), &text, ""),
        [
            "bench:4:9: connection `inp` of `DUT` is on no net: connect it with a wire, a label, or a port flag",
            "bench:4:9: connection `out` of `DUT` is on no net: connect it with a wire, a label, or a port flag",
            "bench:5:9: XDRIVER chains copies of the block under test by a logic gate's ports, its inputs, y, vdd and vss, and the block's are inp, out, vdd and vss",
            "bench:11:9: wire for net `a` names `DUT.a`, but `DUT` has no connection `a` (its connections are `inp`, `out`, `vdd`, `vss`)",
            "bench:21:9: label for net `y` names `DUT.y`, but `DUT` has no connection `y` (its connections are `inp`, `out`, `vdd`, `vss`)",
        ]
    );
    // A child of the block under test, by its instance's name, of a schema
    // that carries the block's children, as the runner's does: its ports a
    // logic gate's interface too.
    let ports = |a: &str, y: &str| {
        [
            ("a", a, "SIGNAL"),
            ("y", y, "SIGNAL"),
            ("vdd", "INOUT", "SUPPLY"),
            ("vss", "INOUT", "GROUND"),
        ]
        .map(|(name, direction, role)| (name.to_string(), direction.to_string(), role.to_string()))
        .to_vec()
    };
    let parent = |a: &str, y: &str| {
        gate("INPUT", "OUTPUT").with_children([
            ("X1".to_string(), ports(a, y)),
            ("X2".to_string(), ports("INPUT", "OUTPUT")),
        ])
    };
    let text = driven("driver(dut(), child = part(\"X1\"), at = (16, 10))");
    let child = read_bench(&text).expect("it reads");
    crate::print_tests::round_trips_bench(&child);
    assert_eq!(check_bench(&child, &parent("INPUT", "OUTPUT")), Vec::new());
    assert_eq!(
        rendered(&check_bench(&child, &parent("OUTPUT", "INPUT")), &text, ""),
        [
            "bench:5:9: XDRIVER chains copies of the block under test's child X1 as a logic gate, a an input, y an output, vdd a supply and vss a ground, and its a is an output and its y is an input"
        ]
    );
    let unknown = driven("driver(dut(), child = part(\"X9\"), at = (16, 10))");
    assert_eq!(
        rendered(
            &check_bench(
                &read_bench(&unknown).expect("it reads"),
                &parent("INPUT", "OUTPUT")
            ),
            &unknown,
            ""
        ),
        [
            "bench:5:42: XDRIVER's gate is the block under test's child X9, which it doesn't place: its children are X1 and X2"
        ]
    );
    // Of a schema without the children, the runner holds the child.
    assert_eq!(check_bench(&child, &gate("INPUT", "OUTPUT")), Vec::new());
    // The block under test names no child, as an element or as a driver's
    // gate: the reader refuses `dut("X1")`, which a driver of a child once
    // wrote, with what to write instead.
    let element = driven("driver(dut(), at = (16, 10))").replace(
        "\"DUT\": dut(at = (28, 10)),",
        "\"DUT\": dut(\"X1\", at = (28, 10)),",
    );
    let old = driven("driver(dut(\"X1\"), at = (16, 10))");
    for (text, why) in [
        (
            &element,
            "bench:4:20: dut() is the block under test and names no child: a driver of its child names it, driver(dut(), child = part(\"X1\"))",
        ),
        (
            &old,
            "bench:5:31: dut() is the block under test and names no child: a driver of its child names it, driver(dut(), child = part(\"X1\"))",
        ),
    ] {
        let refused = read_bench(text).expect_err("it doesn't read");
        assert_eq!(rendered(&refused, text, ""), [why], "{text}");
    }
    // A child whose name the file escapes is written as the printer writes
    // it.
    let escaped = driven("driver(dut(\"X\\x07\"), at = (16, 10))");
    let refused = read_bench(&escaped).expect_err("it doesn't read");
    assert_eq!(
        rendered(&refused, &escaped, ""),
        [
            "bench:5:31: dut() is the block under test and names no child: a driver of its child names it, driver(dut(), child = part(\"X\\u0007\"))"
        ]
    );
    // An empty child names none, rather than the block itself, whose copies
    // would chain in its place: the checker refuses it of a model edited as
    // a proto, at its place, as the reader refuses it written (below).
    let mut edited = child.clone();
    if let Some(element::Kind::Driver(driver)) = &mut edited.fixtures[0].elements[1].kind
        && let Some(named) = driver.child.as_option_mut()
    {
        named.name.clear();
    }
    assert_eq!(
        rendered(&check_bench(&edited, &parent("INPUT", "OUTPUT")), &text, ""),
        [
            "bench:5:42: XDRIVER's child, a child of the block under test, is empty: name one, as child = part(\"X1\"), or leave it out for the block itself"
        ]
    );
    // Its gate is the block under test or a child of it, by its word, and
    // nothing else.
    for (gate, why) in [
        (
            "driver(vsource(q(\"0 V\")), at = (16, 10))",
            "bench:5:27: XDRIVER's gate is dut(...)",
        ),
        (
            "driver(at = (16, 10))",
            "bench:5:20: driver takes one argument by position, not 0",
        ),
        (
            "driver(dut(\"\"), at = (16, 10))",
            "bench:5:31: dut() is the block under test and names no child: a driver of the block itself is driver(dut())",
        ),
        (
            "driver(dut(1), at = (16, 10))",
            "bench:5:31: dut() is the block under test and takes no argument",
        ),
        (
            "driver(dut(), child = part(\"\"), at = (16, 10))",
            "bench:5:42: `part(\"\")` names no part: it is empty",
        ),
        (
            "driver(dut(), child = 1, at = (16, 10))",
            "bench:5:42: child takes a part, not a number: write `part(\"M1\")`",
        ),
    ] {
        let found = read_bench(&driven(gate)).expect_err("it doesn't read");
        assert_eq!(rendered(&found, &driven(gate), ""), [why], "{gate}");
    }
}

#[test]
fn a_driver_chains_a_gate_of_several_inputs_through_the_one_that_it_names() {
    // A NAND's copies chained through a, the driver's ports the gate's
    // ports, so that the fixture holds the copies' b as it holds the
    // block's, on one net.
    let nand = |b: &str| {
        Schema::new(
            descriptors(),
            "ledare.format_test.TestParameters",
            "ledare.format_test.TestRequirements",
            "ledare.Condition",
            types(),
            &["a", "b", "y", "vdd", "vss"].map(String::from),
        )
        .expect("a NAND's schema")
        .with_port_kinds(
            [
                ("a", "INPUT", "SIGNAL"),
                ("b", b, "SIGNAL"),
                ("y", "OUTPUT", "SIGNAL"),
                ("vdd", "INOUT", "SUPPLY"),
                ("vss", "INOUT", "GROUND"),
            ]
            .map(|(name, direction, role)| {
                (name.to_string(), direction.to_string(), role.to_string())
            }),
        )
    };
    // Each b on the supply, `held` its labels; the copies chained through
    // `cycled` drive the block's input of that name.
    let held = |driver: &str, held: &str| {
        driven(driver).replace(
            "        label(net(\"y\"), at = port(\"DUT.y\")),",
            &format!("        label(net(\"y\"), at = port(\"DUT.y\")),\n{held}"),
        )
    };
    let both = "        label(net(\"vdd\"), at = port(\"XDRIVER.b\")),\n        label(net(\"vdd\"), at = port(\"DUT.b\")),";
    let text = held("driver(dut(), input = \"a\", at = (16, 10))", both);
    let bench = read_bench(&text).expect("it reads");
    crate::print_tests::round_trips_bench(&bench);
    assert_eq!(check_bench(&bench, &nand("INPUT")), Vec::new());
    let Some(element::Kind::Driver(driver)) = &bench.fixtures[0].elements[1].kind else {
        panic!("XDRIVER is a driver");
    };
    assert_eq!(
        driver.input.as_option().map(|input| input.name.as_str()),
        Some("a")
    );
    // The copies' b left open is a port on no net, as the block's would be.
    let open = held(
        "driver(dut(), input = \"a\", at = (16, 10))",
        "        label(net(\"vdd\"), at = port(\"DUT.b\")),",
    );
    assert_eq!(
        rendered(
            &check_bench(&read_bench(&open).expect("it reads"), &nand("INPUT")),
            &open,
            ""
        ),
        [
            "bench:5:9: connection `b` of `XDRIVER` is on no net: connect it with a wire, a label, or a port flag"
        ]
    );
    // Refused: no input named of a gate of two; one that the gate lacks;
    // its output; and a port that isn't an input, where the schema carries
    // its direction.
    for (driver, schema_b, why) in [
        (
            "driver(dut(), at = (16, 10))",
            "INPUT",
            "bench:5:9: XDRIVER chains copies of the block under test through one input, and the block's inputs are a and b: name the one that the copies chain, as input = \"a\"",
        ),
        (
            "driver(dut(), input = \"c\", at = (16, 10))",
            "INPUT",
            "bench:5:9: XDRIVER chains copies of the block under test through c, which isn't among the block's inputs, a and b",
        ),
        (
            "driver(dut(), input = \"vdd\", at = (16, 10))",
            "INPUT",
            "bench:5:9: XDRIVER chains copies of the block under test through vdd, which is a logic gate's supply: its copies chain through one of its inputs, a and b",
        ),
        (
            "driver(dut(), input = \"a\", at = (16, 10))",
            "OUTPUT",
            "bench:5:9: XDRIVER chains copies of the block under test as a logic gate, a an input, b an input, y an output, vdd a supply and vss a ground, and its b is an output",
        ),
    ] {
        let text = held(driver, both);
        let bench = read_bench(&text).expect("it reads");
        assert_eq!(
            rendered(&check_bench(&bench, &nand(schema_b)), &text, ""),
            [why],
            "{driver}"
        );
    }
    // A child of several inputs, chained through b, its copies' a held:
    // the checker reads the child's ports from the schema, and the hooks'
    // stripping of the fixture's geometry keeps the held port's net.
    let child_ports = [
        ("a", "INPUT", "SIGNAL"),
        ("b", "INPUT", "SIGNAL"),
        ("y", "OUTPUT", "SIGNAL"),
        ("vdd", "INOUT", "SUPPLY"),
        ("vss", "INOUT", "GROUND"),
    ]
    .map(|(name, direction, role)| (name.to_string(), direction.to_string(), role.to_string()))
    .to_vec();
    let parent = Schema::new(
        descriptors(),
        "ledare.format_test.TestParameters",
        "ledare.format_test.TestRequirements",
        "ledare.Condition",
        types(),
        &["a", "y", "vdd", "vss"].map(String::from),
    )
    .expect("a gate's schema")
    .with_children([("X1".to_string(), child_ports)]);
    let child = driven("driver(dut(), child = part(\"X1\"), input = \"b\", at = (16, 10))")
        .replace(
            "wire(net(\"src\"), [term(\"VIN.p\"), port(\"XDRIVER.a\")]),",
            "wire(net(\"src\"), [term(\"VIN.p\"), port(\"XDRIVER.b\")]),",
        )
        .replace(
            "        label(net(\"y\"), at = port(\"DUT.y\")),",
            "        label(net(\"y\"), at = port(\"DUT.y\")),\n        label(net(\"vdd\"), at = port(\"XDRIVER.a\")),",
        );
    let read = read_bench(&child).expect("it reads");
    crate::print_tests::round_trips_bench(&read);
    assert_eq!(check_bench(&read, &parent), Vec::new());
    let mut stripped = read.fixtures[0].clone();
    crate::geometry::strip_fixture_geometry(&mut stripped).expect("it strips");
    let held: Vec<(&str, &str)> = stripped
        .labels
        .iter()
        .filter_map(|label| match &label.at {
            Some(crate::model::label::At::Connection(held)) if held.part == "XDRIVER" => {
                Some((held.name.as_str(), label.net.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        held,
        [
            ("a", "vdd"),
            ("b", "src"),
            ("y", "a"),
            ("vdd", "vdd"),
            ("vss", "vss")
        ]
    );
    // A gate of one input may name it, and nothing else.
    let inverter = driven("driver(dut(), input = \"a\", at = (16, 10))");
    let read = read_bench(&inverter).expect("it reads");
    crate::print_tests::round_trips_bench(&read);
    // The input is a string, one of the gate's.
    let found = read_bench(&driven("driver(dut(), input = [\"a\"], at = (16, 10))"))
        .expect_err("it doesn't read");
    assert_eq!(
        rendered(
            &found,
            &driven("driver(dut(), input = [\"a\"], at = (16, 10))"),
            ""
        ),
        ["bench:5:42: input, an input of the gate, is a string, as \"...\""]
    );
}

#[test]
fn a_probe_binds_a_net_inside_the_block_under_test() {
    // By its path, the block's element's name and the net's, joined by a
    // slash; the net inside the block the type's program finds, which the
    // checker can't.
    let levels = "operating_point(buffer, voltages = [net(\"out\")], currents = [source(\"VDD\"), source(\"VIN\")])";
    let probed = |probes: &str| {
        bench_with(
            levels,
            &format!(
                "operating_point(buffer, voltages = [net(\"out\")], currents = [source(\"VDD\"), source(\"VIN\")], probes = {probes})"
            ),
        )
    };
    assert_eq!(probed("[net(\"DUT/mid\")]"), Vec::<String>::new());
    // Its voltage is the instance's by its path inside the instance,
    // beside the nets', a net's name that holds a dot whole.
    let level = "within(levels.voltages[\"out\"]";
    let with_probe = |probe: &str, read: &str| {
        let bench = replaced(
            BENCH,
            levels,
            &format!(
                "operating_point(buffer, voltages = [net(\"out\")], currents = [source(\"VDD\"), source(\"VIN\")], probes = [net(\"{probe}\")])"
            ),
        );
        diagnostics(&bench, &replaced(SPEC, level, read))
    };
    assert_eq!(
        with_probe("DUT/mid", "within(levels.voltages[\"mid\"]"),
        Vec::<String>::new()
    );
    assert_eq!(
        with_probe("DUT/mid", "within(levels.voltages[\"tail\"]"),
        ["spec:23:24: levels.voltages has no \"tail\": its instance reads voltages of out and mid"]
    );
    assert_eq!(
        with_probe("DUT/R1.b", "within(levels.voltages[\"R1.b\"]"),
        Vec::<String>::new()
    );
    assert_eq!(
        with_probe("DUT/R1.b", "within(levels.voltages[\"b\"]"),
        ["spec:23:24: levels.voltages has no \"b\": its instance reads voltages of out and R1.b"]
    );
    // A path inside an instance of the block is its key whole, `X1/mid`.
    assert_eq!(
        with_probe("DUT/X1/mid", "within(levels.voltages[\"X1/mid\"]"),
        Vec::<String>::new()
    );
    // The dotted form is a path of no instance, refused as any other.
    assert_eq!(
        probed("[net(\"DUT.mid\")]"),
        [
            "bench:57:121: DUT.mid isn't inside buffer's block under test, where probes binds a net, a device's terminal or an instance's port inside the block under test, by its path, as net(\"DUT/tail\"), term(\"DUT/M1.g\") or port(\"DUT/X1.out\"): its block under test is DUT"
        ]
    );
    assert_eq!(
        probed("[net(\"mid\")]"),
        [
            "bench:57:121: mid isn't inside buffer's block under test, where probes binds a net, a device's terminal or an instance's port inside the block under test, by its path, as net(\"DUT/tail\"), term(\"DUT/M1.g\") or port(\"DUT/X1.out\"): its block under test is DUT"
        ]
    );
    assert_eq!(
        probed("[net(\"VIN.p\")]"),
        [
            "bench:57:121: VIN.p isn't inside buffer's block under test, where probes binds a net, a device's terminal or an instance's port inside the block under test, by its path, as net(\"DUT/tail\"), term(\"DUT/M1.g\") or port(\"DUT/X1.out\"): its block under test is DUT"
        ]
    );
}

#[test]
fn a_terminal_binds_a_device_s_terminal_inside_the_block_under_test() {
    // By its path, the block's element's name, then at least its device's
    // and its terminal's; the device the runner's planning finds in the
    // block's schematic, which the checker can't.
    let settling = "\"settling\": settling(buffer, source = source(\"VIN\"), samples = [q(\"1 ns\"), q(\"2 ns\")]),";
    let broken = |terminal: &str| {
        bench_with(
            settling,
            &format!(
                "{settling}\n        \"loop\": broken_loop(buffer, broken_at = term(\"{terminal}\")),"
            ),
        )
    };
    assert_eq!(broken("DUT/M1.g"), Vec::<String>::new());
    assert_eq!(broken("DUT/X1/M3.d"), Vec::<String>::new());
    for terminal in ["M1.g", "VIN.p", "VIN/M1.g"] {
        assert_eq!(
            broken(terminal),
            [format!(
                "bench:67:49: {terminal} isn't a terminal inside buffer's block under test, where broken_at binds a MOSFET's drain, gate or source inside the block under test, by its path, as term(\"DUT/M11.g\"): its block under test is DUT"
            )],
            "{terminal}"
        );
    }
    // Of no terminal's form, wherever it would be.
    for terminal in [
        "DUT.M1.g",
        "DUT/M1",
        "DUT/.g",
        "DUT/M1.",
        "DUT//M1.g",
        "DUT/X1/",
    ] {
        let refused = broken(terminal);
        assert_eq!(refused.len(), 1, "{terminal}");
        assert!(
            refused[0].starts_with(&format!(
                "bench:67:49: `term(\"{terminal}\")` names no terminal: "
            )),
            "{refused:?}"
        );
    }
    // A bare name, and a net, are no terminal.
    let bound = |written: &str| {
        bench_with(
            settling,
            &format!("{settling}\n        \"loop\": broken_loop(buffer, broken_at = {written}),"),
        )
    };
    assert_eq!(
        bound("\"DUT/M1.g\""),
        ["bench:67:49: broken_at takes a terminal, not a string: write `term(\"DUT/M1.g\")`"]
    );
    assert_eq!(
        bound("net(\"DUT/M1.g\")"),
        ["bench:67:49: broken_at takes a terminal, and `net(\"DUT/M1.g\")` is a net"]
    );
}

#[test]
fn each_reads_a_map_of_a_measures_figures_apart() {
    // Each key's figure held to the limit, as a measurement of its own
    // labelled by its key in the label's {}.
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, label = \"level\")";
    let with = |expectation: &str| spec_with(level, expectation);
    assert_eq!(
        with("between(each(levels.voltages), q(\"0 V\"), condition().vdd, label = \"{}_voltage\")"),
        Vec::<String>::new()
    );
    assert_eq!(
        with("between(each(levels.voltages), q(\"0 V\"), condition().vdd, label = \"voltage\")"),
        [
            "spec:23:83: voltage: each(...)'s expectations are each labelled by its key in the label's {}, once, as \"{}_voltage\""
        ]
    );
    assert_eq!(
        with("at_most(each(levels.voltages[\"out\"]), condition().vdd, label = \"{}_voltage\")"),
        [
            "spec:23:30: each(...) holds several figures: a path of a measure's result across a map's or a list's elements, as each(curve.linearity), each(curve.current_budget) or each(cycles.cycles[1:].decision_time), each element's figure, or a dict of figures, as each({\"low\": low.dc_gain, \"high\": high.dc_gain})"
        ]
    );
    assert_eq!(
        with("at_most(each(levels.voltages), q(\"1 A\"), label = \"{}_voltage\")"),
        [
            "spec:23:48: {}_voltage's value is in V and its limit in A, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    // It prints as it is written, and reads back.
    let spec = replaced(
        SPEC,
        level,
        "between(each(levels.voltages), q(\"0 V\"), condition().vdd, label = \"{}_voltage\")",
    );
    let formatted = crate::format(&spec, File::Spec).expect("formats");
    assert!(
        formatted.contains(
            "between(each(levels.voltages), q(\"0 V\"), condition().vdd, label = \"{}_voltage\")"
        ),
        "{formatted}"
    );
    let read = read_spec(&formatted).expect("reads");
    assert!(read.tests[0].expectations[3].each);
}

#[test]
fn each_holds_a_written_dicts_figures_apart_in_its_written_order() {
    // Each key's figure, an expression as an expectation's value is, held
    // to the limit as a measurement of its own labelled by its key in the
    // label's {}, the keys in their written order.
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, label = \"level\")";
    let with = |expectation: &str| spec_with(level, expectation);
    let written = "within(each({\"out\": levels.voltages[\"out\"], \"half\": condition().vdd / 2}), condition().vdd / 2, absolute = r().max_offset, label = \"{}_level\")";
    assert_eq!(with(written), Vec::<String>::new());
    assert_eq!(
        with("at_most(each({\"out\": levels.voltages[\"out\"]}), q(\"1 V\"), label = \"level\")"),
        [
            "spec:23:82: level: each(...)'s expectations are each labelled by its key in the label's {}, once, as \"{}_voltage\""
        ]
    );
    // One limit holds every figure, so they are of one dimension.
    assert_eq!(
        with(
            "at_least(each({\"gain\": response.dc_gain, \"out\": levels.voltages[\"out\"]}), r().min_gain, label = \"{}_figure\")"
        ),
        [
            "spec:23:65: {}_figure's figures are of one dimension, as one limit holds them: gain is in V/V and out in V"
        ]
    );
    assert_eq!(
        with(
            "at_most(each({\"out\": levels.voltages[\"out\"]}), q(\"1 A\"), label = \"{}_voltage\")"
        ),
        [
            "spec:23:64: {}_voltage's value is in V and its limit in A, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    // Each key a name, once, and at least one.
    assert_eq!(
        with("at_most(each({}), q(\"1 V\"), label = \"{}_voltage\")"),
        [
            "spec:23:30: each({...}) holds at least one figure, each under its key, as each({\"low\": low.dc_gain, \"high\": high.dc_gain}): it is empty"
        ]
    );
    assert_eq!(
        with(
            "at_most(each({\"Out\": levels.voltages[\"out\"]}), q(\"1 V\"), label = \"{}_voltage\")"
        ),
        [
            "spec:23:31: \"Out\" is no name of each({...})'s figures: a name is a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
        ]
    );
    assert_eq!(
        with(
            "at_most(each({\"out\": levels.voltages[\"out\"], \"out\": q(\"0 V\")}), q(\"1 V\"), label = \"{}_voltage\")"
        ),
        ["spec:23:62: each({...})'s figures has out twice"]
    );
    assert_eq!(
        with(
            "at_most(each({\"out\": levels.voltages[\"out\"]}, {}), q(\"1 V\"), label = \"{}_voltage\")"
        ),
        [
            "spec:23:25: each(...) reads one path of a measure's result across a collection's elements, as each(headroom.voltages) or each(curve.current_budget), or one dict of figures, as each({\"low\": low.dc_gain, \"high\": high.dc_gain})"
        ]
    );
    // It prints as it is written, its keys in their order, and reads back.
    let formatted = crate::format(&replaced(SPEC, level, written), File::Spec).expect("formats");
    assert!(
        formatted
            .contains("each({\"out\": levels.voltages[\"out\"], \"half\": condition().vdd / 2})"),
        "{formatted}"
    );
    let read = read_spec(&formatted).expect("reads");
    let found = &read.tests[0].expectations[3];
    assert!(found.each);
    assert!(found.value.as_option().is_none());
    let keys: Vec<&str> = found
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(keys, ["out", "half"]);
    // A model, as a GUI edits the proto, is one of its forms: entries
    // marked as each's, and no value beside them; and its keys are names.
    let model = |edit: &dyn Fn(&mut Expectation)| {
        let mut spec = read.clone();
        edit(&mut spec.tests[0].expectations[3]);
        crate::structure::spec(&spec)
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(model(&|_| {}), Vec::<String>::new());
    assert_eq!(
        model(&|found| found.each = false),
        [
            "an expectation's entries are each({...})'s figures, which each marks: set each, or state the value"
        ]
    );
    assert_eq!(
        model(&|found| found.value = read.tests[0].expectations[0].value.clone()),
        ["an expectation of each({...})'s figures has its entries for its value: unset the value"]
    );
    assert_eq!(
        model(&|found| found.entries[1].name = "if".to_string()),
        [
            "\"if\" is no name of each({...})'s figures: it is one of Python's own words, which no name can be"
        ]
    );
    assert_eq!(
        model(&|found| {
            found.entries.clear();
        }),
        [
            "each({...}) holds at least one figure, each under its key, as each({\"low\": low.dc_gain, \"high\": high.dc_gain}): it is empty"
        ]
    );
}

#[test]
fn is_true_holds_a_bool_of_a_result_true_or_every_one_across_a_collection() {
    // The Python's expect_true: a condition of a measure's result, or every
    // element's of a path across a collection, its keys as worst's.
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    let with = |expectation: &str| spec_with(kick, expectation);
    for taken in [
        "is_true(step.settled, label = \"settled\")",
        "is_true(worst(step.steps.settled), label = \"settled\")",
        "is_true(worst(step.steps[1:].settled), label = \"settled\")",
        "is_true(worst(step.outputs.settled), label = \"settled\", doc = \"Every output settles.\")",
    ] {
        assert_eq!(with(taken), Vec::<String>::new(), "{taken}");
    }
    let refused = [
        // A figure, not a bool; and a bool, which no other expectation and
        // no expression reads.
        (
            "is_true(step.kick, label = \"kick\")",
            "spec:48:31: kick: step.kick is a figure in V, not a bool, a condition, which is_true holds true",
        ),
        (
            "at_least(step.settled, q(\"1 V\"), label = \"settled\")",
            "spec:48:32: step.settled is a bool, which an expression can't read",
        ),
        // A path, not an expression.
        (
            "is_true(step.kick * 2, label = \"kick\")",
            "spec:48:31: kick: is_true holds a bool of a measure's result true, which a path reads, not an expression: as is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")",
        ),
        // No guideline, never each, worst across a collection alone, its
        // label without {}, and one result's, of the test's measures.
        (
            "is_true(worst(step.steps.settled) , label = \"settled\", holds = \"SUPPLY_WIRING\")",
            "spec:48:67: settled: is_true holds conditions, not figures, and no guideline of the PDK's",
        ),
        (
            "is_true(each(step.steps.settled), label = \"{}_settled\")",
            "spec:48:65: {}_settled: is_true holds every condition true, worst(...), as one measurement naming the first that is false, not each a measurement of its own: as is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")",
        ),
        (
            "is_true(step.steps.settled, label = \"settled\")",
            "spec:48:31: settled: step.steps is a list of messages, of which an expression reads one, as step.steps[0].field, or, as an expectation's value, every one, each(step.steps) or worst(step.steps)",
        ),
        (
            "is_true(worst(step.settled), label = \"settled\")",
            "spec:48:37: settled: worst(...) holds several conditions, a path of a measure's result across a list's or a map's elements to a bool of each, as is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")",
        ),
        (
            "is_true(worst(step.steps.settled), label = \"{}_settled\")",
            "spec:48:66: {}_settled: worst(...)'s expectation is one measurement, which records the key of the first condition that is false beside its label: a label without {}",
        ),
        (
            "is_true(steps.settled, label = \"settled\")",
            "spec:48:31: settled: steps is a population of Monte Carlo samples, and is_true reads one result's conditions",
        ),
        (
            "is_true(nothing.settled, label = \"settled\")",
            "spec:48:31: settled: is_true reads a bool of a measure's result, and the test has no measure nothing: its measures are shifts, step and steps",
        ),
    ];
    for (expectation, why) in refused {
        assert_eq!(with(expectation), [why], "{expectation}");
    }
    // It prints as it is written, and reads back with its flag and its
    // limit, none but true.
    let written = "is_true(worst(step.steps[1:].settled), label = \"settled\")";
    let formatted = crate::format(&replaced(SPEC, kick, written), File::Spec).expect("formats");
    assert!(formatted.contains(written), "{formatted}");
    let read = read_spec(&formatted).expect("reads");
    let found = &read.tests[3].expectations[0];
    assert!(found.every && !found.each);
    assert_eq!(found.limit, Some(expectation::Limit::IsTrue(true)));
}

#[test]
fn a_path_reads_across_one_collection_as_each_or_worst() {
    // A path of a measure's result across a map or a list, or a range of a
    // list's positions, every element's figure, each a measurement of its
    // own (each) or one of the one nearest failing (worst), in its
    // statistics too.
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    let with = |expectation: &str| spec_with(kick, expectation);
    for taken in [
        "at_most(each(step.errors), q(\"0.1 1\"), label = \"{}_error\")",
        "at_most(each(step.errors[1:]), q(\"0.1 1\"), label = \"{}_error\")",
        "at_most(each(step.errors[-1:]), q(\"0.1 1\"), label = \"{}_error\")",
        "at_most(worst(step.errors), q(\"0.1 1\"), label = \"error\")",
        "at_most(each(step.levels), r().max_offset, label = \"{}_level\")",
        "at_most(each(step.outputs.error), q(\"0.1 1\"), label = \"{}_error\")",
        "at_most(each(step.outputs[\"a\"].settling), q(\"1 ns\"), label = \"{}_settling\")",
        "at_most(each(step.steps.settling[0]), q(\"1 ns\"), label = \"{}_settling\")",
        "at_most(each(step.steps[-1].settling[:2]), q(\"1 ns\"), label = \"{}_settling\")",
        "at_most(each(step.groups.level), r().max_offset, label = \"{}_level\")",
        "at_most(each(step.levels / 2), r().max_offset, label = \"{}_half\")",
        // One path twice is one.
        "at_most(each(step.errors + step.errors), q(\"0.1 1\"), label = \"{}_error\")",
        "at_most(each(3 * sigma(steps.levels)), r().max_offset, label = \"{}_3sigma\")",
        "at_most(worst(3 * sigma(steps.errors[1:])), q(\"0.1 1\"), label = \"spread\")",
        "at_most(each(threshold_sensitivity(shifts.levels)), r().max_offset / process().threshold_gradient, label = \"{}_threshold\")",
    ] {
        assert_eq!(with(taken), Vec::<String>::new(), "{taken}");
    }
    let refused = [
        // Across a collection outside an expectation of several.
        (
            "at_most(step.errors, q(\"0.1 1\"), label = \"error\")",
            "spec:48:31: step.errors is a list of quantities, of which an expression reads one, as step.errors[0], or, as an expectation's value, every one, each(step.errors) or worst(step.errors)",
        ),
        (
            "at_most(each({\"a\": step.errors}), q(\"0.1 1\"), label = \"{}_error\")",
            "spec:48:42: step.errors is a list of quantities, of which an expression reads one, as step.errors[0], or, as an expectation's value, every one, each(step.errors) or worst(step.errors)",
        ),
        // Two collections in a path, and two paths across one each.
        (
            "at_most(each(step.outputs.settling), q(\"1 ns\"), label = \"{}_settling\")",
            "spec:48:36: step.outputs.settling is a list of quantities, and the path reads across step.outputs already: a path reads across one collection, every element's figure, as each(curve.linearity) or each(step.outputs.settling[0])",
        ),
        (
            "at_most(each(step.errors * step.outputs.error), q(\"0.1 1\"), label = \"{}_error\")",
            "spec:48:36: each(...) reads one path across one collection, and this reads step.errors and step.outputs.error: each element's figure is named by its key, which two paths would each give",
        ),
        // Two paths across one collection, by their slices or by what they
        // read of each element, each written whole, as the runner reads
        // one path at each key.
        (
            "at_most(each(step.errors[1:] + step.errors[:1]), q(\"0.1 1\"), label = \"{}_error\")",
            "spec:48:36: each(...) reads one path across one collection, and this reads step.errors[1:] and step.errors[:1]: each element's figure is named by its key, which two paths would each give",
        ),
        (
            "at_most(each(step.steps.settling[0] - step.steps.settling[1]), q(\"1 ns\"), label = \"{}_settling\")",
            "spec:48:36: each(...) reads one path across one collection, and this reads step.steps.settling[0] and step.steps.settling[1]: each element's figure is named by its key, which two paths would each give",
        ),
        // A map has no order to slice; a slice, no step.
        (
            "at_most(each(step.levels[1:]), r().max_offset, label = \"{}_level\")",
            "spec:48:36: step.levels is a map, which is read by its key, a string, as step.levels[\"VDD\"], and has no order of its own to read a position or a range of",
        ),
        (
            "at_most(each(step.errors[::2]), q(\"0.1 1\"), label = \"{}_error\")",
            "spec:48:50: a slice takes a range of a list's positions, as cycles[1:], without a step",
        ),
        // A position of what is no list, a key of a list, a position
        // that is no integer, and a named list's element by its position.
        (
            "at_most(step.kick[0], r().max_offset, label = \"kick\")",
            "spec:48:31: step.kick is a quantity, no map or list, of which no element is read",
        ),
        (
            "at_most(step.errors[\"a\"], q(\"0.1 1\"), label = \"error\")",
            "spec:48:31: step.errors is a list, which is read by its position, an integer, as step.errors[0], not by a key",
        ),
        (
            "at_most(step.errors[1.5], q(\"0.1 1\"), label = \"error\")",
            "spec:48:43: a map is read by its key, a string, as currents[\"VDD\"], and a list by its position, an integer, as error[0], or by a range of them, as cycles[1:]",
        ),
        (
            "at_most(step.groups[0].level, r().max_offset, label = \"level\")",
            "spec:48:31: step.groups is a list of messages each named by its name, of which an expression reads one by its name, as step.groups[\"...\"], not by its position",
        ),
        // worst's one measurement names no key in its label.
        (
            "at_most(worst(step.errors), q(\"0.1 1\"), label = \"{}_error\")",
            "spec:48:71: {}_error: worst(...)'s expectation is one measurement, which records the key of the figure nearest failing beside its label: a label without {}, as \"current_budget\"",
        ),
        // A value of several that reads across nothing, worst of a dict,
        // and across what isn't a measure's result.
        (
            "at_most(each(step.kick), r().max_offset, label = \"{}_kick\")",
            "spec:48:36: each(...) holds several figures: a path of a measure's result across a map's or a list's elements, as each(curve.linearity), each(curve.current_budget) or each(cycles.cycles[1:].decision_time), each element's figure, or a dict of figures, as each({\"low\": low.dc_gain, \"high\": high.dc_gain})",
        ),
        (
            "at_most(worst({\"a\": step.kick}), r().max_offset, label = \"kick\")",
            "spec:48:31: worst(...) reads one path of a measure's result across a collection's elements, as worst(curve.current_budget) or worst(cycles.cycles[1:].decision_time)",
        ),
        (
            "at_most(each(p().steps), q(\"1 V\"), label = \"{}_step\")",
            "spec:48:36: p().steps is a list of quantities, of which an expression reads one, as p().steps[0]",
        ),
        // A population is read through a statistic, across it too; and
        // the limit is of the elements' dimension.
        (
            "at_most(each(steps.levels), r().max_offset, label = \"{}_level\")",
            "spec:48:36: steps is a population of Monte Carlo samples: an expression reads a statistic of its figures, as sigma(steps.levels)",
        ),
        (
            "at_most(each(step.levels), q(\"1 A\"), label = \"{}_level\")",
            "spec:48:50: {}_level's value is in V and its limit in A, two dimensions: hold a figure to a limit of its own dimension",
        ),
    ];
    for (expectation, why) in refused {
        assert_eq!(with(expectation), [why], "{expectation}");
    }
    // It prints as it is written, and reads back with its flag.
    let written = "at_most(worst(step.steps[-1].settling[1:]), q(\"1 ns\"), label = \"settling\")";
    let formatted = crate::format(&replaced(SPEC, kick, written), File::Spec).expect("formats");
    assert!(formatted.contains(written), "{formatted}");
    let read = read_spec(&formatted).expect("reads");
    let found = &read.tests[3].expectations[0];
    assert!(found.every && !found.each);
    assert_eq!(found.value.text, "step.steps[-1].settling[1:]");
    // A model, as a GUI edits the proto, is one form, not both.
    let mut both = read.clone();
    both.tests[3].expectations[0].each = true;
    let messages: Vec<String> = crate::structure::spec(&both)
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(
        messages,
        [
            "an expectation's value is each(...)'s figures or worst(...)'s, not both: unset each or every"
        ]
    );
}

#[test]
fn a_limit_of_each_keys_own_reads_across_a_collection_as_the_value_does() {
    // Each key's bound its own, of a path of a measure's result across a
    // collection, whose keys the runner holds to the value's.
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    let with = |expectation: &str| spec_with(kick, expectation);
    for taken in [
        "at_most(each(step.levels), each(step.levels), label = \"{}_level\")",
        "within(each(step.levels), each(step.levels), relative = 0.1, label = \"{}_level\")",
        "within(each(step.levels), each(step.levels), absolute = q(\"0.001 V\"), label = \"{}_level\")",
        "between(each(step.errors), q(\"0 1\"), each(step.errors * 2), label = \"{}_error\")",
        "at_most(each({\"a\": step.kick}), each(step.levels), label = \"{}_level\")",
    ] {
        assert_eq!(with(taken), Vec::<String>::new(), "{taken}");
    }
    let refused = [
        // Of an expectation whose value isn't each(...)'s.
        (
            "at_most(step.kick, each(step.levels), label = \"kick\")",
            "spec:48:69: a limit of each key's own, each(...), is the limit of an expectation whose value is each(...), each key's bound its own: write each(...) for the value too, or a bound for every key",
        ),
        (
            "at_most(worst(step.errors), each(step.errors), label = \"error\")",
            "spec:48:78: a limit of each key's own, each(...), is the limit of an expectation whose value is each(...), each key's bound its own: write each(...) for the value too, or a bound for every key",
        ),
        // Reading across nothing, or two paths, or of a dict.
        (
            "at_most(each(step.levels), each(r().max_offset), label = \"{}_level\")",
            "spec:48:55: a limit of each key's own is each(...) of a path of a measure's result across a collection with the value's keys, as within(each(point.ratios), each(point.weights), relative = r().max_ratio_error, label = \"ratio_{}\")",
        ),
        (
            "at_most(each(step.levels), each(step.levels + step.groups.level), label = \"{}_level\")",
            "spec:48:55: a limit of each key's own reads one path across one collection, and this reads step.groups.level and step.levels: each key's bound is named by its key, which two paths would each give",
        ),
        (
            "at_most(each(step.levels), each({\"a\": q(\"1 V\")}), label = \"{}_level\")",
            "spec:48:50: a limit of each key's own is each(...) of a path of a measure's result across a collection with the value's keys, as within(each(point.ratios), each(point.weights), relative = r().max_ratio_error, label = \"ratio_{}\")",
        ),
        // Of the value's dimension, a quantity, as every limit is.
        (
            "at_most(each(step.levels), each(step.errors), label = \"{}_level\")",
            "spec:48:55: {}_level's value is in V and its limit in 1, two dimensions: hold a figure to a limit of its own dimension",
        ),
    ];
    for (expectation, why) in refused {
        assert_eq!(with(expectation), [why], "{expectation}");
    }
    // It prints as it is written, and reads back with its flag.
    let written =
        "within(each(step.levels), each(step.levels), relative = 0.1, label = \"{}_level\")";
    let formatted = crate::format(&replaced(SPEC, kick, written), File::Spec).expect("formats");
    assert!(formatted.contains(written), "{formatted}");
    let read = read_spec(&formatted).expect("reads");
    let found = &read.tests[3].expectations[0];
    let Some(expectation::Limit::Within(tolerance)) = &found.limit else {
        panic!("a band");
    };
    let Some((crate::Band::Relative, fraction)) = crate::band(tolerance) else {
        panic!("a relative band");
    };
    assert!(tolerance.target.each && !fraction.each);
    assert_eq!(tolerance.target.text, "step.levels");
    // A model, as a GUI edits the proto, marks a bound of each key's own
    // in an each(...) expectation's limit alone.
    let mut elsewhere = read.clone();
    elsewhere.tests[3].expectations[0]
        .value
        .get_or_insert_default()
        .each = true;
    let messages: Vec<String> = crate::structure::spec(&elsewhere)
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(messages, [crate::names::EACH_LIMIT_ALONE]);
}

#[test]
fn a_limit_reads_a_measures_figure_through_a_key_or_a_position() {
    // Every bound of every limit form accepts a measure's figure through a
    // map's key, a list's position, or both, and layout().coupling through
    // its keys, matching what the runner evaluates.
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    let with = |expectation: &str| spec_with(kick, expectation);
    for taken in [
        "at_least(step.levels[\"a\"], step.levels[\"b\"], label = \"at_least_map\")",
        "at_most(step.errors[0], step.errors[1], label = \"at_most_list\")",
        "between(step.errors[1], step.errors[0], step.errors[2], label = \"between_list\")",
        "within(step.outputs[\"a\"].settling[1], step.outputs[\"a\"].settling[0], absolute = step.steps[0].settling[0], label = \"within_nested\")",
        "within(step.levels[\"a\"], step.levels[\"b\"], relative = step.errors[0], label = \"relative_list\")",
        "within(each(step.levels), each(step.levels), relative = step.outputs[\"a\"].error, label = \"{}_each_rel\")",
        "at_most(layout().coupling[\"ibias\"][\"outa\"], layout().coupling[\"ibias\"][\"outb\"], label = \"coupling_limit\")",
    ] {
        assert_eq!(with(taken), Vec::<String>::new(), "{taken}");
    }
}

#[test]
fn sum_adds_the_figures_of_a_path_across_a_collection_the_layouts_coupling_too() {
    // One measurement, of the figures' sum, of a path of a measure's result
    // across a collection or of the layout's coupling into a sensitive net,
    // by aggressor, which each(...) and worst(...) read across too.
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    let with = |expectation: &str| spec_with(kick, expectation);
    for taken in [
        "at_most(sum(step.levels), r().max_offset, label = \"levels\")",
        "at_most(sum(abs(step.errors[1:])), q(\"1 1\"), label = \"errors\")",
        "at_most(sum(abs(layout().coupling[\"ibias\"])), q(\"1 fF\"), label = \"ibias_coupling\")",
        "at_most(layout().coupling[\"ibias\"][\"outa\"], q(\"1 fF\"), label = \"outa\")",
        "at_most(each(layout().coupling[\"ibias\"]), q(\"1 fF\"), label = \"{}_coupling\")",
        "at_most(worst(layout().coupling[\"ibias\"]), q(\"1 fF\"), label = \"coupling\")",
    ] {
        assert_eq!(with(taken), Vec::<String>::new(), "{taken}");
    }
    let refused = [
        // One measurement, whose label names no key.
        (
            "at_most(sum(step.levels), r().max_offset, label = \"{}_levels\")",
            "spec:48:73: {}_levels: sum(...)'s expectation is one measurement, of its figures' sum: a label without {}, as \"ibias_coupling\"",
        ),
        // Across nothing, two paths, a dict, or a statistic of samples.
        (
            "at_most(sum(step.kick), r().max_offset, label = \"kick\")",
            "spec:48:35: sum(...) adds several figures: a path across a map's or a list's elements, of a measure's result or of the layout's coupling into a net, as sum(abs(layout().coupling[\"ibias\"])) or sum(curve.current_budget), each element's figure, or an expression of it",
        ),
        (
            "at_most(sum(step.levels + step.groups.level), r().max_offset, label = \"levels\")",
            "spec:48:35: sum(...) reads one path across one collection, and this reads step.groups.level and step.levels: each element's figure is named by its key, which two paths would each give",
        ),
        (
            "at_most(sum({\"a\": step.kick}), r().max_offset, label = \"kick\")",
            "spec:48:31: sum(...) adds the figures of one path across a collection's elements, or of an expression of it, as sum(abs(layout().coupling[\"ibias\"])) or sum(curve.current_budget)",
        ),
        (
            "at_most(sum(3 * sigma(steps.levels)), r().max_offset, label = \"levels\")",
            "spec:48:35: sum(...) adds quantities, and this is a statistic of Monte Carlo samples, an estimate, which it doesn't add: hold each element's statistic to the limit apart, each(...)",
        ),
        // The layout's coupling: a net's, a map by aggressor, read across
        // in a value of several alone; the map of nets read by a net's
        // name; of F.
        (
            "at_most(layout().coupling[\"ibias\"], q(\"1 fF\"), label = \"coupling\")",
            "spec:48:31: layout().coupling[\"ibias\"] is a map by aggressor, read across in an expectation's value, sum(abs(layout().coupling[\"ibias\"])), each(...) or worst(...), or one aggressor's, layout().coupling[\"ibias\"][\"outa\"]",
        ),
        (
            "at_most(layout().coupling, q(\"1 fF\"), label = \"coupling\")",
            "spec:48:31: layout().coupling is a map by the sensitive nets of the block's schematic, each a map by aggressor of the capacitance that the extracted block's wiring couples into the net, in F: read a net's across its aggressors, sum(abs(layout().coupling[\"ibias\"])), or one aggressor's, layout().coupling[\"ibias\"][\"outa\"]",
        ),
        (
            "at_most(sum(layout().coupling[\"ibias\"]), q(\"1 V\"), label = \"coupling\")",
            "spec:48:64: coupling's value is in F and its limit in V, two dimensions: hold a figure to a limit of its own dimension",
        ),
    ];
    for (expectation, why) in refused {
        assert_eq!(with(expectation), [why], "{expectation}");
    }
    // It prints as it is written, and reads back with its flag.
    let written =
        "at_most(sum(abs(layout().coupling[\"ibias\"])), q(\"1 fF\"), label = \"ibias_coupling\")";
    let formatted = crate::format(&replaced(SPEC, kick, written), File::Spec).expect("formats");
    assert!(formatted.contains(written), "{formatted}");
    let read = read_spec(&formatted).expect("reads");
    let found = &read.tests[3].expectations[0];
    assert!(found.sum && !found.each && !found.every);
    assert_eq!(found.value.text, "abs(layout().coupling[\"ibias\"])");
    // A model, as a GUI edits the proto, is one form, not two.
    let mut both = read.clone();
    both.tests[3].expectations[0].every = true;
    let messages: Vec<String> = crate::structure::spec(&both)
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(
        messages,
        [
            "an expectation's value is sum(...)'s one figure, or each(...)'s or worst(...)'s several, not both: unset sum, or each and every"
        ]
    );
}

#[test]
fn greatest_least_and_peak_to_peak_reduce_a_collection_to_one_figure() {
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    let with = |expectation: &str| spec_with(kick, expectation);
    // Accepted across maps, lists, slices, repeated named messages, layout
    // coupling, expressions of an element, levels and absolute temperatures.
    for taken in [
        "at_most(greatest(step.levels), r().max_offset, label = \"high_level\")",
        "at_least(least(step.levels), q(\"0 V\"), label = \"low_level\")",
        "at_most(peak_to_peak(step.levels), r().max_offset, label = \"level_spread\")",
        "at_most(greatest(abs(step.errors[1:])), q(\"1 1\"), label = \"high_error\")",
        "at_least(least(step.errors[1:]), q(\"-1 1\"), label = \"low_error\")",
        "at_most(peak_to_peak(step.errors[1:]), q(\"1 1\"), label = \"error_spread\")",
        "at_most(greatest(step.groups.level), r().max_offset, label = \"group_high\")",
        "at_most(peak_to_peak(step.steps[-1].settling[1:]), q(\"1 ns\"), label = \"settling_spread\")",
        "at_most(greatest(abs(layout().coupling[\"ibias\"])), q(\"1 fF\"), label = \"max_coupling\")",
        "at_most(least(abs(layout().coupling[\"ibias\"])), q(\"1 fF\"), label = \"min_coupling\")",
        "at_most(peak_to_peak(layout().coupling[\"ibias\"]), q(\"1 fF\"), label = \"coupling_spread\")",
        // greatest and least keep their operand's unit (levels and degC).
        "at_most(greatest(to(step.levels, \"dBV\")), q(\"0 dBV\"), label = \"high_dbv\")",
        "at_least(least(to(step.levels, \"dBV\")), q(\"-20 dBV\"), label = \"low_dbv\")",
        "at_most(greatest(condition().temperature + step.errors * q(\"1 K\")), q(\"85 degC\"), label = \"high_temp\")",
        "at_least(least(condition().temperature + step.errors * q(\"1 K\")), q(\"-40 degC\"), label = \"low_temp\")",
        // peak_to_peak is typed by difference_unit: K for degC.
        "at_most(peak_to_peak(condition().temperature + step.errors * q(\"1 K\")), q(\"5 K\"), label = \"temp_spread\")",
        "within(peak_to_peak(condition().temperature + step.errors * q(\"1 K\")), q(\"5 K\"), relative = 0.1, label = \"temp_spread\")",
        // Guidelines: SUPPLY_WIRING accepts a voltage reduction.
        "at_most(greatest(step.levels), r().max_offset, label = \"drop\", holds = \"SUPPLY_WIRING\")",
        "at_most(peak_to_peak(step.levels), r().max_offset, label = \"drop\", holds = \"SUPPLY_WIRING\")",
    ] {
        assert_eq!(with(taken), Vec::<String>::new(), "{taken}");
    }
    let refused = [
        // A peak-to-peak of levels, which compose by ratio.
        (
            "at_most(peak_to_peak(to(step.levels, \"dBV\")), q(\"3 dB\"), label = \"dbv_spread\")",
            "spec:48:44: peak_to_peak(...) is the greatest less the least, and levels, as in dBV, compose by ratio: greatest_to_least_ratio(...) is the greatest over the least, a gain in dB",
        ),
        (
            "at_most(sum(to(step.levels, \"dBV\")), q(\"3 dBV\"), label = \"dbv_sum\")",
            "spec:48:35: sum(...) adds, and levels, as in dBV, have no sum: their values add in V, sum(to(x, \"V\"))",
        ),
        // One measurement, whose label names no key.
        (
            "at_most(greatest(step.levels), r().max_offset, label = \"{}_levels\")",
            "spec:48:78: {}_levels: greatest(...)'s expectation is one measurement, of its figures' greatest figure: a label without {}, as \"spread\"",
        ),
        (
            "at_most(least(step.levels), r().max_offset, label = \"{}_levels\")",
            "spec:48:75: {}_levels: least(...)'s expectation is one measurement, of its figures' least figure: a label without {}, as \"spread\"",
        ),
        (
            "at_most(peak_to_peak(step.levels), r().max_offset, label = \"{}_levels\")",
            "spec:48:82: {}_levels: peak_to_peak(...)'s expectation is one measurement, of its figures' peak-to-peak spread: a label without {}, as \"spread\"",
        ),
        // Across nothing, two paths, a dict, wrong arity, keywords, or an estimate.
        (
            "at_most(greatest(step.kick), r().max_offset, label = \"kick\")",
            "spec:48:40: greatest(...) reduces several figures: a path across a map's or a list's elements, of a measure's result or of the layout's coupling into a net, as greatest(curve.current_budget) or greatest(cycles.cycles[1:].decision_time), each element's figure, or an expression of it",
        ),
        (
            "at_most(least(step.kick), r().max_offset, label = \"kick\")",
            "spec:48:37: least(...) reduces several figures: a path across a map's or a list's elements, of a measure's result or of the layout's coupling into a net, as least(curve.current_budget) or least(cycles.cycles[1:].decision_time), each element's figure, or an expression of it",
        ),
        (
            "at_most(peak_to_peak(step.kick), r().max_offset, label = \"kick\")",
            "spec:48:44: peak_to_peak(...) reduces several figures: a path across a map's or a list's elements, of a measure's result or of the layout's coupling into a net, as peak_to_peak(curve.current_budget) or peak_to_peak(cycles.cycles[1:].decision_time), each element's figure, or an expression of it",
        ),
        (
            "at_most(greatest(step.levels + step.groups.level), r().max_offset, label = \"levels\")",
            "spec:48:40: greatest(...) reads one path across one collection, and this reads step.groups.level and step.levels: each element's figure is named by its key, which two paths would each give",
        ),
        (
            "at_most(greatest({\"a\": step.kick}), r().max_offset, label = \"kick\")",
            "spec:48:31: greatest(...) takes the greatest of the figures of one path across a collection's elements, or of an expression of it, as greatest(abs(cycles.cycles[1:].kickback)) or greatest(curve.current_budget)",
        ),
        (
            "at_most(least(step.levels, step.levels), r().max_offset, label = \"kick\")",
            "spec:48:31: least(...) takes the least of the figures of one path across a collection's elements, or of an expression of it, as least(cycles.cycles[1:].kickback) or least(curve.current_budget)",
        ),
        (
            "at_most(peak_to_peak(step.levels, over = \"temperature\"), r().max_offset, label = \"kick\")",
            "spec:48:44: peak_to_peak(...) over the test's conditions reduces one figure at each condition, and step.levels reads across a collection: reduce the collection first, in a derived value, as kick := greatest(step.levels), and reduce that over the conditions, one reduction an expression",
        ),
        (
            "at_most(greatest(3 * sigma(steps.levels)), r().max_offset, label = \"levels\")",
            "spec:48:40: greatest(...) reduces quantities across a collection, and this is a statistic of Monte Carlo samples, an estimate, which it doesn't reduce: hold each element's statistic to the limit apart, each(...)",
        ),
        (
            "at_most(least(mean(steps.levels)), r().max_offset, label = \"levels\")",
            "spec:48:37: least(...) reduces quantities across a collection, and this is a statistic of Monte Carlo samples, an estimate, which it doesn't reduce: hold each element's statistic to the limit apart, each(...)",
        ),
        (
            "at_most(peak_to_peak(sigma(steps.levels)), r().max_offset, label = \"levels\")",
            "spec:48:44: peak_to_peak(...) reduces quantities across a collection, and this is a statistic of Monte Carlo samples, an estimate, which it doesn't reduce: hold each element's statistic to the limit apart, each(...)",
        ),
        // peak_to_peak unit checking: a level's peak-to-peak is refused,
        // whatever its limit.
        (
            "at_most(peak_to_peak(to(step.levels, \"dBV\")), q(\"1 dBV\"), label = \"spread\")",
            "spec:48:44: peak_to_peak(...) is the greatest less the least, and levels, as in dBV, compose by ratio: greatest_to_least_ratio(...) is the greatest over the least, a gain in dB",
        ),
        (
            "at_most(peak_to_peak(to(step.levels, \"dBV\")), q(\"1 V\"), label = \"spread\")",
            "spec:48:44: peak_to_peak(...) is the greatest less the least, and levels, as in dBV, compose by ratio: greatest_to_least_ratio(...) is the greatest over the least, a gain in dB",
        ),
        (
            "at_most(peak_to_peak(condition().temperature + step.errors * q(\"1 K\")), q(\"5 degC\"), label = \"spread\")",
            "spec:48:95: spread's value is in K and its limit in degC, two dimensions: hold a figure to a limit of its own dimension",
        ),
        (
            "at_most(greatest(step.errors[1:]), q(\"1 1\"), label = \"drop\", holds = \"SUPPLY_WIRING\")",
            "spec:48:92: drop holds a supply's wiring, which only a drop of a supply or ground holds, in V, and this is in 1",
        ),
        (
            "at_most(greatest(step.levels), r().max_offset, label = \"spread\", holds = \"RESISTOR_SIZE\")",
            "spec:48:96: spread holds resistors' size, which only a spread of Monte Carlo samples holds, a standard deviation's bound, sigma(...), scaled, multiplied, divided, converted or its absolute value, and not shifted",
        ),
        // Refused in is_true.
        (
            "is_true(greatest(step.steps.settled), label = \"settled\")",
            "spec:48:69: settled: is_true holds every condition true, worst(...), not a reduction of figures, greatest(...): as is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")",
        ),
        (
            "is_true(least(step.steps.settled), label = \"settled\")",
            "spec:48:66: settled: is_true holds every condition true, worst(...), not a reduction of figures, least(...): as is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")",
        ),
        (
            "is_true(peak_to_peak(step.steps.settled), label = \"settled\")",
            "spec:48:73: settled: is_true holds every condition true, worst(...), not a reduction of figures, peak_to_peak(...): as is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")",
        ),
        // Refused inside arithmetic, another reduction, a statistic or a limit.
        (
            "at_most(2 * greatest(step.levels), r().max_offset, label = \"levels\")",
            "spec:48:35: greatest(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
        (
            "at_most(abs(least(step.levels)), r().max_offset, label = \"levels\")",
            "spec:48:35: least(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
        (
            "at_most(step.kick, peak_to_peak(step.levels), label = \"kick\")",
            "spec:48:42: peak_to_peak(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
        (
            "at_most(greatest(least(step.levels)), r().max_offset, label = \"levels\")",
            "spec:48:40: least(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
        (
            "at_most(each(greatest(step.levels)), r().max_offset, label = \"{}_levels\")",
            "spec:48:36: greatest(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
        (
            "at_most(worst(peak_to_peak(step.levels)), r().max_offset, label = \"levels\")",
            "spec:48:37: peak_to_peak(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
        (
            "at_most(sigma(greatest(steps.levels)), r().max_offset, label = \"levels\")",
            "spec:48:37: greatest(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
        (
            "at_most(sum(step.levels) + q(\"1 V\"), r().max_offset, label = \"levels\")",
            "spec:48:31: sum(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
    ];
    for (expectation, why) in refused {
        assert_eq!(with(expectation), [why], "{expectation}");
    }
    // Also refused in a formula.
    let in_formula = format!("spread = peak_to_peak(q(\"1 V\"))\n\n{SPEC}");
    assert_eq!(
        diagnostics(BENCH, &in_formula),
        [
            "spec:1:10: peak_to_peak(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula"
        ]
    );
    // Stick's rule: the names are not reserved as measure names.
    let named_measure = SPEC
        .replace("levels := bench().levels", "greatest := bench().levels")
        .replace("levels.currents", "greatest.currents")
        .replace("levels.voltages", "greatest.voltages");
    assert_eq!(diagnostics(BENCH, &named_measure), Vec::<String>::new());
    // Each prints as it is written and reads back with its own flag.
    for (written, expected_flags) in [
        (
            "at_most(greatest(step.levels), r().max_offset, label = \"high_level\")",
            (true, false, false),
        ),
        (
            "at_least(least(step.levels), q(\"0 V\"), label = \"low_level\")",
            (false, true, false),
        ),
        (
            "at_most(peak_to_peak(step.levels), r().max_offset, label = \"level_spread\")",
            (false, false, true),
        ),
    ] {
        let formatted = crate::format(&replaced(SPEC, kick, written), File::Spec).expect("formats");
        assert!(formatted.contains(written), "{formatted}");
        let read = read_spec(&formatted).expect("reads");
        let found = &read.tests[3].expectations[0];
        assert_eq!(
            (found.greatest, found.least, found.peak_to_peak),
            expected_flags
        );
        assert!(!found.each && !found.every && !found.sum);
        assert_eq!(found.value.text, "step.levels");
    }
    // A model, as a GUI edits the proto, holds at most one collection form
    // and no entries beside greatest/least/peak_to_peak.
    let base = read_spec(&replaced(
        SPEC,
        kick,
        "at_most(greatest(step.levels), r().max_offset, label = \"high_level\")",
    ))
    .expect("reads");
    let mut two = base.clone();
    two.tests[3].expectations[0].least = true;
    assert_eq!(
        crate::structure::spec(&two)
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>(),
        [
            "an expectation's value takes at most one collection form, not greatest and least: keep one"
        ]
    );
    let mut with_entries = base;
    with_entries.tests[3].expectations[0]
        .entries
        .push(crate::model::Binding {
            name: "a".to_string(),
            value: crate::model::Expression {
                text: "step.kick".to_string(),
                ..Default::default()
            }
            .into(),
            ..Default::default()
        });
    assert_eq!(
        crate::structure::spec(&with_entries)
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>(),
        [
            "greatest(...) reads a path across a collection, its value, and no entries: unset the entries"
        ]
    );
}

#[test]
fn a_repeated_quantity_takes_a_list_of_the_blocks_whole() {
    let samples = "samples = [q(\"1 ns\"), q(\"2 ns\")]";
    let with = |new: &str| bench_with(samples, new);
    // A list of quantities of its dimension, wherever the path reaches it;
    // a list of exact lengths, of length.
    for written in [
        "samples = r().sample_times",
        "samples = r().windows[\"fast\"].times",
        "samples = r().sample_times, widths = p().lengths",
    ] {
        assert_eq!(with(written), Vec::<String>::new(), "{written}");
    }
    for (written, why) in [
        (
            "samples = p().steps",
            "bench:66:72: samples is a list of quantities of dimension s, and p().steps is of V",
        ),
        (
            "samples = r().sample_times, widths = r().sample_times",
            "bench:66:99: widths is a list of quantities of dimension m, and r().sample_times is of s",
        ),
        // A figure of another dimension isn't suggested as a list of one,
        // which would be refused too.
        (
            "samples = r().max_offset",
            "bench:66:72: r().max_offset is one figure, in V, no list: samples is a list of quantities of dimension s, a list of the block's whole, as r().plates, or a list of expressions, as [q(\"1 s\")]",
        ),
        (
            "samples = r().sample_times[0]",
            "bench:66:72: r().sample_times[0] is one figure, no list: a list parameter takes it as a list of one expression, [r().sample_times[0]]",
        ),
        (
            "samples = r().sample_times[1:]",
            "bench:66:72: r().sample_times is a list, of which a list parameter takes no range: it takes a list of quantities, exact lengths or numbers whole, its path alone, or a list of expressions",
        ),
        // A map read by a position, or a range, is no list either, and no
        // element of it is suggested, which may be of another dimension.
        (
            "samples = p().levels[0]",
            "bench:66:72: p().levels is a map of quantities, which a list parameter doesn't take whole: it takes a list of quantities, exact lengths or numbers whole, as r().plates, or a list of expressions",
        ),
        (
            "samples = r().windows[0].times",
            "bench:66:72: r().windows is a map of messages, which a list parameter doesn't take whole: it takes a list of quantities, exact lengths or numbers whole, as r().plates, or a list of expressions",
        ),
        (
            "samples = p().levels",
            "bench:66:72: p().levels is a map of quantities, which a list parameter doesn't take whole: it takes a list of quantities, exact lengths or numbers whole, as r().plates, or a list of expressions",
        ),
        (
            "samples = r().windows",
            "bench:66:72: r().windows is a map of messages, which a list parameter doesn't take whole: it takes a list of quantities, exact lengths or numbers whole, as r().plates, or a list of expressions",
        ),
        (
            "samples = r().windows.times",
            "bench:66:72: r().windows is a map of messages, which a list parameter doesn't take whole: it takes a list of quantities, exact lengths or numbers whole, as r().plates, or a list of expressions",
        ),
        (
            "samples = r().sample_times * 2",
            "bench:66:72: samples is a list of quantities of dimension s: write it as a list of expressions, as samples = [q(\"1 s\")], or as a list of the block's whole, its path alone, as samples = r().plates",
        ),
        (
            "samples = condition().vdd",
            "bench:66:72: samples is a list of quantities of dimension s: write it as a list of expressions, as samples = [q(\"1 s\")], or as a list of the block's whole, its path alone, as samples = r().plates",
        ),
        // A key that the file escapes is written again so that it reads
        // back.
        (
            "samples = r().windows[\"\\x07\"].times[0]",
            "bench:66:72: r().windows[\"\\u0007\"].times[0] is one figure, no list: a list parameter takes it as a list of one expression, [r().windows[\"\\u0007\"].times[0]]",
        ),
        (
            "samples = r().missing",
            "bench:66:72: r() has no field missing: its fields are load, min_gain, min_phase_margin, max_offset, max_area, anything, sample_times, windows, codes, fractions, min_gain_db and max_power",
        ),
    ] {
        assert_eq!(with(written), [why], "{written}");
    }
    // The rewrite that it suggests reads, and checks.
    assert_eq!(
        with("samples = [r().windows[\"\\u0007\"].times[0]]"),
        Vec::<String>::new()
    );
}

#[test]
fn a_repeated_quantity_is_a_list_of_expressions() {
    let samples = "samples = [q(\"1 ns\"), q(\"2 ns\")]";
    let with = |new: &str| bench_with(samples, new);
    assert_eq!(with("samples = []"), Vec::<String>::new());
    for (written, why) in [
        (
            "samples = [q(\"1 V\")]",
            "bench:66:73: samples is of dimension s, and this is in V",
        ),
        (
            "samples = q(\"1 ns\")",
            "bench:66:72: samples is a list of quantities of dimension s: write it as a list of expressions, as samples = [q(\"1 s\")], or as a list of the block's whole, its path alone, as samples = r().plates",
        ),
        (
            "samples = [\"VIN\", q(\"1 ns\")]",
            "bench:66:72: samples is a list of references, as [source(\"VDD\")], or of expressions, as [q(\"1 ns\")], not of both",
        ),
    ] {
        assert_eq!(with(written), [why], "{written}");
    }
    let read = read_bench(BENCH).expect("reads");
    let settling = &read.measurements[4];
    let Some(argument::Value::Expressions(samples)) = &settling.arguments[1].value else {
        panic!("samples is a list of expressions");
    };
    let texts: Vec<&str> = samples
        .values
        .iter()
        .map(|value| value.text.as_str())
        .collect();
    assert_eq!(texts, ["q(\"1 ns\")", "q(\"2 ns\")"]);
}

#[test]
fn an_expression_reads_an_element_of_a_list_of_numbers_and_a_list_takes_one_whole() {
    let samples = "samples = [q(\"1 ns\"), q(\"2 ns\")]";
    let with = |new: &str| bench_with(samples, new);
    // An element by its position, a number, from the end where negative;
    // a list of them whole, of numbers, into a list of numbers or of
    // integers, whose range the runner holds each to where it binds it.
    for written in [
        "codes = [r().codes[0], 2], samples = [r().fractions[-1] * q(\"1 ns\")]",
        "codes = r().codes",
        "weights = r().fractions",
        "weights = r().codes",
        "codes = r().fractions",
        "samples = r().sample_times, weights = []",
    ] {
        assert_eq!(with(written), Vec::<String>::new(), "{written}");
    }
    for (written, why) in [
        (
            "samples = [r().codes[\"a\"] * q(\"1 ns\")]",
            "bench:66:73: r().codes is a list, which is read by its position, an integer, as r().codes[0], not by a key",
        ),
        (
            "samples = [r().codes * q(\"1 ns\")]",
            "bench:66:73: r().codes is a list of numbers, of which an expression reads one by its position, as r().codes[0]",
        ),
        (
            "samples = [r().codes[1:] * q(\"1 ns\")]",
            "bench:66:73: r().codes is a list of numbers, of which an expression reads one by its position, as r().codes[0]",
        ),
        (
            "samples = [r().codes[0].x * q(\"1 ns\")]",
            "bench:66:73: r().codes[0] is a number, which has no fields",
        ),
        (
            "codes = r().sample_times",
            "bench:66:70: codes is a list of uint32s, whole numbers, and r().sample_times is of s",
        ),
        (
            "samples = r().codes",
            "bench:66:72: samples is a list of quantities of dimension s, and r().codes is of 1",
        ),
        (
            "codes = r().codes[0]",
            "bench:66:70: r().codes[0] is one figure, no list: a list parameter takes it as a list of one expression, [r().codes[0]]",
        ),
        (
            "codes = r().max_offset",
            "bench:66:70: r().max_offset is one figure, in V, no list: codes is a list of uint32s, whole numbers, a list of the block's whole, as r().codes, or a list of expressions, as [20]",
        ),
        (
            "codes = r().codes[1:]",
            "bench:66:70: r().codes is a list, of which a list parameter takes no range: it takes a list of quantities, exact lengths or numbers whole, its path alone, or a list of expressions",
        ),
    ] {
        assert_eq!(with(written), [why], "{written}");
    }
}

#[test]
fn a_list_of_numbers_is_read_of_the_block_alone_and_in_nm_where_integers_say() {
    use crate::schema::{Across, read_path};
    let schema = schema();
    let read = |message: &str, of: &str, path: &[&str]| {
        let path: Vec<String> = path.iter().map(|part| part.to_string()).collect();
        read_path(&schema.pool, message, of, &path, Across::Never)
            .map(|reading| (reading.unit, reading.number))
    };
    // Of the PDK's descriptor, an integer named `*_nm` is a length, a
    // double so named a number.
    let lists = "ledare.format_test.PdkLists";
    assert_eq!(
        read(lists, crate::expression::PDK, &["widths_nm", "#0"]),
        Ok(("m".to_string(), false))
    );
    assert_eq!(
        read(lists, crate::expression::PDK, &["offsets_nm", "#-1"]),
        Ok(("1".to_string(), true))
    );
    // Of a measure's result, whose numbers' unit no expression knows, none.
    assert_eq!(
        read("ledare.format_test.SwingResult", "swing", &["output", "#0"]),
        Err(
            "swing.output is a list of numbers, which an expression can't read of a measure's result, whose unit it doesn't know"
                .to_string()
        )
    );
}

#[test]
fn a_repeated_number_is_a_list_of_expressions() {
    let samples = "samples = [q(\"1 ns\"), q(\"2 ns\")]";
    let with = |new: &str| bench_with(samples, new);
    for written in [
        "codes = [0, 2 * 3, 4095]",
        "codes = []",
        "weights = [0.5, 1, 2 / 3]",
        "weights = []",
    ] {
        assert_eq!(with(written), Vec::<String>::new(), "{written}");
    }
    for (written, why) in [
        (
            "codes = [1, 1.5]",
            "bench:66:74: each of codes is a uint32, a whole number, not 1.5",
        ),
        (
            "codes = [-1]",
            "bench:66:71: each of codes is a uint32, from 0 to 4294967295, not -1",
        ),
        (
            "codes = [q(\"1 V\")]",
            "bench:66:71: each of codes is a number, and this is in V",
        ),
        (
            "codes = 3",
            "bench:66:70: codes is a list of uint32s, whole numbers: write it as a list of expressions, as codes = [20], or as a list of the block's whole, its path alone, as codes = r().codes",
        ),
        (
            "weights = [q(\"1 ns\")]",
            "bench:66:73: each of weights is a number, and this is in ns",
        ),
        (
            "weights = 0.5",
            "bench:66:72: weights is a list of numbers: write it as a list of expressions, as weights = [0.5], or as a list of the block's whole, its path alone, as weights = r().codes",
        ),
        (
            "flags = []",
            "bench:66:70: flags is a repeated field, which the format doesn't set yet",
        ),
    ] {
        assert_eq!(with(written), [why], "{written}");
    }
}

#[test]
fn a_sources_ac_phase_is_an_angle_of_its_ac_drive() {
    let vin = "\"VIN\": vsource(condition().vdd / 2, ac = q(\"1 V\"), at = (6, 14)),";
    let with = |source: &str| bench_with(vin, source);
    assert_eq!(
        with(
            "\"VIN\": vsource(condition().vdd / 2, ac = q(\"1 V\"), ac_phase = q(\"180 deg\"), at = (6, 14)),"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        with(
            "\"VIN\": vsource(condition().vdd / 2, ac = q(\"1 V\"), ac_phase = q(\"180 V\"), at = (6, 14)),"
        ),
        ["bench:6:71: VIN's AC phase is of dimension rad, and this is in V"]
    );
    assert_eq!(
        with("\"VIN\": vsource(condition().vdd / 2, ac_phase = q(\"180 deg\"), at = (6, 14)),"),
        [
            "bench:6:56: VIN has an AC phase and no AC magnitude: give ac = ..., the drive whose phase it is"
        ]
    );
}

#[test]
fn the_schematic_is_read_of_its_mosfets_multipliers() {
    // A MOSFET's multiplier, a number, in a bench's expression and a
    // spec's alike.
    let load = "\"CL\": capacitor(r().load, at = (28, 14)),";
    let read = "schematic().mosfets[\"MP\"].multiplier";
    assert_eq!(
        bench_with(
            load,
            &format!("\"CL\": capacitor(r().load * {read}, at = (28, 14)),")
        ),
        Vec::<String>::new()
    );
    let offset = "r().max_offset, label = \"level\"";
    assert_eq!(
        spec_with(
            offset,
            &format!("r().max_offset * {read}, label = \"level\"")
        ),
        Vec::<String>::new()
    );
    // What it doesn't read: a MOSFET that the schematic lacks, another
    // field, a MOSFET by its position, another kind of device, and the word
    // alone.
    let with = |value: &str| {
        bench_with(
            load,
            &format!("\"CL\": capacitor(r().load * {value}, at = (28, 14)),"),
        )
    };
    for (value, why) in [
        (
            "schematic().mosfets[\"MX\"].multiplier",
            "bench:7:36: the block's schematic has no MOSFET MX: its MOSFETs are MN and MP",
        ),
        (
            "schematic().mosfets[\"MN\"].w",
            "bench:7:36: of a MOSFET of the block's schematic, schematic() reads its multiplier, a whole number, as schematic().mosfets[\"MN\"].multiplier, not its w",
        ),
        (
            "schematic().mosfets[0].multiplier",
            "bench:7:36: schematic().mosfets is a map of the schematic's MOSFETs by their names, read by a name, a string, as schematic().mosfets[\"M0\"]",
        ),
        (
            "schematic().resistors[\"R1\"].multiplier",
            "bench:7:36: schematic() reads the MOSFETs of the block's source schematic, schematic().mosfets, not its resistors, as schematic().mosfets[\"M0\"].multiplier",
        ),
        (
            "schematic().mosfets",
            "bench:7:36: schematic() reads the MOSFETs of the block's source schematic by their names, each its multiplier, a whole number, as schematic().mosfets[\"M0\"].multiplier",
        ),
    ] {
        assert_eq!(with(value), [why], "{value}");
    }
    // A schema without the schematic's MOSFETs leaves a name to the
    // runner, which reads the same schematic.
    let bench = read_bench(&replaced(
        BENCH,
        load,
        "\"CL\": capacitor(r().load * schematic().mosfets[\"MX\"].multiplier, at = (28, 14)),",
    ))
    .expect("reads");
    let spec = read_spec(SPEC).expect("reads");
    let without = Schema::new(
        descriptors(),
        "ledare.format_test.TestParameters",
        "ledare.format_test.TestRequirements",
        "ledare.Condition",
        types(),
        &ports(),
    )
    .expect("the tests' schema");
    assert_eq!(check(&bench, &spec, &without), Vec::new());
}

#[test]
fn the_roles_are_recognized_by_their_full_names() {
    let names: Vec<&str> = ROLES.iter().map(|role| role.message).collect();
    assert_eq!(
        names,
        [
            "ledare.Net",
            "ledare.Source",
            "ledare.Probe",
            "ledare.Terminal"
        ]
    );
    assert!(crate::role("ledare.Net").is_some());
    assert!(crate::role("ledare.format_test.Net").is_none());
}

// ---------------------------------------------------------------------------
// What review found.
// ---------------------------------------------------------------------------

/// `text` with every line ended by `\r\n`.
fn crlf(text: &str) -> String {
    text.replace('\n', "\r\n")
}

#[test]
fn a_chain_of_continued_operators_is_refused_before_ruff_recurses() {
    // On the test's own thread, of Rust's 2 MB stack, so that a guard that
    // let it through would crash the test.
    let spec = replaced(
        SPEC,
        "layout().area",
        &format!("({}1) * layout().area", "+\n".repeat(3000)),
    );
    assert_eq!(
        diagnostics(BENCH, &spec),
        [
            "spec:291:1: more than 256 operators, brackets and keywords in an expression and the brackets around it: compute a part of it apart"
        ]
    );
}

/// A construct, by its name, and the parts of a chain of it written before
/// the name that it is about, and after it.
type Chain = (&'static str, &'static str, &'static str);

/// Each construct that the format's lexer gives, as a chain of `n` of it
/// about a name.
const CHAINS: &[Chain] = &[
    ("a negation", "-", ""),
    ("a unary plus", "+", ""),
    ("an inversion", "~", ""),
    ("not", "not ", ""),
    ("await", "await ", ""),
    ("a lambda", "lambda: ", ""),
    ("a conditional", "1 if True else ", ""),
    ("a sum", "1 + ", ""),
    ("a power", "2 ** ", ""),
    ("a comparison", "1 < ", ""),
    ("and", "1 and ", ""),
    ("or", "1 or ", ""),
    ("a walrus", "(y := ", ")"),
    ("a starred argument", "f(*", ")"),
    ("a group", "(", ")"),
    ("a list", "[", "]"),
    ("a dict", "{1: ", "}"),
    ("an f-string", "f'{", "}'"),
    ("an attribute", "", ".a"),
    ("a subscript", "", "[0]"),
    ("a slice", "", "[::]"),
    ("a call", "", "()"),
];

/// A spec whose one limit is `expression`.
fn spec_of(expression: &str) -> String {
    format!(
        "spec(no_dc_state = \"x\", no_activity = \"x\", tests = {{\"t\": test(expect = [at_most(q(\"1 V\"), {expression}, label = \"x\")])}})"
    )
}

#[test]
fn every_construct_chained_past_the_budget_is_refused_and_none_crashes() {
    // On the test's own thread, of Rust's 2 MB stack: each chain, alone
    // and mixed with every other, past the budget, is refused at its place
    // before Ruff parses it; at the budget, Ruff and the converters read it
    // without crashing, whatever they make of it.
    let chain = |parts: &[&Chain], n: usize| {
        let mut before = String::new();
        let mut after = String::new();
        for index in 0..n {
            let (_, prefix, suffix) = parts[index % parts.len()];
            before.push_str(prefix);
            after.insert_str(0, suffix);
        }
        format!("{before}x{after}")
    };
    let mut cases: Vec<(String, Vec<&Chain>)> = CHAINS
        .iter()
        .map(|construct| (construct.0.to_string(), vec![construct]))
        .collect();
    cases.push(("every construct mixed".to_string(), CHAINS.iter().collect()));
    for (name, parts) in &cases {
        let past = spec_of(&chain(parts, 3000));
        match read_spec(&past) {
            Ok(_) => panic!("{name}, chained 3000 times, reads"),
            Err(diagnostics) => {
                let refused = diagnostics.iter().any(|d| {
                    d.at.is_some()
                        && (d.message.starts_with("more than 256 operators")
                            || d.message.starts_with("a file nests at most"))
                });
                assert!(refused, "{name}, chained 3000 times: {diagnostics:?}");
            }
        }
        // At the budget, the longest chain that the guard lets through:
        // any outcome but a crash.
        let guarded = |text: &str| {
            read_spec(text).err().is_some_and(|diagnostics| {
                diagnostics.iter().any(|d| {
                    d.message.starts_with("more than 256 operators")
                        || d.message.starts_with("a file nests at most")
                })
            })
        };
        // The guard refuses a chain and every longer one: the longest that
        // it lets through, by bisection, which reads it last.
        let (mut through, mut refused) = (0, 3000);
        while refused - through > 1 {
            let n = (through + refused) / 2;
            if guarded(&spec_of(&chain(parts, n))) {
                refused = n;
            } else {
                through = n;
            }
        }
        let longest = through;
        let _ = read_spec(&spec_of(&chain(parts, longest)));
        assert!(longest >= 20, "{name}: only {longest} pass the guard");
    }
}

#[test]
fn to_states_a_computed_value_in_a_unit_of_its_dimension() {
    let limit = "r().max_offset\n                    / process().threshold_gradient";
    assert_eq!(
        spec_with(limit, &format!("to({limit}, \"m\")")),
        Vec::<String>::new()
    );
    assert_eq!(
        spec_with(limit, &format!("to({limit}, \"s\")")),
        [
            "spec:35:21: can't state V/(V/m) (at 35:24) in s: \"V/(V/m)\" doesn't convert to \"s\": they are of different dimensions; to(...) states a value in a unit of its own dimension"
        ]
    );
    // Of a map's key, which the format converts.
    assert_eq!(
        spec_with(
            "levels.currents[\"VDD\"],",
            "to(levels.currents[\"VDD\"], \"uA\"),"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        spec_with(
            "3 * sigma(offsets.offset)",
            "to(3 * sigma(offsets.offset), \"Vx\")"
        ),
        [
            "spec:32:55: unit \"Vx\": \"Vx\" is no unit of the registry's, nor one with a prefix: to takes an expression and a string of a unit, as to(x, \"m\")"
        ]
    );
}

#[test]
fn a_doc_stands_last_on_each_entry_and_its_model_keeps_it() {
    // A bench's entries: a fixture, each element's word, a measurement.
    let mut bench = BENCH.to_string();
    for (old, new) in [
        (
            "\"CL\": capacitor(r().load, at = (28, 14)),",
            "\"CL\": capacitor(r().load, at = (28, 14), doc = \"the load\"),",
        ),
        (
            "label(net(\"vss\"), at = term(\"CL.b\")),\n    ],\n)",
            "label(net(\"vss\"), at = term(\"CL.b\")),\n    ],\n    doc = \"The buffer, loaded.\",\n)",
        ),
        (
            "\"DUT\": dut(at = (16, 10)),",
            "\"DUT\": dut(at = (16, 10), doc = \"the buffer\"),",
        ),
        (
            "ac = q(\"1 V\"), at = (6, 14)),",
            "ac = q(\"1 V\"), at = (6, 14), doc = \"its input, at half the supply\"),",
        ),
        (
            "resistor(q(\"10 kohm\"), at = (28, 14)),",
            "resistor(q(\"10 kohm\"), at = (28, 14), doc = \"a load of 10 kohm\"),",
        ),
        (
            "held = net(\"out\")),",
            "held = net(\"out\"), doc = \"Its offset, from its operating point.\"),",
        ),
        (
            "supply = 1.0),\n        ),",
            "supply = 1.0),\n            doc = \"Its swing, at the nominal condition.\",\n        ),",
        ),
    ] {
        bench = replaced(&bench, old, new);
    }
    // A spec's: a DC state, an activity, a test, each expectation's form.
    let mut spec = SPEC.to_string();
    for (old, new) in [
        (
            "typical = True)",
            "typical = True, doc = \"where it runs\")",
        ),
        (
            "no_activity = \"biased at DC\",",
            "activities = {\"settling\": activity(bench().buffer, stop = q(\"10 us\"), step = q(\"1 ns\"), period = q(\"1 us\"), doc = \"a period of its use\")},",
        ),
        (
            "label = \"gain\")",
            "label = \"gain\", doc = \"its gain, open\")",
        ),
        (
            "label = \"phase_margin\",\n",
            "label = \"phase_margin\",\n                    doc = \"its margin\",\n",
        ),
        (
            "label = \"current\",\n",
            "label = \"current\",\n                    doc = \"its bias, and its tail's\",\n",
        ),
        (
            "label = \"level\")",
            "label = \"level\", doc = \"its output\")",
        ),
        (
            "label = \"offset_3sigma\")",
            "label = \"offset_3sigma\", doc = \"its offset's spread\")",
        ),
        (
            "label = \"threshold\",\n                ),\n            ],\n",
            "label = \"threshold\",\n                ),\n            ],\n            doc = \"Its offset.\",\n",
        ),
    ] {
        spec = replaced(&spec, old, new);
    }
    assert_eq!(diagnostics(&bench, &spec), Vec::<String>::new());
    let read = read_bench(&bench).expect("the bench reads");
    let buffer = &read.fixtures[0];
    assert_eq!(buffer.doc, "The buffer, loaded.");
    let docs: Vec<&str> = buffer.elements.iter().map(|e| e.doc.as_str()).collect();
    assert_eq!(
        docs,
        [
            "the buffer",
            "",
            "its input, at half the supply",
            "the load"
        ]
    );
    assert_eq!(read.fixtures[1].elements[3].doc, "a load of 10 kohm");
    assert_eq!(read.fixtures[1].doc, "");
    let docs: Vec<&str> = read.measurements.iter().map(|m| m.doc.as_str()).collect();
    assert_eq!(
        docs,
        [
            "Its offset, from its operating point.",
            "",
            "",
            "Its swing, at the nominal condition.",
            ""
        ]
    );
    let read = read_spec(&spec).expect("the spec reads");
    assert_eq!(read.dc_states[0].doc, "where it runs");
    assert_eq!(read.activities[0].doc, "a period of its use");
    assert_eq!(
        (read.tests[0].doc.as_str(), read.tests[1].doc.as_str()),
        ("", "Its offset.")
    );
    let docs: Vec<&str> = read
        .tests
        .iter()
        .flat_map(|test| &test.expectations)
        .map(|e| e.doc.as_str())
        .collect();
    assert_eq!(
        docs,
        [
            "its gain, open",
            "its margin",
            "its bias, and its tail's",
            "its output",
            "its offset's spread",
            "",
            "",
            ""
        ]
    );
    // An isource's and an inductor's, which the bench doesn't draw.
    let read = read_bench(&replaced(
        &replaced(
            BENCH,
            "vsource(condition().vdd, at = (6, 4)),",
            "isource(p().bias_current, at = (6, 4), doc = \"its bias\"),",
        ),
        "capacitor(r().load, at = (28, 14))",
        "inductor(q(\"1 uH\"), at = (28, 14), doc = \"a choke\")",
    ))
    .expect("the bench reads");
    let docs: Vec<&str> = read.fixtures[0]
        .elements
        .iter()
        .map(|e| e.doc.as_str())
        .collect();
    assert_eq!(docs, ["", "its bias", "", "a choke"]);
}

#[test]
fn a_doc_is_refused_off_an_entry_blank_or_before_another_keyword() {
    let bench_entries = "a doc stands on an entry, fixture(...), an element, wire(...), label(...) and a measurement";
    let spec_entries =
        "a doc stands on an entry, test(...), an expectation, dc_state(...) and activity(...)";
    assert_eq!(
        bench_with(
            "bench(\n    measurements",
            "bench(\n    doc = \"x\",\n    measurements"
        ),
        [format!(
            "bench:47:5: bench(...) takes no doc: {bench_entries}"
        )]
    );
    // testbench(...) is no entry: its `doc` is its fixture's parameter,
    // which this one lacks.
    assert_eq!(
        bench_with(
            "level = condition().vdd / 2)",
            "level = condition().vdd / 2, doc = q(\"1 V\"))"
        ),
        ["bench:59:60: fixture biased has no parameter doc: it takes level"]
    );
    assert_eq!(
        bench_with("supply = 1.0)", "supply = 1.0, doc = \"x\")"),
        [format!(
            "bench:64:69: pvt(...) takes no doc: {bench_entries}"
        )]
    );
    assert_eq!(
        spec_with("spec(\n", "spec(\n    doc = \"x\",\n"),
        [format!("spec:2:5: spec(...) takes no doc: {spec_entries}")]
    );
    assert_eq!(
        spec_with("samples = 30)", "samples = 30, doc = \"x\")"),
        [format!(
            "spec:28:70: monte_carlo(...) takes no doc: {spec_entries}"
        )]
    );
    // Last, after the others.
    assert_eq!(
        bench_with(
            "buffer, inp = net(\"inp\"),",
            "buffer, doc = \"x\", inp = net(\"inp\"),"
        ),
        [
            "bench:48:44: doc is the last keyword of amplifier_offset(...): write it after the others"
        ]
    );
    assert_eq!(
        spec_with("label = \"gain\")", "doc = \"x\", label = \"gain\")"),
        ["spec:10:58: doc is the last keyword of at_least(...): write it after the others"]
    );
    // Literal, once, and not blank.
    let blank = "a blank doc: a doc describes its entry, which a reader of the file, or a GUI that edits it, shows beside it: write it, or leave doc out";
    assert_eq!(
        spec_with("label = \"gain\")", "label = \"gain\", doc = \" \")"),
        [format!("spec:10:80: {blank}")]
    );
    assert_eq!(
        spec_with("label = \"gain\")", "label = \"gain\", doc = \"\")"),
        [format!("spec:10:80: {blank}")]
    );
    assert_eq!(
        spec_with("label = \"gain\")", "label = \"gain\", doc = 1)"),
        ["spec:10:80: a doc is a string, as \"...\""]
    );
    assert_eq!(
        spec_with(
            "label = \"gain\")",
            "label = \"gain\", doc = \"its \" \"gain\")"
        ),
        ["spec:10:80: strings written side by side: a doc is one string"]
    );
    assert_eq!(
        spec_with(
            "label = \"gain\")",
            "label = \"gain\", doc = \"a\", doc = \"b\")"
        ),
        [
            "spec:10:74: doc is the last keyword of at_least(...): write it after the others",
            "spec:10:85: doc is given twice",
        ]
    );
}

#[test]
fn a_fixture_s_parameter_named_doc_is_given_as_any_other() {
    // `doc` is an entry's keyword, and testbench(...) is no entry: each of
    // its keywords is its fixture's parameter.
    let bench = BENCH
        .replace("level := parameter(\"V\")", "doc := parameter(\"V\")")
        .replace("vsource(level,", "vsource(doc,")
        .replace("biased, level =", "biased, doc =");
    let spec = replaced(
        SPEC,
        "dc_states = {\"buffer\": dc_state(bench().buffer, typical = True)}",
        "dc_states = {\"buffer\": dc_state(bench().buffer, typical = True), \"held\": dc_state(testbench(bench().biased, doc = q(\"1 V\")), doc = \"held at 1 V\")}",
    );
    assert_eq!(diagnostics(&bench, &spec), Vec::<String>::new());
    let read = read_bench(&bench).expect("the bench reads");
    let swing = &read.measurements[3];
    assert_eq!(
        (
            swing.fixture.parameters[0].name.as_str(),
            swing.doc.as_str()
        ),
        ("doc", "")
    );
    let read = read_spec(&spec).expect("the spec reads");
    let held = &read.dc_states[1];
    assert_eq!(
        (held.fixture.parameters[0].name.as_str(), held.doc.as_str()),
        ("doc", "held at 1 V")
    );
}

#[test]
fn a_type_with_a_field_named_as_an_instance_s_keyword_is_refused() {
    // An instance's `at` and `doc` are the format's, so a type's parameter
    // of either name couldn't be set.
    let with = |parameters: &str| {
        let mut types = types();
        types.push(MeasurementType {
            name: "clashing".to_string(),
            parameters: format!("ledare.format_test.{parameters}"),
            result: "ledare.format_test.SwingResult".to_string(),
            descriptors: descriptors(),
            roles: Vec::new(),
            search: false,
            max_stages: 1,
        });
        Schema::new(
            descriptors(),
            "ledare.format_test.TestParameters",
            "ledare.format_test.TestRequirements",
            "ledare.Condition",
            types,
            &ports(),
        )
        .err()
    };
    assert_eq!(
        with("AtParameters"),
        Some("clashing's parameters, ledare.format_test.AtParameters, have a field at, which no instance can set: an instance's at = ... is the format's keyword, which gives its own condition, at = pvt(...); name the field otherwise".to_string())
    );
    assert_eq!(
        with("DocParameters"),
        Some("clashing's parameters, ledare.format_test.DocParameters, have a field doc, which no instance can set: an instance's doc = ... is the format's keyword, which gives its doc, doc = \"...\"; name the field otherwise".to_string())
    );
}

#[test]
fn a_dc_state_and_an_activity_are_named_apart() {
    // Hooks are one namespace, as a Python class's methods are.
    assert_eq!(
        spec_with(
            "no_activity = \"biased at DC\",",
            "activities = {\"buffer\": activity(bench().buffer, stop = q(\"10 us\"), step = q(\"1 ns\"), period = q(\"1 us\"))},"
        ),
        ["spec:3:19: buffer is a DC state and an activity: name them apart"]
    );
}

#[test]
fn a_statistic_is_the_estimates_arithmetic_of_numbers_and_quantities() {
    let expectation = "3 * sigma(offsets.offset), r().max_offset,";
    let with = |value: &str, limit: &str| spec_with(expectation, &format!("{value}, {limit},"));
    let refused = |value: &str, limit: &str| with(value, limit).join("\n");
    // Over a quantity, in the quotient of their units, typed as a
    // quantity's, which an expectation holds as it stands or converted.
    for value in [
        "3 * sigma(offsets.offset) / q(\"1 V\")",
        "to(3 * sigma(offsets.offset) / q(\"1 V\"), \"V/V\")",
        "to(3 * sigma(offsets.offset) / q(\"1 V\"), \"%\")",
    ] {
        assert_eq!(
            with(value, "r().max_offset / q(\"1 V\")"),
            Vec::<String>::new(),
            "{value}"
        );
    }
    // The sense resistor's current, of either spelling of its resistance,
    // as it stands or converted to A; a unit of another dimension is
    // refused, as a quantity's is.
    for resistance in ["q(\"0.01 ohm\")", "q(\"10 mohm\")"] {
        for value in [
            format!("3 * sigma(offsets.offset) / {resistance}"),
            format!("to(3 * sigma(offsets.offset) / {resistance}, \"A\")"),
        ] {
            assert_eq!(
                with(&value, "q(\"10 uA\")"),
                Vec::<String>::new(),
                "{value}"
            );
        }
    }
    assert!(
        refused(
            "to(3 * sigma(offsets.offset) / q(\"10 mohm\"), \"V\")",
            "r().max_offset"
        )
        .contains("doesn't convert to \"V\": they are of different dimensions"),
    );
    // A product with a quantity, in the product of their units.
    assert_eq!(
        with("3 * sigma(offsets.offset) * q(\"2 mA/V\")", "q(\"10 uA\")"),
        Vec::<String>::new()
    );
    // Like units cancel, and over a number, or a quantity of no dimension,
    // in 1 or V/V alike, the statistic is in its unit's dimension.
    for by in [
        "2",
        "q(\"2 1\")",
        "q(\"2 V/V\")",
        "(q(\"2 pF\") / q(\"1 pF\"))",
    ] {
        assert_eq!(
            with(
                &format!("3 * sigma(offsets.offset) / {by}"),
                "r().max_offset"
            ),
            Vec::<String>::new(),
            "{by}"
        );
    }
    // to(...) converts a statistic in its own dimension.
    assert_eq!(
        with("to(3 * sigma(offsets.offset), \"mV\")", "r().max_offset"),
        Vec::<String>::new()
    );
    // A statistic is linear: converted to dBm, a level, it is refused
    // before the run, as the core's `converted` refuses it; in W, its
    // linear unit, it is held to a limit in dBm.
    assert_eq!(
        refused(
            "to(mean(offsets.offset) / q(\"1 V/W\"), \"dBm\")",
            "q(\"-10 dBm\")"
        ),
        "spec:32:25: a statistic is linear, and converts to no unit that composes by ratio or takes no arithmetic, as dBm: hold it in its linear unit, W, to a limit in dBm, which holds it as it stands"
    );
    assert_eq!(
        with("mean(offsets.offset) / q(\"1 V/W\")", "q(\"-10 dBm\")"),
        Vec::<String>::new()
    );
    // A number scales it, a field of a number's too, a quantity shifts it,
    // and a number shifts it where it is of no dimension, as the quantity
    // that it is in 1; a number shifts no estimate in V, of another
    // dimension, in the core's words, which the arithmetic's one definition
    // gives both.
    assert_eq!(
        with(
            "3 * sigma(offsets.offset) * p().tail_ratio + q(\"1 mV\")",
            "r().max_offset"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        with(
            "to(mean(offsets.offset) / r().max_offset, \"%\") - 1",
            "q(\"5 %\")"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        refused("sigma(offsets.offset) + 1", "r().max_offset"),
        "spec:32:25: an estimate in V shifts by a quantity, not by a number: a number shifts an estimate of no dimension"
    );
    // Nothing is taken from it or divided by it, and two statistics don't
    // combine.
    let nothing_else = "an estimate scales by a number, multiplies and divides by a number or a quantity, shifts by either, takes its absolute value and converts, to(..., \"<unit>\"): nothing else of it means anything, as nothing divides by it and no two statistics combine";
    for value in [
        "q(\"1 V\") - sigma(offsets.offset)",
        "q(\"1 V*V\") / sigma(offsets.offset)",
        "sigma(offsets.offset) * mean(offsets.offset)",
    ] {
        assert_eq!(
            refused(value, "r().max_offset"),
            format!("spec:32:25: {nothing_else}"),
            "{value}"
        );
    }
    // A statistic takes neither a product nor a quotient with a level, a
    // value in dB or a temperature in degC, in the words of its
    // arithmetic's one definition, which the core says too.
    for (value, by, what) in [
        ("sigma(offsets.offset) * q(\"3 dB\")", "dB", "product with"),
        ("sigma(offsets.offset) / q(\"1 dBm\")", "dBm", "quotient by"),
        (
            "sigma(offsets.offset) / q(\"25 degC\")",
            "degC",
            "quotient by",
        ),
    ] {
        assert_eq!(
            refused(value, "r().max_offset"),
            format!(
                "spec:32:25: an estimate in V takes no {what} a value in {by}: a statistic multiplies and divides by a linear quantity alone, not by a value in dB, a level, a temperature in degC or a compound unit with a logarithmic part"
            ),
            "{value}"
        );
    }
}

/// A spread is never negated: its negation and a negative number or
/// quantity written in place that scales, multiplies or divides it are
/// refused before the run, naming abs(...); a named one's sign is the
/// run's. A mean takes each.
#[test]
fn a_spread_is_never_negated() {
    let expectation = "3 * sigma(offsets.offset), r().max_offset,";
    let with = |value: &str| spec_with(expectation, &format!("{value}, r().max_offset,"));
    let never = |what: &str, column: usize| {
        vec![format!(
            "spec:32:{column}: a spread is never negated: {what} would make it negative, which passes any upper limit however large the spread is; take the size of what has a sign, abs(...)"
        )]
    };
    assert_eq!(
        with("-3 * sigma(offsets.offset)"),
        never("a negative number, -3,", 25)
    );
    assert_eq!(
        with("sigma(offsets.offset) * -3"),
        never("a negative number, -3,", 49)
    );
    assert_eq!(
        with("sigma(offsets.offset) / -2"),
        never("a negative number, -2,", 49)
    );
    assert_eq!(
        with("3 * sigma(offsets.offset) / q(\"-1 V/V\")"),
        never("a negative quantity, -1 V/V,", 53)
    );
    assert_eq!(
        with("-(3 * sigma(offsets.offset))"),
        never("its negation", 25)
    );
    assert_eq!(
        with("-abs(sigma(offsets.offset))"),
        never("its negation", 25)
    );
    // Of a divisor whose sign is the run's, the run refuses it, and its
    // size, abs(...), is a spread.
    for value in [
        "3 * sigma(offsets.offset) / (r().max_offset / q(\"1 V\"))",
        "3 * sigma(offsets.offset) / abs(r().max_offset / q(\"1 V\"))",
        "-mean(offsets.offset)",
        "-(sigma(offsets.offset) - q(\"1 mV\"))",
        "mean(offsets.offset) * -3",
    ] {
        assert_eq!(with(value), Vec::<String>::new(), "{value}");
    }
    // Over a nominal figure's size, as a spread over a branch current that
    // may be negative is written.
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    for over in ["step.levels[\"out\"]", "abs(step.levels[\"out\"])"] {
        assert_eq!(
            spec_with(
                kick,
                &format!(
                    "at_most(3 * sigma(steps.levels[\"out\"]) / {over}, q(\"10 %\"), label = \"k\")"
                )
            ),
            Vec::<String>::new(),
            "{over}"
        );
    }
}

#[test]
fn a_derived_spread_is_never_negated() {
    let with_derived = |derived_clause: &str, expect_clause: &str| {
        let s = replaced(
            SPEC,
            "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],",
            &format!("derived = [{derived_clause}],\n            expect = [{expect_clause}],"),
        );
        diagnostics(BENCH, &s)
    };
    let negated = with_derived(
        "s := 3 * sigma(steps.levels[\"out\"])",
        "at_most(-s, r().max_offset, label = \"k\")",
    );
    assert!(
        negated
            .iter()
            .any(|d| d.contains("a spread is never negated: its negation")),
        "{negated:?}"
    );
    // A mean, or a spread shifted, is negated.
    for derived in [
        "s := mean(steps.levels[\"out\"])",
        "s := sigma(steps.levels[\"out\"]) - q(\"1 mV\")",
    ] {
        assert_eq!(
            with_derived(derived, "at_most(-s, r().max_offset, label = \"k\")"),
            Vec::<String>::new(),
            "{derived}"
        );
    }
}

#[test]
fn a_limit_is_a_quantity_of_no_statistic() {
    let expectation = "3 * sigma(offsets.offset), r().max_offset,";
    let refused =
        |value: &str, limit: &str| spec_with(expectation, &format!("{value}, {limit},")).join("\n");
    // A limit is a quantity, no statistic — in any bound or relative
    // tolerance, plain or through a subscript.
    assert_eq!(
        refused("3 * sigma(offsets.offset)", "sigma(offsets.offset)"),
        "spec:32:52: a limit is a quantity, not a statistic of Monte Carlo samples: hold the statistic to it, as an expectation's value"
    );
    assert_eq!(
        refused("3 * sigma(offsets.offset)", "mean(offsets.offset)"),
        "spec:32:52: a limit is a quantity, not a statistic of Monte Carlo samples: hold the statistic to it, as an expectation's value"
    );
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    for (expectation, column) in [
        (
            "within(step.kick, sigma(steps.levels[\"a\"]), relative = 0.1, label = \"kick\")",
            41,
        ),
        (
            "within(step.kick, step.levels[\"a\"], relative = sigma(steps.errors[0]), label = \"kick\")",
            70,
        ),
    ] {
        assert_eq!(
            spec_with(kick, expectation),
            [format!(
                "spec:48:{column}: a limit is a quantity, not a statistic of Monte Carlo samples: hold the statistic to it, as an expectation's value"
            )],
            "{expectation}"
        );
    }
}

#[test]
fn a_diagnostic_with_a_character_beyond_ascii_renders_at_it() {
    let text = replaced(
        BENCH,
        "\"VDD\": vsource(condition().vdd, at = (6, 4)),",
        "\"éDD\": vsource(condition().vdd, at = (6, 4)),",
    );
    let diagnostics = read_bench(&text).expect_err("it doesn't read");
    assert_eq!(
        diagnostics[0].render("bench", &text),
        "bench:5:9: \"éDD\" is no name of elements: a name is an element's name in the drawing: an upper-case letter, then upper-case letters and digits, as \"VDD\"\n        \"éDD\": vsource(condition().vdd, at = (6, 4)),\n        ^^^^^\n"
    );
    // A range inside a multi-byte character renders around it without panicking.
    let inside = Diagnostic {
        at: diagnostics[0].at.map(|at| crate::At {
            start: at.start + 2,
            end: at.start + 2,
            ..at
        }),
        ..diagnostics[0].clone()
    };
    assert!(inside.render("bench", &text).ends_with("         ^\n"));
}

#[test]
fn a_repeated_role_left_out_binds_nothing() {
    assert_eq!(
        bench_with(
            "voltages = [net(\"out\")], currents = [source(\"VDD\"), source(\"VIN\")]",
            "voltages = [net(\"out\")]"
        ),
        [
            "spec:18:21: levels.currents has no \"VDD\": its instance reads no currents; bind them in the bench, currents = [source(\"VDD\")]"
        ]
    );
}

#[test]
fn a_key_of_a_map_of_lengths_named_as_a_repeated_role_is_one_that_it_binds() {
    // As of a map of quantities: a map of lengths of the result, named as
    // a repeated role of the type's parameters, holds what the instance
    // binds that role to, and each element is a length.
    let kick = "at_most(step.kick, r().max_offset, label = \"kick\")";
    let tap = |key: &str| format!("at_most(step.taps[\"{key}\"], q(\"1 um\"), label = \"tap\")");
    let instance = "settling(buffer, source = source(\"VIN\"), samples";
    let bound = BENCH.replace(
        instance,
        "settling(buffer, source = source(\"VIN\"), taps = [net(\"out\")], channels = [net(\"out\")], groups = [net(\"out\")], samples",
    );
    assert_ne!(bound, BENCH);
    let reads = |value: &str| {
        diagnostics(
            &bound,
            &SPEC.replace(
                kick,
                &format!("at_most({value}, q(\"1 um\"), label = \"tap\")"),
            ),
        )
    };
    // Only the result's own map is keyed by a role: a map of messages of
    // it by its key, and no map further in, though named as a role.
    assert_eq!(
        reads("step.channels[\"out\"].taps[\"min\"]"),
        Vec::<String>::new()
    );
    assert_eq!(
        reads("step.channels[\"inp\"].taps[\"min\"]"),
        ["spec:48:31: step.channels has no \"inp\": its instance reads channels of out"]
    );
    assert_eq!(
        reads("step.outputs[\"a\"].taps[\"min\"]"),
        Vec::<String>::new()
    );
    // A singular role keys nothing, nor a repeated one a list of named
    // messages, which the same brackets read by an element's name.
    assert_eq!(reads("step.source[\"rise\"]"), Vec::<String>::new());
    let level = |value: &str| {
        diagnostics(
            &bound,
            &SPEC.replace(
                kick,
                &format!("at_most({value}, r().max_offset, label = \"level\")"),
            ),
        )
    };
    assert_eq!(
        level("step.groups[\"baseline\"].level"),
        Vec::<String>::new()
    );
    // A functional check's condition is held to the bindings as a value's
    // figure is, where it reads a key, and not where it reads across.
    let holds = |value: &str| {
        diagnostics(
            &bound,
            &SPEC.replace(kick, &format!("is_true({value}, label = \"settled\")")),
        )
    };
    assert_eq!(
        holds("step.channels[\"out\"].settled"),
        Vec::<String>::new()
    );
    assert_eq!(
        holds("step.channels[\"inp\"].settled"),
        ["spec:48:31: settled: step.channels has no \"inp\": its instance reads channels of out"]
    );
    assert_eq!(holds("worst(step.channels.settled)"), Vec::<String>::new());
    assert_eq!(
        diagnostics(&bound, &SPEC.replace(kick, &tap("out"))),
        Vec::<String>::new()
    );
    assert_eq!(
        diagnostics(&bound, &SPEC.replace(kick, &tap("inp"))),
        ["spec:48:31: step.taps has no \"inp\": its instance reads taps of out"]
    );
    assert_eq!(
        spec_with(kick, &tap("out")),
        [
            "spec:48:31: step.taps has no \"out\": its instance reads no taps; bind them in the bench, taps = [net(\"out\")]"
        ]
    );
    // A key that the file escapes is written as the printer writes it, so
    // that the binding that the message gives reads back.
    assert_eq!(
        spec_with(kick, &tap("\\x07")),
        [
            "spec:48:31: step.taps has no \"\\u0007\": its instance reads no taps; bind them in the bench, taps = [net(\"\\u0007\")]"
        ]
    );
}

#[test]
fn a_file_of_crlf_lines_reads_and_checks_as_its_lf_one() {
    assert_eq!(diagnostics(&crlf(BENCH), &crlf(SPEC)), Vec::<String>::new());
    let text = crlf(&replaced(
        BENCH,
        "        label(net(\"vss\"), at = term(\"CL.b\")),",
        "        label(net(\"vss\"), at = term(\"CL.b\")),\n        label(net(\"out\"), at = term(\"C2.a\")),",
    ));
    let bench = read_bench(&text).expect("it reads");
    let diagnostics = check_bench(&bench, &schema());
    assert_eq!(
        diagnostics[0].render("bench", &text),
        "bench:20:9: label for net `out` names `C2.a`, but `C2` is no part of the module\n        label(net(\"out\"), at = term(\"C2.a\")),\n        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    );
}

#[test]
fn pi_is_a_word() {
    assert_eq!(
        bench_with(
            "vsource(condition().vdd,",
            "vsource(condition().vdd * pi() / pi(),"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_bool_parameter_is_true_or_false() {
    let with = |value: &str| {
        bench_with(
            "step = q(\"1 mV\"),\n",
            &format!("step = q(\"1 mV\"),\n            falling = {value},\n"),
        )
    };
    assert_eq!(with("True"), Vec::<String>::new());
    assert_eq!(with("False"), Vec::<String>::new());
    assert_eq!(with("1"), ["bench:64:23: falling is True or False"]);
    assert_eq!(with("\"yes\""), ["bench:64:23: falling is True or False"]);
}

#[test]
fn an_integer_parameter_is_held_to_its_fields_range() {
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = 2147483648"),
        ["bench:55:26: per_decade is an int32, from -2147483648 to 2147483647, not 2147483648"]
    );
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = 2 ** 31"),
        ["bench:55:26: per_decade is an int32, from -2147483648 to 2147483647, not 2147483648"]
    );
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = 2 * 5"),
        Vec::<String>::new()
    );
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = pi()"),
        ["bench:55:26: per_decade is an int32, a whole number, not 3.141592653589793"]
    );
    let range = |signed, bits| crate::Integer::new(signed, bits).range();
    assert_eq!(range(true, 32), (-2147483648.0, 2147483647.0));
    assert_eq!(range(false, 32), (0.0, 4294967295.0));
    // Beyond 2^53 a double writes no integer exactly.
    assert_eq!(range(true, 64), (-9007199254740991.0, 9007199254740991.0));
    assert_eq!(range(false, 64), (0.0, 9007199254740991.0));
    let uint32 = crate::Integer::new(false, 32);
    assert_eq!(
        uint32.refusal(-1.0),
        Some("from 0 to 4294967295, not -1".to_string())
    );
    assert_eq!(uint32.refusal(7.0), None);
}

#[test]
fn a_model_refuses_file_comment_entries_that_do_not_round_trip() {
    let mut bench = read_bench(BENCH).unwrap();
    let mut spec = read_spec(SPEC).unwrap();
    let schema = schema();
    for line in [
        " Header\nextra = 1",
        " Header\rextra = 1",
        " Header ",
        " Header\t",
        " Header\x0c",
    ] {
        bench.file_comment = vec![" First line".to_string(), line.to_string()];
        spec.file_comment = bench.file_comment.clone();
        let diagnostics = check(&bench, &spec, &schema);
        let expected =
            "file_comment entry 2 must be a single line without trailing horizontal whitespace";
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        for file in [File::Bench, File::Spec] {
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.file == file && d.message == expected)
            );
        }
    }
}

#[test]
fn a_model_edited_as_a_proto_is_held_to_the_readers_rules() {
    let mut bench = read_bench(BENCH).expect("the bench reads");
    let twin = bench.fixtures[1].clone();
    bench.fixtures.push(twin);
    bench.fixtures[0].elements[3].name = "Cl".to_string();
    let mut offset = bench.measurements[0].clone();
    offset.arguments.push(offset.arguments[0].clone());
    bench.measurements[0] = offset;
    let mut spec = read_spec(SPEC).expect("the spec reads");
    spec.tests[0].name = "test_response".to_string();
    spec.tests[1].measures[0].name = "sigma".to_string();
    spec.tests[1].expectations[0].label = String::new();
    // A blank doc, which a file can't write; an empty one is none.
    bench.fixtures[0].doc = " \n".to_string();
    bench.fixtures[1].elements[0].doc = "\t".to_string();
    bench.measurements[0].doc = " ".to_string();
    spec.dc_states[0].doc = " ".to_string();
    spec.tests[0].doc = " ".to_string();
    spec.tests[0].expectations[0].doc = " ".to_string();
    spec.tests[0].expectations[1].doc = String::new();
    // A measurement named as a fixture, as a spec reads both.
    bench.measurements[3].name = "biased".to_string();
    // Each fault where the reader would refuse it, and what it leaves
    // unresolved besides: the element renamed leaves CL referenced by wire/label
    // and Cl's terminals unconnected, and the renamed measure leaves its statistic's
    // name unbound.
    let blank = "a blank doc: a doc describes its entry, which a reader of the file, or a GUI that edits it, shows beside it: write it, or leave doc out";
    assert_eq!(
        rendered(&check(&bench, &spec, &schema()), BENCH, SPEC),
        [
            format!("bench:1:1: {blank}"),
            "bench:7:9: \"Cl\" is no name of elements: a name is an element's name in the drawing: an upper-case letter, then upper-case letters and digits, as \"VDD\"".to_string(),
            "bench:7:9: connection `a` of `Cl` is on no net: connect it with a wire, a label, or a port flag".to_string(),
            "bench:7:9: connection `b` of `Cl` is on no net: connect it with a wire, a label, or a port flag".to_string(),
            "bench:11:9: wire for net `out` names `CL.a`, but `CL` is no part of the module".to_string(),
            "bench:19:9: label for net `vss` names `CL.b`, but `CL` is no part of the module".to_string(),
            "bench:23:1: fixtures has biased twice".to_string(),
            format!("bench:27:9: {blank}"),
            format!("bench:48:9: {blank}"),
            "bench:48:44: inp is given twice".to_string(),
            "bench:58:9: biased is a fixture and a measurement: name them apart, as a spec reads both as bench().biased".to_string(),
            format!("spec:2:18: {blank}"),
            format!("spec:6:9: {blank}"),
            "spec:6:9: a test is named without test_, which its reports add: \"response\"".to_string(),
            format!("spec:10:66: {blank}"),
            "spec:32:35: nothing is named offsets here: an expression reads the fields of p(), r(), condition(), schematic(), layout(), process() and pdk(), as p().bias_current, and the names of the test's measures, cases and sigma".to_string(),
            "spec:32:76: a label names the expectation in its report: it is empty".to_string(),
        ]
    );
}

/// A description's bytes, as `ledare_measurement` writes them: its fields by
/// their numbers.
fn description(fields: Vec<(u32, buffa::UnknownFieldData)>) -> Vec<u8> {
    let mut encoded = buffa::UnknownFields::default();
    for (number, data) in fields {
        encoded.push(buffa::UnknownField { number, data });
    }
    let mut bytes = Vec::new();
    encoded.write_to(&mut bytes);
    bytes
}

#[test]
fn a_types_description_reads_into_its_type() {
    use buffa::UnknownFieldData::{LengthDelimited, Varint};
    let text = |text: &str| LengthDelimited(text.as_bytes().to_vec());
    let encoded = |field: &str, reference: &str, repeated: bool| {
        LengthDelimited(description(vec![
            (1, text(field)),
            (2, text(reference)),
            (3, Varint(u64::from(repeated))),
        ]))
    };
    let bytes = description(vec![
        (1, text("OperatingPoint")),
        (2, text("ledare.measurements.OperatingPointParameters")),
        (3, text("ledare.measurements.OperatingPointResult")),
        (4, LengthDelimited(descriptors().encode_to_vec())),
        (5, Varint(0)),
        (6, Varint(1)),
        (7, encoded("voltages", "ledare.Net", true)),
        (7, encoded("currents", "ledare.Source", true)),
        (7, encoded("probes", "ledare.Probe", true)),
        // A field that a newer description adds is skipped.
        (99, Varint(7)),
    ]);
    let read = MeasurementType::from_description("operating_point", &bytes).expect("it reads");
    assert_eq!(
        (
            read.name.as_str(),
            read.parameters.as_str(),
            read.result.as_str()
        ),
        (
            "operating_point",
            "ledare.measurements.OperatingPointParameters",
            "ledare.measurements.OperatingPointResult"
        )
    );
    assert_eq!(read.descriptors, descriptors());
    assert_eq!((read.search, read.max_stages), (false, 1));
    let roles = vec![
        role("voltages", "Net", true),
        role("currents", "Source", true),
        role("probes", "Probe", true),
    ];
    assert_eq!(read.roles, roles);
    // As the library's description of the type gives it.
    let library = &types()[1];
    assert_eq!(
        (&library.parameters, &library.result),
        (&read.parameters, &read.result)
    );
    assert_eq!(
        (&library.roles, library.search, library.max_stages),
        (&roles, false, 1)
    );
    assert_eq!(
        MeasurementType::from_description("operating_point", &description(vec![(2, Varint(1))])),
        Err("operating_point's description: its field 2 is of another wire type".to_string())
    );
    assert_eq!(
        MeasurementType::from_description("operating_point", &description(vec![(1, text("X"))])),
        Err(
            "operating_point's description: it names no parameters' or result's message"
                .to_string()
        )
    );
    assert_eq!(
        MeasurementType::from_description("x", &[0xff]),
        Err("x's description: it doesn't decode: unexpected end of buffer".to_string())
    );
}

#[test]
fn a_types_result_may_not_declare_an_extension_range() {
    use buffa::UnknownFieldData::{LengthDelimited, Varint};
    use buffa_descriptor::generated::descriptor::descriptor_proto::ExtensionRange;

    let text = |text: &str| LengthDelimited(text.as_bytes().to_vec());
    let encoded_role = |r: &TypeRole| {
        LengthDelimited(description(vec![
            (1, text(&r.field)),
            (2, text(&r.reference)),
            (3, Varint(u64::from(r.repeated))),
        ]))
    };
    let base = &types()[4]; // `settling`: SettlingParameters / SettlingResult reaching Track
    let with_extension_range = |message_name: &str| -> FileDescriptorSet {
        let mut set = base.descriptors.clone();
        let mut found = false;
        for file in &mut set.file {
            for message in &mut file.message_type {
                if message.name.as_deref() == Some(message_name) {
                    message.extension_range.push(ExtensionRange {
                        start: Some(100),
                        end: Some(200),
                        ..Default::default()
                    });
                    found = true;
                }
            }
        }
        assert!(found, "message {message_name} not found in descriptors");
        set
    };
    let description_for = |fds: &FileDescriptorSet| {
        let mut fields = vec![
            (1, text("Settling")),
            (2, text(&base.parameters)),
            (3, text(&base.result)),
            (4, LengthDelimited(fds.encode_to_vec())),
            (6, Varint(1)),
        ];
        for r in &base.roles {
            fields.push((7, encoded_role(r)));
        }
        description(fields)
    };

    let make_schema = |fds: FileDescriptorSet, measurement: MeasurementType| {
        Schema::new(
            fds,
            "ledare.format_test.TestParameters",
            "ledare.format_test.TestRequirements",
            "ledare.Condition",
            vec![measurement],
            &ports(),
        )
    };

    // 1. Conforming result is accepted by both `from_description` and `Schema::new`.
    let clean = MeasurementType::from_description(&base.name, &description_for(&base.descriptors))
        .expect("conforming description");
    assert!(make_schema(base.descriptors.clone(), clean).is_ok());

    // 2. Parameters may declare an extension range; only the result is restricted.
    let params_ext = with_extension_range("SettlingParameters");
    let with_ext_params =
        MeasurementType::from_description(&base.name, &description_for(&params_ext))
            .expect("parameters with extension range accepted");
    assert!(make_schema(params_ext, with_ext_params).is_ok());

    // 3. Result message itself declaring an extension range is refused by both
    // `from_description` and `Schema::new`.
    let direct_ext = with_extension_range("SettlingResult");
    let err = MeasurementType::from_description(&base.name, &description_for(&direct_ext))
        .expect_err("result with extension range refused");
    assert_eq!(
        err,
        "settling's description: ledare.format_test.SettlingResult declares an extension range, \
         which a measurement type's result may not: state the figure as a field of the result's \
         message"
    );
    let mut direct_type = base.clone();
    direct_type.descriptors = direct_ext.clone();
    let schema_err = make_schema(direct_ext, direct_type)
        .err()
        .expect("Schema::new refuses direct extension range");
    assert_eq!(
        schema_err,
        "settling: ledare.format_test.SettlingResult declares an extension range, which a \
         measurement type's result may not: state the figure as a field of the result's message"
    );

    // 4. Nested message reachable from the result (`Track`) declaring an
    // extension range is refused by both `from_description` and `Schema::new`.
    let nested_ext = with_extension_range("Track");
    let err = MeasurementType::from_description(&base.name, &description_for(&nested_ext))
        .expect_err("nested message with extension range refused");
    assert_eq!(
        err,
        "settling's description: ledare.format_test.Track declares an extension range, which a \
         measurement type's result may not: state the figure as a field of the result's message"
    );
    let mut nested_type = base.clone();
    nested_type.descriptors = nested_ext.clone();
    let schema_err = make_schema(nested_ext, nested_type)
        .err()
        .expect("Schema::new refuses nested extension range");
    assert_eq!(
        schema_err,
        "settling: ledare.format_test.Track declares an extension range, which a measurement \
         type's result may not: state the figure as a field of the result's message"
    );
}

#[test]
fn a_types_result_states_no_level() {
    // A field of a requirement's may state a level; one of a type's result
    // may not, so that a type that would give one is refused where its
    // description is read, before it plans, as a result's extension range
    // is: by `from_description` and `Schema::new`, of the result's own field
    // and of a nested message's.
    use buffa::UnknownFieldData::{LengthDelimited, Varint};
    use buffa::{ExtensionSet, MessageField};
    use buffa_descriptor::generated::descriptor::FieldOptions;
    use quantity_rust_proto::ledare::DIMENSION;

    let text = |text: &str| LengthDelimited(text.as_bytes().to_vec());
    let encoded_role = |r: &TypeRole| {
        LengthDelimited(description(vec![
            (1, text(&r.field)),
            (2, text(&r.reference)),
            (3, Varint(u64::from(r.repeated))),
        ]))
    };
    let base = &types()[4]; // `settling`: SettlingParameters / SettlingResult reaching Track
    let stated = |message_name: &str, field_name: &str, dimension: &str| -> FileDescriptorSet {
        let mut set = base.descriptors.clone();
        let mut found = false;
        for file in &mut set.file {
            for message in &mut file.message_type {
                if message.name.as_deref() != Some(message_name) {
                    continue;
                }
                for field in &mut message.field {
                    if field.name.as_deref() == Some(field_name) {
                        let mut options = FieldOptions::default();
                        options.set_extension(&DIMENSION, dimension.to_string());
                        field.options = MessageField::some(options);
                        found = true;
                    }
                }
            }
        }
        assert!(
            found,
            "{message_name}.{field_name} not found in descriptors"
        );
        set
    };
    let description_for = |fds: &FileDescriptorSet| {
        let mut fields = vec![
            (1, text("Settling")),
            (2, text(&base.parameters)),
            (3, text(&base.result)),
            (4, LengthDelimited(fds.encode_to_vec())),
            (6, Varint(1)),
        ];
        for r in &base.roles {
            fields.push((7, encoded_role(r)));
        }
        description(fields)
    };
    let make_schema = |fds: FileDescriptorSet, measurement: MeasurementType| {
        Schema::new(
            fds,
            "ledare.format_test.TestParameters",
            "ledare.format_test.TestRequirements",
            "ledare.Condition",
            vec![measurement],
            &ports(),
        )
    };
    for (message, field, dimension, refusal) in [
        (
            "SettlingResult",
            "kick",
            "dBV",
            "ledare.format_test.SettlingResult.kick: dimension \"dBV\" is a level, and a \
             measurement type gives a figure in its linear unit: state its linear unit's, as \
             \"V/V\" for dB or \"W\" for dBm",
        ),
        (
            "SettlingResult",
            "levels",
            "dBV",
            "ledare.format_test.SettlingResult.levels: dimension \"dBV\" is a level",
        ),
        (
            "Track",
            "error",
            "dB",
            "ledare.format_test.Track.error: dimension \"dB\" is a level",
        ),
    ] {
        let fds = stated(message, field, dimension);
        let err = MeasurementType::from_description(&base.name, &description_for(&fds))
            .expect_err("a result's level refused");
        assert!(
            err.starts_with(&format!("settling's description: {refusal}")),
            "{message}.{field}: {err}"
        );
        let mut measurement = base.clone();
        measurement.descriptors = fds.clone();
        let err = make_schema(fds, measurement)
            .err()
            .expect("Schema::new refuses a result's level");
        assert!(
            err.starts_with(&format!("settling: {refusal}")),
            "{message}.{field}: {err}"
        );
    }
    // A slope stays a figure that a type may give, as before.
    let slope = stated("SettlingResult", "kick", "dB/K");
    MeasurementType::from_description(&base.name, &description_for(&slope))
        .expect("a result's slope accepted");
}

#[test]
fn every_fixture_use_gives_each_parameter_once() {
    // As a proto, which no reader read: the typical DC state's fixture and
    // an activity's, each given its parameter twice.
    let mut spec = read_spec(SPEC).expect("the spec reads");
    let binding = crate::model::Binding {
        name: "level".to_string(),
        value: Expression {
            text: "condition().vdd / 2".to_string(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let twice = crate::model::FixtureUse {
        fixture: crate::model::Reference {
            name: "biased".to_string(),
            ..Default::default()
        }
        .into(),
        parameters: vec![binding.clone(), binding],
        ..Default::default()
    };
    spec.dc_states[0].fixture = twice.clone().into();
    spec.no_activity = Default::default();
    spec.activities.push(crate::model::Activity {
        name: "cycling".to_string(),
        fixture: twice.into(),
        stop: Expression {
            text: "q(\"10 us\")".to_string(),
            ..Default::default()
        }
        .into(),
        step: Expression {
            text: "q(\"1 ns\")".to_string(),
            ..Default::default()
        }
        .into(),
        period: Expression {
            text: "q(\"1 us\")".to_string(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    });
    let bench = read_bench(BENCH).expect("the bench reads");
    let given: Vec<String> = check(&bench, &spec, &schema())
        .into_iter()
        .map(|d| d.message)
        .filter(|message| message.contains("twice"))
        .collect();
    assert_eq!(given, ["level is given twice", "level is given twice"]);
}

#[test]
fn a_conditions_values_are_finite_in_a_proto_too() {
    let mut spec = read_spec(SPEC).expect("the spec reads");
    let Some(crate::model::axis::Kind::Temperatures(temperatures)) =
        &mut spec.tests[0].conditions[1].kind
    else {
        panic!("the second axis is of temperatures");
    };
    temperatures.values = vec![f64::NAN];
    let Some(crate::model::axis::Kind::Supplies(supplies)) = &mut spec.tests[0].conditions[2].kind
    else {
        panic!("the third axis is of supplies");
    };
    supplies.values = vec![f64::INFINITY];
    let mut bench = read_bench(BENCH).expect("the bench reads");
    let over = bench.measurements[3].at.get_or_insert_default();
    over.temperature = Some(f64::NEG_INFINITY);
    over.supply = Some(f64::NAN);
    assert_eq!(
        rendered(&check(&bench, &spec, &schema()), BENCH, SPEC),
        [
            "bench:64:18: a temperature, in degC, is a number, as 27 or 0.9",
            "bench:64:18: a supply, a fraction of the nominal one, is a number, as 27 or 0.9",
            "spec:7:48: a temperature, in degC, is a number, as 27 or 0.9",
            "spec:7:73: a supply, a fraction of the nominal one, is a number, as 27 or 0.9",
        ]
    );
}

// ---------------------------------------------------------------------------
// What the voltage divider's port added (proposals/done/measurements.md, step
// 6): what a limit holds, the PDK's descriptor, exact lengths, and a
// statistic of an expression of its population's figures.
// ---------------------------------------------------------------------------

const SPREAD: &str =
    r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma")"#;

fn spread_with(new: &str) -> Vec<String> {
    spec_with(SPREAD, new)
}

#[test]
fn a_limit_states_the_guideline_that_it_holds() {
    let holding = replaced(
        SPEC,
        SPREAD,
        r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma", holds = "RESISTOR_SIZE")"#,
    );
    assert_eq!(diagnostics(BENCH, &holding), Vec::<String>::new());
    let model = read_spec(&holding).expect("the spec reads");
    let held = model.tests[1].expectations[0].holds.as_option();
    assert_eq!(held.map(|holds| holds.name.as_str()), Some("RESISTOR_SIZE"));
    // A name of ledare.Holds, but its unset one.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma", holds = "HOLDS_UNSPECIFIED")"#
        ),
        [
            "spec:32:101: \"HOLDS_UNSPECIFIED\" is no guideline that a limit holds: they are RESISTOR_SIZE and SUPPLY_WIRING"
        ]
    );
    // A string, as a fixed value is.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma", holds = RESISTOR_SIZE)"#
        ),
        ["spec:32:101: what a limit holds, a guideline's name is a string, as \"...\""]
    );
    // Resistors' size by a spread alone, which reads sigma.
    assert_eq!(
        spec_with(
            r#"at_least(response.dc_gain, r().min_gain, label = "gain")"#,
            r#"at_least(response.dc_gain, r().min_gain, label = "gain", holds = "RESISTOR_SIZE")"#,
        ),
        [
            "spec:10:82: gain holds resistors' size, which only a spread of Monte Carlo samples holds, a standard deviation's bound, sigma(...), scaled, multiplied, divided, converted or its absolute value, and not shifted"
        ]
    );
    // A supply's wiring by a drop, in V.
    assert_eq!(
        spec_with(
            r#"at_least(response.dc_gain, r().min_gain, label = "gain")"#,
            r#"at_least(response.dc_gain, r().min_gain, label = "gain", holds = "SUPPLY_WIRING")"#,
        ),
        [
            "spec:10:82: gain holds a supply's wiring, which only a drop of a supply or ground holds, in V, and this is in V/V"
        ]
    );
    // A label, then what the limit holds, then the doc, as the printer
    // writes them.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, holds = "RESISTOR_SIZE", label = "offset_3sigma")"#
        ),
        Vec::<String>::new()
    );
    let printed = crate::print_spec(&read_spec(&holding).expect("the spec reads"));
    let label = printed.find(r#"label = "offset_3sigma""#);
    let holds = printed.find(r#"holds = "RESISTOR_SIZE""#);
    assert!(
        label.is_some() && holds.is_some() && label < holds,
        "{printed}"
    );
}

#[test]
fn a_spec_reads_the_pdks_descriptor() {
    // A class of its descriptor by its name, and its figures: a quantity in
    // its dimension, an integer named `*_nm` a length, any other a number.
    let reading = spread_with(
        r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(pdk().resistor_classes["poly_high"].sheet_resistance, q("1 ohm/sq"), label = "sheet"),
                at_least(pdk().resistor_classes["poly_high"].min_width_nm, pdk().grid_nm, label = "width"),
                at_most(pdk().resistor_classes["poly_high"].sheet_resistance * (pdk().resistor_classes["poly_high"].min_length_nm / pdk().resistor_classes["poly_high"].min_width_nm), q("1 Mohm"), label = "least")"#,
    );
    assert_eq!(reading, Vec::<String>::new());
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(pdk().resistor_classes["poly_high"].min_width_nm, q("1 V"), label = "width")"#,
        ),
        [
            "spec:33:76: width's value is in m and its limit in V, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    // A formula of the spec reads it, which an expectation reads.
    let formula = format!(
        "sheet = pdk().resistor_classes[\"poly_high\"].sheet_resistance\n\n{}",
        replaced(
            SPEC,
            SPREAD,
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(sheet, q("1 ohm/sq"), label = "sheet")"#
        )
    );
    assert_eq!(diagnostics(BENCH, &formula), Vec::<String>::new());
    // A list of classes is read by a class's name.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(pdk().resistor_classes.min_width_nm, q("1 nm"), label = "width")"#
        ),
        [
            "spec:33:26: pdk().resistor_classes is a list of named messages, of which an expression reads one, as pdk().resistor_classes[\"...\"]"
        ]
    );
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(pdk().resistor_classes["poly_high"].width, q("1 nm"), label = "width")"#
        ),
        [
            "spec:33:26: pdk().resistor_classes[\"poly_high\"] has no field width: its fields are name, description, cell, sheet_resistance, end_resistance, heads_in_model, min_width_nm, min_length_nm, fixed_width_nm, spice, noise and extracted_length_added_nm"
        ]
    );
    // A bench measures what is simulated.
    assert_eq!(
        bench_with(
            "vsource(condition().vdd, at = (6, 4)),",
            "vsource(condition().vdd + pdk().grid_nm * q(\"1 V/nm\"), at = (6, 4)),"
        ),
        ["bench:5:42: a spec's expectations alone read pdk(): a bench measures what is simulated"]
    );
    // Its descriptor's message is the block's descriptors', as the runner
    // decodes it by them.
    let without = |set: &mut FileDescriptorSet| {
        set.file
            .retain(|file| file.name.as_deref() != Some("ledare/pdk/pdk.proto"));
    };
    let mut lacking = descriptors();
    without(&mut lacking);
    // The tests' own type's descriptors are the block's.
    let mut described = types();
    for found in &mut described {
        without(&mut found.descriptors);
    }
    let schema = Schema::new(
        lacking,
        "ledare.format_test.TestParameters",
        "ledare.format_test.TestRequirements",
        "ledare.Condition",
        described,
        &ports(),
    )
    .expect("a schema without the PDK's descriptor");
    let spec = replaced(
        SPEC,
        SPREAD,
        r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(pdk().grid_nm, q("1 nm"), label = "grid")"#,
    );
    let (bench_model, spec_model) = (
        read_bench(BENCH).expect("the bench reads"),
        read_spec(&spec).expect("the spec reads"),
    );
    assert_eq!(
        rendered(&check(&bench_model, &spec_model, &schema), BENCH, &spec),
        [
            "spec:33:26: pdk() reads the PDK's descriptor, ledare.Pdk, which the block's descriptors lack: add //ledare/pdk:pdk_proto to its descriptor set"
        ]
    );
}

#[test]
fn an_exact_length_reads_as_a_quantity_of_length() {
    // In a spec's expectations and a bench's values, a quantity of length,
    // which a length of the PDK's descriptor divides into a ratio of
    // lengths, as squares.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(p().unit_length, q("1 um"), label = "length"),
                at_most(pdk().resistor_classes["poly_high"].sheet_resistance * (p().unit_length / pdk().resistor_classes["poly_high"].min_width_nm), q("1 Mohm"), label = "unit")"#
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        bench_with(
            "capacitor(r().load,",
            "capacitor(r().load / q(\"1 um\") * p().unit_length,"
        ),
        Vec::<String>::new()
    );
    // Of length, not of another dimension; and a ratio of lengths is no
    // number, so a resistance's estimate is in ohm/sq of squares.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(p().unit_length, q("1 V"), label = "length")"#
        ),
        [
            "spec:33:43: length's value is in m and its limit in V, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    // Whole, not by its fields.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset), r().max_offset, label = "offset_3sigma"),
                at_least(p().unit_length.um, q("1 um"), label = "length")"#
        ),
        [
            "spec:33:26: p().unit_length is a length, which an expression reads whole, as a quantity of length"
        ]
    );
}

#[test]
fn a_statistic_reads_an_expression_of_its_populations_figures() {
    // Of each sample's figures, and the names that the test reads.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset * 2 - r().max_offset), r().max_offset, label = "offset_3sigma")"#
        ),
        Vec::<String>::new()
    );
    // Of one population.
    let two = replaced(
        &replaced(
            SPEC,
            r#"offsets := monte_carlo(bench().offset, samples = 30),"#,
            r#"offsets := monte_carlo(bench().offset, samples = 30),
                others := monte_carlo(bench().offset, samples = 30),"#,
        ),
        SPREAD,
        r#"at_most(3 * sigma(offsets.offset - others.offset), r().max_offset, label = "offset_3sigma")"#,
    );
    assert_eq!(
        diagnostics(BENCH, &two),
        [
            "spec:33:52: sigma reads the figures of one population, each sample's or case's, and offsets and others are two"
        ]
    );
    // Of a population, not a measurement of one.
    let one = replaced(
        &replaced(
            SPEC,
            r#"offsets := monte_carlo(bench().offset, samples = 30),"#,
            r#"offsets := monte_carlo(bench().offset, samples = 30),
                single := bench().offset,"#,
        ),
        SPREAD,
        r#"at_most(3 * sigma(offsets.offset - single.offset), r().max_offset, label = "offset_3sigma")"#,
    );
    assert_eq!(
        diagnostics(BENCH, &one),
        [
            "spec:33:52: sigma reads a population of Monte Carlo samples, and single is a measurement of one: measure monte_carlo(bench().offset, samples = 50)"
        ]
    );
    // Of some figure of it.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(r().max_offset), r().max_offset, label = "offset_3sigma")"#
        ),
        [
            "spec:32:29: sigma reads a figure of a population of Monte Carlo samples, of a measure of the test, of cases and offsets, as sigma(offsets.offset)"
        ]
    );
    // Of no statistic.
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(sigma(offsets.offset)), r().max_offset, label = "offset_3sigma")"#
        ),
        [
            "spec:32:35: a statistic of a statistic: sigma reads a population's figures, each sample's or case's, and a statistic is of the whole population"
        ]
    );
}

// ---------------------------------------------------------------------------
// Axes of the block's own.
// ---------------------------------------------------------------------------

/// The bench whose swing reads an axis of the block's own, the level of its
/// fixture, `condition()["level"]`.
fn swept_bench() -> String {
    replaced(
        BENCH,
        "testbench(biased, level = condition().vdd / 2)",
        "testbench(biased, level = condition()[\"level\"])",
    )
}

/// A test that measures the swing at each level that it sweeps, and reads
/// the level besides.
const SWEPT: &str = r#"        "swing": test(
            conditions = corners("tt") * sweep("level", q("0.5 V"), q("900 mV")),
            measures = [swing := bench().swing],
            expect = [at_most(swing.high, condition()["level"] * 2, label = "high")],
        ),
"#;

/// The spec with `tests` first among its tests.
fn spec_testing(tests: &str) -> String {
    replaced(SPEC, "    tests = {\n", &format!("    tests = {{\n{tests}"))
}

#[test]
fn a_run_only_mark_chooses_by_an_axis_that_some_products_sweep() {
    // As a look's `where` does, of the products that sweep it.
    let marked = |written: &str| {
        spec_testing(&format!(
            r#"        "swing": test(
            run_only = {written},
            conditions = corners("tt") * sweep("level", q("0.5 V"), q("900 mV")) + corners("ss"),
            measures = [swing := bench().swing],
            expect = [at_most(swing.high, q("2 V"), label = "high")],
        ),
"#
        ))
    };
    let errs = diagnostics(BENCH, &marked(r#"sweep("level", q("0.5 V"))"#));
    assert!(errs.iter().all(|e| !e.contains("run_only")), "{errs:?}");
    // One that no product sweeps could choose none of them.
    let errs = diagnostics(BENCH, &marked(r#"sweep("other", q("1 V"))"#));
    assert!(
        errs.iter().any(|e| e
            .contains("test swing's run_only sweeps \"other\", which its conditions don't sweep")),
        "{errs:?}"
    );
}

#[test]
fn an_axis_of_the_block_s_own_reads_into_its_model_and_prints_as_written() {
    let spec = read_spec(&spec_testing(SWEPT)).expect("the spec reads");
    let swing = &spec.tests[0];
    assert_eq!(swing.name, "swing");
    let Some(crate::model::axis::Kind::Sweep(sweep)) = &swing.conditions[1].kind else {
        panic!("an axis of the block's own");
    };
    assert_eq!(sweep.name.name, "level");
    assert_eq!((sweep.name.place.line, sweep.name.place.column), (7, 48));
    let texts: Vec<&str> = sweep.values.iter().map(|v| v.text.as_str()).collect();
    assert_eq!(texts, ["q(\"0.5 V\")", "q(\"900 mV\")"]);
    assert_eq!(
        (sweep.values[1].place.line, sweep.values[1].place.column),
        (7, 69)
    );
    // Its values print as written, each in its unit.
    let printed = crate::print_tests::round_trips_spec(&spec);
    assert!(
        printed.contains(
            "conditions = corners(\"tt\") * sweep(\"level\", q(\"0.5 V\"), q(\"900 mV\")),"
        ),
        "{printed}"
    );
    // A test of the spec sweeps it, so the bench's swing reads it, as the
    // test's expectation does.
    assert_eq!(
        diagnostics(&swept_bench(), &spec_testing(SWEPT)),
        Vec::<String>::new()
    );
}

#[test]
fn an_axis_reads_through_formulas_and_formulas_of_conditions_sweep_it() {
    let bench = format!(
        "half = condition()[\"level\"] / 2\n\n{}",
        replaced(
            BENCH,
            "testbench(biased, level = condition().vdd / 2)",
            "testbench(biased, level = half * 2)",
        )
    );
    let spec = format!(
        "sweeps = sweep(\"level\", q(\"0.5 V\"), q(\"900 mV\"))\ntwice = condition()[\"level\"] * 2\n\n{}",
        spec_testing(
            r#"        "swing": test(
            conditions = corners("tt") * sweeps,
            measures = [swing := bench().swing],
            expect = [at_most(swing.high, twice, label = "high")],
        ),
"#
        )
    );
    assert_eq!(diagnostics(&bench, &spec), Vec::<String>::new());
    // Its axes in another order, the conditions in another.
    let reordered = replaced(
        &spec,
        "conditions = corners(\"tt\") * sweeps,",
        "conditions = sweeps * corners(\"tt\"),",
    );
    assert_eq!(diagnostics(&bench, &reordered), Vec::<String>::new());
    // A test that doesn't sweep it reads it through the bench's formula,
    // which its measure's instance reads.
    let unswept = replaced(
        &spec,
        "            conditions = corners(\"tt\") * sweeps,\n",
        "",
    );
    assert_eq!(
        diagnostics(&bench, &unswept),
        [
            "spec:1:1: the formula sweeps is read nowhere: read it, or remove it",
            "spec:10:42: test swing measures bench().swing, which reads half, which reads condition()[\"level\"], at the bench's 61:39, and its conditions don't sweep level: sweep it in them, as sweep(\"level\", ...), or measure an instance that reads none",
            "spec:11:43: twice, which reads condition()[\"level\"], reads an axis of the block's own that test swing's conditions don't sweep, which they do as sweep(\"level\", ...)",
        ]
    );
}

#[test]
fn a_tests_conditions_are_a_sum_of_products_as_conditions_py_joins_them() {
    // A sum at a test's conditions and in a formula of conditions, which a
    // product multiplies; each reads into its model and prints as written.
    let product = "conditions = corners(\"tt\", \"ss\") * temperatures(-40, 125) * supplies(0.9, 1.1) * passive_corners(),";
    let sum = "corners(\"tt\") * temperatures(-40, 27, 125) + corners(\"ff\", \"fs\") * temperatures(-40)";
    let written = replaced(SPEC, product, &format!("conditions = {sum},"));
    assert_eq!(diagnostics(BENCH, &written), Vec::<String>::new());
    let spec = read_spec(&written).expect("the spec reads");
    let response = &spec.tests[0];
    assert_eq!((response.conditions.len(), response.added.len()), (2, 1));
    assert_eq!(response.added[0].axes.len(), 2);
    // Broken before its `+` where it doesn't fit on one line.
    let printed = crate::print_tests::round_trips_spec(&spec);
    assert!(
        printed.contains(
            "conditions = corners(\"tt\") * temperatures(-40, 27, 125)\n            + corners(\"ff\", \"fs\") * temperatures(-40),"
        ),
        "{printed}"
    );
    let formula = format!(
        "matching = {sum}\n\n{}",
        replaced(SPEC, product, "conditions = matching * supplies(0.9, 1.1),")
    );
    assert_eq!(diagnostics(BENCH, &formula), Vec::<String>::new());
    let spec = read_spec(&formula).expect("the spec reads");
    let Some(crate::model::formula::Value::Conditions(conditions)) = &spec.formulas[0].value else {
        panic!("a formula of conditions");
    };
    assert_eq!((conditions.axes.len(), conditions.added.len()), (2, 1));
    let printed = crate::print_tests::round_trips_spec(&spec);
    assert!(
        printed.contains(&format!("matching = {sum}\n")),
        "{printed}"
    );
    // A sum written inside a product, and a term that is no axis.
    for (conditions, why) in [
        (
            "conditions = corners(\"tt\") * (temperatures(-40) + temperatures(27)),",
            "spec:7:43: a product of conditions multiplies axes and formulas of conditions, and no sum written in it: bind the sum to a formula, both = corners(\"tt\") + corners(\"ff\") * temperatures(-40), and multiply by its name",
        ),
        (
            "conditions = corners(\"tt\") + 1,",
            "spec:7:42: an axis of conditions is corners(...), passive_corners(...), temperatures(...), supplies(...), sweep(...), points(...) or a formula of conditions, by its name",
        ),
    ] {
        assert_eq!(spec_with(product, conditions), [why], "{conditions}");
    }
    // An axis of the block's own that one product sweeps and another
    // doesn't, which the swing reads at each condition; and one that a
    // product sweeps twice, through a formula's sum.
    let half = replaced(
        &spec_testing(SWEPT),
        "conditions = corners(\"tt\") * sweep(\"level\", q(\"0.5 V\"), q(\"900 mV\")),",
        "conditions = corners(\"tt\") * sweep(\"level\", q(\"0.5 V\"), q(\"900 mV\")) + corners(\"ss\"),",
    );
    assert_eq!(
        diagnostics(&swept_bench(), &half),
        [
            "spec:8:42: test swing measures bench().swing, which reads condition()[\"level\"] at the bench's 59:39, and its conditions don't sweep level: sweep it in them, as sweep(\"level\", ...), or measure an instance that reads none",
            "spec:9:43: condition()[\"level\"] reads an axis of the block's own that test swing's conditions don't sweep, which they do as sweep(\"level\", ...)",
        ]
    );
    let both = replaced(
        &spec_testing(SWEPT),
        "conditions = corners(\"tt\") * sweep(\"level\", q(\"0.5 V\"), q(\"900 mV\")),",
        "conditions = corners(\"tt\") * sweep(\"level\", q(\"0.5 V\")) + corners(\"ss\") * sweep(\"level\", q(\"900 mV\")),",
    );
    assert_eq!(diagnostics(&swept_bench(), &both), Vec::<String>::new());
    let twice = format!(
        "ladder = sweep(\"level\", q(\"0.5 V\")) + corners(\"ss\")\n\n{}",
        replaced(
            &spec_testing(SWEPT),
            "conditions = corners(\"tt\") * sweep(\"level\", q(\"0.5 V\"), q(\"900 mV\")),",
            "conditions = sweep(\"level\", q(\"900 mV\")) * ladder,",
        )
    );
    assert_eq!(
        diagnostics(&swept_bench(), &twice),
        [
            "spec:1:16: test swing's conditions sweep level twice, and a condition has one value of it: sweep it once"
        ]
    );
    // A model, as a GUI edits the proto, that would print otherwise than it
    // reads: a product that a sum adds empty, or adding its own, and a sum
    // whose first product is empty.
    let read = read_spec(&written).expect("the spec reads");
    let mut edited = read.clone();
    edited.tests[0].added[0].axes.clear();
    let mut nested = read.clone();
    let inner = nested.tests[0].added[0].clone();
    nested.tests[0].added[0].added.push(inner);
    let mut first = read.clone();
    first.tests[0].conditions.clear();
    for (model, why) in [
        (
            edited,
            "a sum of conditions adds products of one axis or more, and one that it adds is empty",
        ),
        (
            nested,
            "a product that a sum of conditions adds adds none of its own: write each in the sum, a * b + c + d",
        ),
        (
            first,
            "a sum of conditions starts with a product of one axis or more, and its first is empty: none is the nominal condition, which adds no products",
        ),
    ] {
        let messages: Vec<String> = crate::structure::spec(&model)
            .iter()
            .map(|d| d.message.clone())
            .collect();
        assert_eq!(messages, [why]);
    }
}

#[test]
fn an_axis_is_read_only_where_a_test_sweeps_it() {
    // The bench reads an axis that no test sweeps.
    assert_eq!(
        diagnostics(&swept_bench(), SPEC),
        [
            "bench:59:39: condition()[\"level\"] reads an axis of the block's own, which no test of the spec sweeps: sweep it in the conditions of the tests that read it, as sweep(\"level\", q(\"5 uA\"), q(\"20 uA\"))"
        ]
    );
    // A test measures an instance that reads it, and doesn't sweep it.
    let unswept = r#"        "unswept": test(
            measures = [swing := bench().swing],
            expect = [at_most(swing.high, q("1 V"), label = "high")],
        ),
"#;
    assert_eq!(
        diagnostics(&swept_bench(), &spec_testing(&format!("{SWEPT}{unswept}"))),
        [
            "spec:12:42: test unswept measures bench().swing, which reads condition()[\"level\"] at the bench's 59:39, and its conditions don't sweep level: sweep it in them, as sweep(\"level\", ...), or measure an instance that reads none"
        ]
    );
    // An expectation reads it, itself or through a formula, where its test
    // doesn't sweep it.
    let read = r#"        "unswept": test(expect = [at_most(condition()["level"], twice, label = "level")]),
"#;
    let spec = format!(
        "twice = condition()[\"level\"] * 2\n\n{}",
        spec_testing(&format!("{SWEPT}{read}"))
    );
    assert_eq!(
        diagnostics(&swept_bench(), &spec),
        [
            "spec:13:43: condition()[\"level\"] reads an axis of the block's own that test unswept's conditions don't sweep, which they do as sweep(\"level\", ...)",
            "spec:13:65: twice, which reads condition()[\"level\"], reads an axis of the block's own that test unswept's conditions don't sweep, which they do as sweep(\"level\", ...)",
        ]
    );
}

#[test]
fn a_dc_state_or_an_activity_reads_no_axis_of_the_block_s_own() {
    // A DC state's value reads it.
    let state = "\"buffer\": dc_state(bench().buffer, typical = True)";
    let spec = replaced(
        &spec_testing(SWEPT),
        state,
        "\"biased\": dc_state(testbench(bench().biased, level = condition()[\"level\"]), typical = True)",
    );
    assert_eq!(
        diagnostics(&swept_bench(), &spec),
        [
            "spec:2:71: the DC state biased reads condition()[\"level\"], and a check builds it at a condition of its own, the nominal one or its use's, which sweeps no axis of the block's own: give it a value of its own"
        ]
    );
    // Its fixture reads it.
    let bench = replaced(
        &swept_bench(),
        "\"VIN\": vsource(level, at = (6, 14)),",
        "\"VIN\": vsource(condition()[\"level\"] + level * 0, at = (6, 14)),",
    );
    let spec = replaced(
        &spec_testing(SWEPT),
        state,
        "\"biased\": dc_state(testbench(bench().biased, level = q(\"1 V\")), typical = True)",
    );
    assert_eq!(
        diagnostics(&bench, &spec),
        [
            "spec:2:55: the DC state biased builds bench().biased, which reads condition()[\"level\"] at the bench's 29:24, and a check builds it at a condition of its own, the nominal one or its use's, which sweeps no axis of the block's own: make the value a parameter of the fixture's, which the DC state biased gives"
        ]
    );
    // An activity's times read it.
    let spec = replaced(
        &spec_testing(SWEPT),
        "    no_activity = \"biased at DC\",\n",
        "    activities = {\"run\": activity(bench().buffer, stop = q(\"1 us\") * condition()[\"level\"] / q(\"1 V\"), step = q(\"1 ns\"), period = q(\"1 us\"))},\n",
    );
    assert_eq!(
        diagnostics(&swept_bench(), &spec),
        [
            "spec:3:70: the activity run reads condition()[\"level\"], and a check builds it at a condition of its own, the nominal one or its use's, which sweeps no axis of the block's own: give it a value of its own"
        ]
    );
}

#[test]
fn an_axis_s_sweeps_are_of_one_dimension_and_a_test_sweeps_it_once() {
    let swept = |conditions: &str| {
        diagnostics(
            &swept_bench(),
            &spec_testing(&replaced(
                SWEPT,
                "corners(\"tt\") * sweep(\"level\", q(\"0.5 V\"), q(\"900 mV\"))",
                conditions,
            )),
        )
    };
    assert_eq!(
        swept("sweep(\"level\", q(\"0.5 V\"), q(\"1 A\"))"),
        [
            "spec:7:32: the axis level has values in V and in A, of two dimensions: an axis's values are of one, as conditions.py's sweep holds them"
        ]
    );
    assert_eq!(
        swept("sweep(\"level\", q(\"0.5 V\")) * sweep(\"level\", q(\"1 V\"))"),
        [
            "spec:7:61: test swing's conditions sweep level twice, and a condition has one value of it: sweep it once"
        ]
    );
    // Every sweep of one name across the spec is of one dimension, which
    // the bench's reads are typed in.
    let other = r#"        "other": test(
            conditions = sweep("level", q("1 A")),
            expect = [at_most(layout().area, r().max_area, label = "area")],
        ),
"#;
    assert_eq!(
        diagnostics(&swept_bench(), &spec_testing(&format!("{SWEPT}{other}"))),
        [
            "spec:12:32: the axis level is swept in V at 7:48 and here in A, two dimensions: condition()[\"level\"] reads one quantity across the spec, the bench's reads too, so every sweep of it is of one dimension"
        ]
    );
}

#[test]
fn an_axis_is_named_as_a_test_is_and_its_values_are_quantities_written_in_place() {
    let swept = |conditions: &str| {
        diagnostics(
            &swept_bench(),
            &spec_testing(&replaced(
                SWEPT,
                "sweep(\"level\", q(\"0.5 V\"), q(\"900 mV\"))",
                conditions,
            )),
        )
    };
    assert_eq!(
        swept("sweep(\"level\", 0.5)"),
        [
            "spec:7:57: an axis's value is a quantity, as conditions.py's sweep takes one, and 0.5 is a number: write q(\"0.5 1\")"
        ]
    );
    assert_eq!(
        swept("sweep(\"level\", q(\"1 V\") * 2)"),
        [
            "spec:7:57: an axis's value is a quantity written in place, as q(\"5 uA\") or q(\"-1 1\"), which nothing computes"
        ]
    );
    assert_eq!(
        swept("sweep(\"level\", high)"),
        [
            "spec:7:57: an axis's value is a quantity written in place, as q(\"5 uA\"): high is a name, and a formula stands where an expression does, which this isn't"
        ]
    );
    assert_eq!(
        swept("sweep(\"level\")"),
        [
            "spec:7:42: sweep takes the axis's name, a string, and its values, each a quantity written in place, as sweep(\"iin\", q(\"5 uA\"), q(\"20 uA\"))"
        ]
    );
    assert_eq!(
        swept("sweep(\"vdd\", q(\"1 V\"))"),
        [
            "spec:7:48: \"vdd\" is the condition's own: an axis of the block's is named apart from the condition's dimensions and fields, corner, passive_corner, temperature_c, supply_scale, use_supply_scale, sample, mismatch, process, vdd, temperature and supply"
        ]
    );
    assert_eq!(
        swept("sweep(\"Level\", q(\"1 V\"))"),
        [
            "spec:7:48: \"Level\" is no name of an axis: a name is a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
        ]
    );
    // A name that the file quotes is written as the printer writes it, so
    // that it reads back, not as Rust's Debug, `"bad\u{7}"`: an axis's and
    // a test's alike.
    assert_eq!(
        swept("sweep(\"bad\\x07\", q(\"1 V\"))"),
        [
            "spec:7:48: \"bad\\u0007\" is no name of an axis: a name is a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
        ]
    );
}

#[test]
fn a_refused_name_is_shown_as_the_file_writes_it() {
    // A test's name, a dict's key, which the file quotes: as the printer
    // writes it, so that it reads back.
    assert_eq!(
        spec_with("\"response\": test(", "\"bad\\x07\": test("),
        [
            "spec:6:9: \"bad\\u0007\" is no name of tests: a name is a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
        ]
    );
}

#[test]
fn an_axis_is_read_by_its_name_alone() {
    let read = |value: &str| {
        diagnostics(
            &swept_bench(),
            &spec_testing(&replaced(SWEPT, "condition()[\"level\"] * 2", value)),
        )
    };
    assert_eq!(
        read("condition()[\"level\"].volts"),
        ["spec:9:43: condition()[\"level\"] is a quantity, an axis's value, which has no fields"]
    );
    assert_eq!(
        read("condition()[\"vdd\"]"),
        [
            "spec:9:43: condition()[\"vdd\"] reads an axis of the block's own, and vdd is the condition's: an expression reads its fields as condition().vdd"
        ]
    );
    assert_eq!(
        read("condition()[\"step\"]"),
        [
            "spec:9:43: condition()[\"step\"] reads an axis of the block's own, which no test of the spec sweeps: they sweep level; sweep it in the conditions of the tests that read it, as sweep(\"step\", q(\"5 uA\"), q(\"20 uA\"))"
        ]
    );
    // A bench checked alone, with no spec, sweeps none.
    let bench = read_bench(&swept_bench()).expect("the bench reads");
    assert_eq!(
        rendered(&check_bench(&bench, &schema()), &swept_bench(), SPEC),
        [
            "bench:59:39: condition()[\"level\"] reads an axis of the block's own, which no test of the spec sweeps: sweep it in the conditions of the tests that read it, as sweep(\"level\", q(\"5 uA\"), q(\"20 uA\"))"
        ]
    );
}

#[test]
fn a_model_s_axis_is_held_to_the_reader_s_rules() {
    let bench = read_bench(&swept_bench()).expect("the bench reads");
    let mut spec = read_spec(&spec_testing(SWEPT)).expect("the spec reads");
    let Some(crate::model::axis::Kind::Sweep(sweep)) = &mut spec.tests[0].conditions[1].kind else {
        panic!("an axis of the block's own");
    };
    sweep.name.get_or_insert_default().name = "sample".to_string();
    sweep.values[0].text = "q(\"1 V\") + q(\"1 V\")".to_string();
    sweep.values.push(Expression {
        text: "levels".to_string(),
        ..Default::default()
    });
    let messages: Vec<String> = check(&bench, &spec, &schema())
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    // The bench's read first, then the spec's in its order, a value pushed
    // without a place before every placed one.
    assert_eq!(
        messages,
        [
            "condition()[\"level\"] reads an axis of the block's own, which no test of the spec sweeps: sweep it in the conditions of the tests that read it, as sweep(\"level\", q(\"5 uA\"), q(\"20 uA\"))",
            "an axis's value is a quantity written in place, as q(\"5 uA\"): levels is a name, and a formula stands where an expression does, which this isn't",
            "\"sample\" is the condition's own: an axis of the block's is named apart from the condition's dimensions and fields, corner, passive_corner, temperature_c, supply_scale, use_supply_scale, sample, mismatch, process, vdd, temperature and supply",
            "an axis's value is a quantity written in place, as q(\"5 uA\") or q(\"-1 1\"), which nothing computes",
            "condition()[\"level\"] reads an axis of the block's own, which no test of the spec sweeps: sweep it in the conditions of the tests that read it, as sweep(\"level\", q(\"5 uA\"), q(\"20 uA\"))",
        ]
    );
}

/// A spec of two tests, `a` and `b`, each sweeping the axis `gain` over
/// `a` and `b`, the values' texts, and each reading it as a ratio of
/// amplitudes, `to(condition()["gain"], "V/V")`.
fn two_sweeps(a: &str, b: &str) -> Vec<String> {
    let test = |name: &str, values: &str| {
        format!(
            "        \"{name}\": test(\n            conditions = sweep(\"gain\", {values}),\n            expect = [at_most(to(condition()[\"gain\"], \"V/V\"), q(\"2 V/V\"), label = \"gain\")],\n        ),\n"
        )
    };
    diagnostics(
        BENCH,
        &spec_testing(&format!("{}{}", test("a", a), test("b", b))),
    )
}

#[test]
fn every_unit_of_an_axis_is_of_one_dimension_and_one_kind_with_every_other() {
    // dB is of a dimension of its own, of no linear unit's.
    assert_eq!(
        two_sweeps("q(\"0 dB\")", "q(\"0 dB\"), q(\"1 W/W\")"),
        [
            "spec:11:32: the axis gain is swept in dB at 7:32 and here in W/W, two dimensions: condition()[\"gain\"] reads one quantity across the spec, the bench's reads too, so every sweep of it is of one dimension"
        ]
    );
    // A level first, then a linear unit of its dimension: one dimension and
    // two kinds, every two units, not each against the first.
    assert_eq!(
        two_sweeps("q(\"0 dBm\"), q(\"1 mW\")", "q(\"0 dBm\"), q(\"1 W\")"),
        [
            "spec:7:32: the axis gain is swept in dBm, a level, and in mW, linear: each read of condition()[\"gain\"] is typed in one unit, which every value of the axis must be read as, and a level's arithmetic isn't a linear value's, as dBm and mW are of one dimension and not one kind: state every value in mW, or every one in dBm",
            "spec:11:32: the axis gain is swept in mW at 7:32, linear, and in dBm, a level: each read of condition()[\"gain\"] is typed in one unit, which every value of the axis must be read as, and a level's arithmetic isn't a linear value's, as mW and dBm are of one dimension and not one kind: state every value in dBm, or every one in mW",
        ]
    );
    // Linear units of one dimension, prefixed or not, each read in its own
    // where the runner reads it: fine.
    assert_eq!(
        two_sweeps("q(\"1 V/V\"), q(\"500 mV/V\")", "q(\"2 V/V\")"),
        Vec::<String>::new()
    );
    // An axis swept in dB is read in dB, a dimension of its own, which
    // to() states as no ratio.
    assert_eq!(
        two_sweeps("q(\"0 dB\"), q(\"6 dB\")", "q(\"3 dB\")"),
        [
            "spec:8:31: can't state dB (at 8:34) in V/V: \"dB\" doesn't convert to \"V/V\": dB is the level of a ratio, which doesn't say whether the ratio is of amplitudes or of powers, and converts to no linear unit; to(...) states a value in a unit of its own dimension; amplitude_ratio(x) or power_ratio(x) states a value in dB as a ratio, of amplitudes or of powers",
            "spec:12:31: can't state dB (at 12:34) in V/V: \"dB\" doesn't convert to \"V/V\": dB is the level of a ratio, which doesn't say whether the ratio is of amplitudes or of powers, and converts to no linear unit; to(...) states a value in a unit of its own dimension; amplitude_ratio(x) or power_ratio(x) states a value in dB as a ratio, of amplitudes or of powers",
        ]
    );
}

/// The diagnostics of a spec with `formulas` at its top and a test `x` of
/// `conditions` that expects `value` at most `limit`.
fn one_axis(formulas: &str, conditions: &str, value: &str, limit: &str) -> Vec<String> {
    let test = format!(
        "        \"x\": test(\n            conditions = {conditions},\n            expect = [at_most({value}, {limit}, label = \"x\")],\n        ),\n"
    );
    diagnostics(BENCH, &format!("{formulas}{}", spec_testing(&test)))
}

#[test]
fn every_read_of_an_axis_types_at_each_of_its_units() {
    // Linear units of one dimension, each valid, and their powers past a
    // unit expression's bounds at the second, where the runner reads it:
    // yV^20 is a power of ten of -480.
    let swept = "sweep(\"x\", q(\"1 V\"), q(\"1 yV\"))";
    assert_eq!(
        one_axis("", swept, "condition()[\"x\"] ** 20", "q(\"2 V^20\")"),
        [
            "spec:8:31: where condition()[\"x\"] is in yV, as a sweep of it states: can't raise yV (at 8:31) to the power 20 (at 8:51): unit \"yV^20\": an exponent or a power of ten past range; an exponent of a dimensioned value is a fraction of whole numbers up to 99, as (1/3)"
        ]
    );
    // Through a formula, at the formula, which no read of it repeats.
    assert_eq!(
        one_axis(
            "twenty = condition()[\"x\"] ** 20\n\n",
            swept,
            "twenty",
            "q(\"2 V^20\")"
        ),
        [
            "spec:1:10: where condition()[\"x\"] is in yV, as a sweep of it states: can't raise yV (at 1:10) to the power 20 (at 1:30): unit \"yV^20\": an exponent or a power of ten past range; an exponent of a dimensioned value is a fraction of whole numbers up to 99, as (1/3)"
        ]
    );
    // Each unit's power within them: fine.
    assert_eq!(
        one_axis(
            "",
            "sweep(\"x\", q(\"1 V\"), q(\"500 mV\"))",
            "condition()[\"x\"] ** 2",
            "q(\"2 V^2\")"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn every_read_of_a_table_types_at_each_of_its_cases_units() {
    // A table's cases of one dimension, each valid, and a power past a unit
    // expression's bounds at the second's, where the runner reads it:
    // yV^20 is a power of ten of -480.
    let chosen = "chosen = {0: q(\"1 V\"), 1: to(q(\"1 V\"), \"yV\")}[condition()[\"case\"]]\n";
    let case = "sweep(\"case\", q(\"0 1\"), q(\"1 1\"))";
    let past = |at: &str, read: &str, power: &str| {
        format!(
            "{at}: can't raise yV (at {read}) to the power 20 (at {power}): unit \"yV^20\": an exponent or a power of ten past range; an exponent of a dimensioned value is a fraction of whole numbers up to 99, as (1/3)"
        )
    };
    assert_eq!(
        one_axis(
            &format!("{chosen}\n"),
            case,
            "chosen ** 20",
            "q(\"1 V^20\")"
        ),
        [past(
            "spec:10:31: where chosen is its case 1, in yV",
            "10:31",
            "10:41"
        )]
    );
    // At a case that no test reaches too, as a table means the same at each
    // use and its cases are typed where they are written.
    assert_eq!(
        one_axis(
            &format!("{chosen}\n"),
            "sweep(\"case\", q(\"0 1\"))",
            "chosen ** 20",
            "q(\"1 V^20\")"
        ),
        [past(
            "spec:10:31: where chosen is its case 1, in yV",
            "10:31",
            "10:41"
        )]
    );
    // Through a formula, at the formula, which no read of it repeats.
    assert_eq!(
        one_axis(
            &format!("{chosen}twenty = chosen ** 20\n\n"),
            case,
            "twenty",
            "q(\"1 V^20\")"
        ),
        [past(
            "spec:2:10: where chosen is its case 1, in yV",
            "2:10",
            "2:20"
        )]
    );
    // Through a table that reads it, over another axis: at their cases
    // together, the outer's that reads the inner a choice of its own.
    assert_eq!(
        one_axis(
            "inner = {0: q(\"1 V\"), 1: to(q(\"1 V\"), \"yV\")}[condition()[\"case\"]]\nouter = {0: q(\"1 V\"), 1: inner}[condition()[\"other\"]]\n\n",
            &format!("{case} * sweep(\"other\", q(\"0 1\"), q(\"1 1\"))"),
            "outer ** 20",
            "q(\"1 V^20\")",
        ),
        [past(
            "spec:11:31: where inner is its case 1, in yV, and outer is its case 1",
            "11:31",
            "11:40"
        )]
    );
    // The tables over one axis take their cases of one key together, as
    // one condition chooses each one's: a yV beside a V at each key, never
    // two, whose product would be past the bounds.
    assert_eq!(
        one_axis(
            "a = {0: to(q(\"1 V\"), \"yV\"), 1: q(\"1 V\")}[condition()[\"case\"]]\nb = {0: q(\"1 V\"), 1: to(q(\"1 V\"), \"yV\")}[condition()[\"case\"]]\n\n",
            case,
            "a ** 10 * b ** 10",
            "q(\"1 V^20\")",
        ),
        Vec::<String>::new()
    );
    // Cases of one unit are one choice, as keys that read every table
    // alike are, so that four cases of V make no combination.
    assert_eq!(
        one_axis(
            "level = {0: q(\"1 V\"), 1: q(\"2 V\"), 2: q(\"3 V\"), 3: q(\"4 V\")}[condition()[\"case\"]]\n\n",
            "sweep(\"case\", q(\"0 1\"), q(\"1 1\"), q(\"2 1\"), q(\"3 1\"))",
            "level ** 20",
            "q(\"1 V^20\")",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn the_tables_cases_and_the_axes_units_make_at_most_their_bound_of_combinations() {
    // Two tables of five units each, over two axes, make 25 combinations:
    // refused at the second, whose cases make it more than 16.
    let five = |name: &str, axis: &str| {
        format!(
            "{name} = {{0: q(\"1 V\"), 1: q(\"1 mV\"), 2: q(\"1 uV\"), 3: q(\"1 nV\"), 4: q(\"1 pV\")}}[condition()[\"{axis}\"]]\n"
        )
    };
    let values = "q(\"0 1\"), q(\"1 1\"), q(\"2 1\"), q(\"3 1\"), q(\"4 1\")";
    let found = one_axis(
        &format!("{}{}\n", five("x", "case"), five("y", "other")),
        &format!("sweep(\"case\", {values}) * sweep(\"other\", {values})"),
        "x * y",
        "q(\"1 V^2\")",
    );
    assert_eq!(
        found,
        [
            "spec:2:5: the axes of the block's own and the tables over them are read in more than 16 combinations of their units and their cases, at each of which the checker types every read of them: state the cases of y, a table of other, in fewer units, as in V"
        ]
    );
}

#[test]
fn a_unit_whose_normative_spelling_passes_the_grammars_bounds_is_read() {
    // g^34 is linear and a dimension's, whose normative spelling alone the
    // grammar's bounds refuse: no level of a ratio, so its axis reads as
    // the literal does.
    assert_eq!(
        one_axis(
            "",
            "sweep(\"x\", q(\"1 g^34\"), q(\"2 g^34\"))",
            "condition()[\"x\"]",
            "q(\"3 g^34\")"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        one_axis("", "corners(\"tt\")", "q(\"1 g^34\")", "q(\"3 g^34\")"),
        Vec::<String>::new()
    );
}

#[test]
fn the_axes_units_make_at_most_their_bound_of_combinations() {
    // Five axes of two units each make 32 combinations, at each of which
    // the checker would type every read: refused at the fifth's sweep.
    let swept: Vec<String> = ["a", "b", "c", "d", "e"]
        .iter()
        .map(|name| format!("sweep(\"{name}\", q(\"1 V\"), q(\"1 mV\"))"))
        .collect();
    assert_eq!(
        one_axis("", &swept.join(" * "), "layout().area", "r().max_area"),
        [
            "spec:7:168: the axes of the block's own are swept in more than 16 combinations of their units, at each of which the checker types every read of them: state e's values in fewer units, as in V"
        ]
    );
    assert_eq!(
        one_axis("", &swept[..4].join(" * "), "layout().area", "r().max_area"),
        Vec::<String>::new()
    );
}

#[test]
fn a_test_that_reads_the_drawn_cells_size_measures_nothing() {
    // A check before layout leaves such a test whole to the check after
    // layout, so it may lose no measure with it.
    let found = spec_with(
        "                    label = \"threshold\",\n                ),\n            ],",
        "                    label = \"threshold\",\n                ),\n                at_most(layout().width, r().max_area / q(\"1 m\"), label = \"width\"),\n            ],",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].ends_with(
            "width reads the drawn cell's size, layout().area or layout().width, in test offset, which measures offsets and cases: give the size a test of its own, without measures, which the check before layout leaves to the check after layout whole"
        ),
        "{found:?}"
    );
    // Alone in its test, as the spec's area, it measures nothing.
    assert_eq!(diagnostics(BENCH, SPEC), Vec::<String>::new());
}

// ---------------------------------------------------------------------------
// A switch and the controlled sources.
// ---------------------------------------------------------------------------

/// The buffer's CL, then a switch from its output to a held net, which its
/// supply's half controls, a vcvs that buffers the held net and a vccs that
/// the buffer drives: on lines 8, 9 and 10 of the bench, each connection on a net.
const SWITCH: &str = r#"switch(on = q("1 kohm"), off = q("1e12 ohm"), threshold = condition().vdd / 2, width = q("0.1 V"), at = (40, 14))"#;

fn switched_with(old: &str, new: &str) -> String {
    let bench = replaced(
        BENCH,
        "        \"CL\": capacitor(r().load, at = (28, 14)),\n",
        &format!(
            "        \"CL\": capacitor(r().load, at = (28, 14)),\n        \"SW\": {},\n        \"EBUF\": vcvs(q(\"1 V/V\"), at = (50, 14)),\n        \"GSUM\": vccs(q(\"1 mS\"), at = (60, 14)),\n",
            replaced(SWITCH, old, new)
        ),
    );
    replaced(
        &bench,
        "        label(net(\"vss\"), at = term(\"CL.b\")),\n",
        concat!(
            "        label(net(\"vss\"), at = term(\"CL.b\")),\n",
            "        label(net(\"out\"), at = term(\"SW.a\")),\n",
            "        label(net(\"held\"), at = term(\"SW.b\")),\n",
            "        label(net(\"vdd\"), at = term(\"SW.cp\")),\n",
            "        label(net(\"vss\"), at = term(\"SW.cn\")),\n",
            "        label(net(\"buffered\"), at = term(\"EBUF.p\")),\n",
            "        label(net(\"vss\"), at = term(\"EBUF.n\")),\n",
            "        label(net(\"held\"), at = term(\"EBUF.cp\")),\n",
            "        label(net(\"vss\"), at = term(\"EBUF.cn\")),\n",
            "        label(net(\"summed\"), at = term(\"GSUM.p\")),\n",
            "        label(net(\"vss\"), at = term(\"GSUM.n\")),\n",
            "        label(net(\"buffered\"), at = term(\"GSUM.cp\")),\n",
            "        label(net(\"vss\"), at = term(\"GSUM.cn\")),\n",
        ),
    )
}

fn switched() -> String {
    switched_with("", "")
}

#[test]
fn a_switch_and_the_controlled_sources_read_check_and_print() {
    let text = switched();
    assert_eq!(diagnostics(&text, SPEC), Vec::<String>::new());
    let bench = read_bench(&text).expect("the bench reads");
    let elements = &bench.fixtures[0].elements;
    let names: Vec<&str> = elements.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["DUT", "VDD", "VIN", "CL", "SW", "EBUF", "GSUM"]);
    let Some(element::Kind::Switch(switch)) = &elements[4].kind else {
        panic!("SW is a switch");
    };
    let written: Vec<(&str, &str)> = crate::switch_values(switch)
        .into_iter()
        .map(|(value, written)| (value.keyword, written.text.as_str()))
        .collect();
    assert_eq!(
        written,
        [
            ("on", "q(\"1 kohm\")"),
            ("off", "q(\"1e12 ohm\")"),
            ("threshold", "condition().vdd / 2"),
            ("width", "q(\"0.1 V\")"),
        ]
    );
    let Some(element::Kind::Vcvs(buffer)) = &elements[5].kind else {
        panic!("EBUF is a vcvs");
    };
    assert_eq!(buffer.value.text, "q(\"1 V/V\")");
    let Some(element::Kind::Vccs(summer)) = &elements[6].kind else {
        panic!("GSUM is a vccs");
    };
    assert_eq!(summer.value.text, "q(\"1 mS\")");
    // Its values by keyword, in their signature's order, then its place;
    // a controlled source's one value by position, as a passive's.
    let printed = crate::print_bench(&bench);
    assert!(
        printed.contains(concat!(
            "        \"SW\": switch(\n",
            "            on = q(\"1 kohm\"),\n",
            "            off = q(\"1e12 ohm\"),\n",
            "            threshold = condition().vdd / 2,\n",
            "            width = q(\"0.1 V\"),\n",
            "            at = (40, 14),\n",
            "        ),\n",
            "        \"EBUF\": vcvs(q(\"1 V/V\"), at = (50, 14)),\n",
            "        \"GSUM\": vccs(q(\"1 mS\"), at = (60, 14)),\n",
        )),
        "{printed}"
    );
    assert_eq!(
        crate::format(&printed, File::Bench).expect("it formats"),
        printed
    );
}

#[test]
fn a_switch_writes_each_of_its_four_values() {
    let keywords = "on = ..., off = ..., threshold = ... and width = ...";
    for (old, missing) in [
        ("on = q(\"1 kohm\"), ", "on"),
        ("off = q(\"1e12 ohm\"), ", "off"),
        ("threshold = condition().vdd / 2, ", "threshold"),
        ("width = q(\"0.1 V\"), ", "width"),
    ] {
        assert_eq!(
            diagnostics(&switched_with(old, ""), SPEC),
            [format!(
                "bench:8:15: SW is a switch without its {missing}: a switch writes {keywords}, none of which has a default"
            )]
        );
    }
    assert_eq!(
        diagnostics(
            &switched_with(
                "off = q(\"1e12 ohm\"), threshold = condition().vdd / 2, ",
                ""
            ),
            SPEC
        ),
        [format!(
            "bench:8:15: SW is a switch without its off and threshold: a switch writes {keywords}, none of which has a default"
        )]
    );
    // Its values by keyword alone, and the controlled sources' by position.
    assert_eq!(
        diagnostics(
            &switched_with("switch(on = ", "switch(q(\"1 ohm\"), on = "),
            SPEC
        ),
        ["bench:8:22: switch takes no argument by position"]
    );
    assert_eq!(
        diagnostics(
            &replaced(
                &switched(),
                "vcvs(q(\"1 V/V\"),",
                "vcvs(gain = q(\"1 V/V\"),"
            ),
            SPEC
        ),
        [
            "bench:9:17: vcvs takes one argument by position, not 0",
            "bench:9:22: vcvs has no keyword gain: vcvs's keywords are at, flip and turn"
        ]
    );
    // A model edited as a proto is held to the same, at its element.
    let mut bench = read_bench(&switched()).expect("the bench reads");
    let Some(element::Kind::Switch(switch)) = &mut bench.fixtures[0].elements[4].kind else {
        panic!("SW is a switch");
    };
    switch.width = Default::default();
    let found: Vec<String> = check(&bench, &read_spec(SPEC).expect("the spec reads"), &schema())
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(
        found,
        [format!(
            "SW is a switch without its width: a switch writes {keywords}, none of which has a default"
        )]
    );
}

#[test]
fn a_switchs_and_a_controlled_sources_values_are_of_their_dimensions() {
    assert_eq!(
        diagnostics(
            &switched_with("on = q(\"1 kohm\")", "on = q(\"1 kV\")"),
            SPEC
        ),
        ["bench:8:27: SW's on resistance, of a switch, is of dimension ohm, and this is in kV"]
    );
    assert_eq!(
        diagnostics(
            &switched_with("off = q(\"1e12 ohm\")", "off = r().load"),
            SPEC
        ),
        ["bench:8:46: SW's off resistance, of a switch, is of dimension ohm, and this is in F"]
    );
    assert_eq!(
        diagnostics(
            &switched_with(
                "threshold = condition().vdd / 2",
                "threshold = p().bias_current"
            ),
            SPEC
        ),
        ["bench:8:73: SW's threshold, of a switch, is of dimension V, and this is in A"]
    );
    assert_eq!(
        diagnostics(
            &switched_with("width = q(\"0.1 V\")", "width = q(\"0.1 s\")"),
            SPEC
        ),
        ["bench:8:102: SW's width, of a switch, is of dimension V, and this is in s"]
    );
    assert_eq!(
        diagnostics(
            &replaced(&switched(), "vcvs(q(\"1 V/V\")", "vcvs(q(\"1 S\")"),
            SPEC
        ),
        [
            "bench:9:22: EBUF's gain, of a voltage-controlled voltage source, is of dimension V/V, and this is in S"
        ]
    );
    assert_eq!(
        diagnostics(
            &replaced(&switched(), "vccs(q(\"1 mS\")", "vccs(q(\"1 V/V\")"),
            SPEC
        ),
        [
            "bench:10:22: GSUM's transconductance, of a voltage-controlled current source, is of dimension S, and this is in V/V"
        ]
    );
    // A gain in dB is none of V/V's, as dB converts to no linear unit, and
    // a conversion that names amplitudes or powers states it as one; a
    // transconductance in A/V is one of S.
    assert_eq!(
        diagnostics(
            &replaced(&switched(), "vcvs(q(\"1 V/V\")", "vcvs(q(\"20 dB\")"),
            SPEC
        ),
        [
            "bench:9:22: EBUF's gain, of a voltage-controlled voltage source, is of dimension V/V, and this is in dB: a value in dB converts to no linear unit, and amplitude_ratio(x) or power_ratio(x) states it as a ratio, of amplitudes or of powers"
        ]
    );
    assert_eq!(
        diagnostics(
            &replaced(
                &replaced(
                    &switched(),
                    "vcvs(q(\"1 V/V\")",
                    "vcvs(amplitude_ratio(q(\"20 dB\")) * q(\"1 V/V\")"
                ),
                "vccs(q(\"1 mS\")",
                "vccs(q(\"1 mA\") / q(\"1 V\")"
            ),
            SPEC
        ),
        Vec::<String>::new()
    );
    // A ratio in 1, or a number, stands for a gain in V/V, as like units
    // cancel.
    for gain in ["amplitude_ratio(q(\"20 dB\"))", "10", "q(\"10 A/A\")"] {
        assert_eq!(
            diagnostics(
                &replaced(&switched(), "vcvs(q(\"1 V/V\")", &format!("vcvs({gain}")),
                SPEC
            ),
            Vec::<String>::new(),
            "{gain}"
        );
    }
}

#[test]
fn a_switchs_values_read_what_an_elements_values_read() {
    // The biased fixture's own parameter, the block's parameters and
    // requirements, and the condition, in a switch beside its RL.
    let text = replaced(
        &replaced(
            BENCH,
            "        \"RL\": resistor(q(\"10 kohm\"), at = (28, 14)),\n",
            "        \"RL\": resistor(q(\"10 kohm\"), at = (28, 14)),\n        \"SW\": switch(on = q(\"1 V\") / p().bias_current, off = q(\"1e12 ohm\"), threshold = level, width = r().max_offset * condition().supply_scale, at = (40, 14)),\n",
        ),
        "        label(net(\"vss\"), at = term(\"RL.b\")),\n",
        "        label(net(\"vss\"), at = term(\"RL.b\")),\n        label(net(\"out\"), at = term(\"SW.a\")),\n        label(net(\"held\"), at = term(\"SW.b\")),\n        label(net(\"inp\"), at = term(\"SW.cp\")),\n        label(net(\"vss\"), at = term(\"SW.cn\")),\n",
    );
    assert_eq!(diagnostics(&text, SPEC), Vec::<String>::new());
}

#[test]
fn a_switch_and_the_controlled_sources_terminals_are_named() {
    assert_eq!(
        diagnostics(
            &replaced(
                &switched(),
                "label(net(\"vdd\"), at = term(\"SW.cp\"))",
                "label(net(\"vdd\"), at = term(\"SW.g\"))"
            ),
            SPEC
        ),
        [
            "bench:8:9: connection `cp` of `SW` is on no net: connect it with a wire, a label, or a port flag",
            "bench:25:9: label for net `vdd` names `SW.g`, but `SW` has no connection `g` (its connections are `a`, `b`, `cp`, `cn`)"
        ]
    );
    assert_eq!(
        crate::ElementKind::Switch.connections(),
        ["a", "b", "cp", "cn"]
    );
    assert_eq!(
        crate::ElementKind::Vcvs.connections(),
        ["p", "n", "cp", "cn"]
    );
    assert_eq!(
        crate::ElementKind::Vccs.connections(),
        ["p", "n", "cp", "cn"]
    );
}

#[test]
fn points_axis_binds_columns_including_int32_parameters_and_formats() {
    // A `points` column in `1` binds to an `int32` parameter (`per_decade`)
    // just as a table's number does, while a second column binds a fixture's
    // voltage parameter and an expectation reads both.
    let bench = replaced(
        &replaced(
            BENCH,
            "per_decade = 10,",
            "per_decade = condition()[\"steps\"],",
        ),
        "level = condition().vdd / 2",
        "level = condition()[\"level\"]",
    );
    let spec = r#"transitions = points(
    "point",
    columns = ["level", "steps"],
    rows = [[q("0.5 V"), q("10 1")], [q("900 mV"), q("20 1")]],
)

spec(
    dc_states = {
        "buffer": dc_state(bench().buffer, typical = True),
    },
    no_activity = "biased at DC",
    tests = {
        "response": test(
            conditions = corners("tt") * transitions,
            measures = [gain := bench().response, swing := bench().swing],
            expect = [
                at_least(gain.dc_gain, r().min_gain, label = "dc_gain"),
                at_least(swing.high, condition()["level"], label = "level"),
            ],
        ),
    },
)
"#;
    assert_eq!(diagnostics(&bench, spec), Vec::<String>::new());
    // Canonical formatting keeps `points(...)` broken cleanly when past 100
    // columns, breaks `rows` one row per line when `rows` itself exceeds 100
    // columns, and round-trips identically.
    assert_eq!(crate::format(spec, File::Spec), Ok(spec.to_string()));
    let wide_rows = replaced(
        spec,
        "rows = [[q(\"0.5 V\"), q(\"10 1\")], [q(\"900 mV\"), q(\"20 1\")]],",
        "rows = [\n        [q(\"0.5 V\"), q(\"10 1\")],\n        [q(\"900 mV\"), q(\"20 1\")],\n        [q(\"1.1 V\"), q(\"30 1\")],\n        [q(\"1.2 V\"), q(\"40 1\")],\n    ],",
    );
    assert_eq!(diagnostics(&bench, &wide_rows), Vec::<String>::new());
    assert_eq!(crate::format(&wide_rows, File::Spec), Ok(wide_rows));
    let short_spec = r#"spec(
    dc_states = {
        "buffer": dc_state(bench().buffer, typical = True),
    },
    no_activity = "biased at DC",
    tests = {
        "response": test(
            conditions = points("point", columns = ["level", "steps"], rows = [[q("1 V"), q("10 1")]]),
            measures = [gain := bench().response],
            expect = [at_least(gain.dc_gain, r().min_gain, label = "dc_gain")],
        ),
    },
)
"#;
    assert_eq!(diagnostics(&bench, short_spec), Vec::<String>::new());
    let formatted_short = crate::format(short_spec, File::Spec).expect("formats");
    assert_eq!(
        crate::format(&formatted_short, File::Spec),
        Ok(formatted_short)
    );

    // A `points` column of the wrong dimension for an `int32` parameter is
    // refused at the argument.
    let bad_dim = replaced(spec, "q(\"10 1\")", "q(\"10 V\")");
    let bad_dim = replaced(&bad_dim, "q(\"20 1\")", "q(\"20 V\")");
    assert_eq!(
        diagnostics(&bench, &bad_dim),
        ["bench:55:26: per_decade is a number, and this is in V"]
    );
}

#[test]
fn points_structural_and_semantic_refusals() {
    let base = r#"spec(
    dc_states = {"buffer": dc_state(bench().buffer, typical = True)},
    no_activity = "biased at DC",
    tests = {
        "t": test(
            conditions = points(
                "pair",
                columns = ["a", "b"],
                rows = [
                    [q("0 1"), q("1 V")],
                    [q("1 1"), q("2 mV")],
                ],
            ),
            measures = [gain := bench().response],
            expect = [at_least(gain.dc_gain, r().min_gain, label = "dc_gain")],
        ),
    },
)
"#;
    assert_eq!(diagnostics(BENCH, base), Vec::<String>::new());

    // Wrong row length: refused at the row's place, both from text and from
    // a constructed model.
    let ragged = replaced(base, "[q(\"1 1\"), q(\"2 mV\")]", "[q(\"1 1\")]");
    assert_eq!(
        diagnostics(BENCH, &ragged),
        [
            "spec:11:21: row 2 of points(\"pair\", ...) has 1 value, and it has 2 columns (a and b): give one value per column"
        ]
    );
    let mut model = read_spec(base).expect("reads");
    let Some(crate::model::axis::Kind::Points(points)) = &mut model.tests[0].conditions[0].kind
    else {
        panic!("points");
    };
    points.rows[1].values.pop();
    let model_errors: Vec<String> = check(&read_bench(BENCH).expect("bench"), &model, &schema())
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        model_errors,
        [
            "row 2 of points(\"pair\", ...) has 1 value, and it has 2 columns (a and b): give one value per column"
        ]
    );

    // Empty columns, empty rows, duplicate column, reserved names, non-quantity.
    assert_eq!(
        diagnostics(
            BENCH,
            &replaced(base, "columns = [\"a\", \"b\"]", "columns = []")
        ),
        ["spec:8:27: points takes at least one column, as columns = [\"before\", \"after\"]"]
    );
    assert_eq!(
        diagnostics(
            BENCH,
            &replaced(
                base,
                "rows = [\n                    [q(\"0 1\"), q(\"1 V\")],\n                    [q(\"1 1\"), q(\"2 mV\")],\n                ]",
                "rows = []"
            )
        ),
        ["spec:9:24: points takes at least one row, as rows = [[q(\"0 1\"), q(\"7 1\")]]"]
    );
    assert_eq!(
        diagnostics(
            BENCH,
            &replaced(base, "columns = [\"a\", \"b\"]", "columns = [\"a\", \"a\"]")
        ),
        ["spec:8:33: points has column \"a\" twice: name each column once"]
    );
    assert!(
        diagnostics(
            BENCH,
            &replaced(
                base,
                "columns = [\"a\", \"b\"]",
                "columns = [\"vdd\", \"b\"]"
            )
        )[0]
        .contains("\"vdd\" is the condition's own: a column of points")
    );
    assert!(
        diagnostics(BENCH, &replaced(base, "q(\"2 mV\")", "2"))[0]
            .contains("an axis's value is a quantity")
    );

    // Column dimension mismatch within one table: points at the offending value.
    assert_eq!(
        diagnostics(BENCH, &replaced(base, "q(\"2 mV\")", "q(\"2 A\")")),
        [
            "spec:11:32: column b of points(\"pair\", ...) has values in V and in A, of two dimensions: a column's values are of one dimension"
        ]
    );

    // Column kind mismatch (`dBV` beside `mV`).
    let kind_mix = replaced(base, "q(\"1 V\")", "q(\"0 dBV\")");
    assert!(
        diagnostics(BENCH, &kind_mix)[0].contains("spec:11:32: column b of points(\"pair\", ...)")
            && diagnostics(BENCH, &kind_mix)[0].contains("of one dimension and not one kind")
    );

    // Column unit choices retyped across all units (`Choice` handles columns as sweeps).
    let extreme = replaced(
        &replaced(base, "q(\"2 mV\")", "q(\"1 yV\")"),
        "at_least(gain.dc_gain, r().min_gain, label = \"dc_gain\")",
        "at_least(condition()[\"b\"] ** 20, q(\"1 V^20\"), label = \"p\")",
    );
    let extreme_diags = diagnostics(BENCH, &extreme);
    assert_eq!(extreme_diags.len(), 1, "{extreme_diags:?}");
    assert!(
        extreme_diags[0].contains("condition()[\"b\"] is in yV")
            && extreme_diags[0].contains("past range"),
        "{extreme_diags:?}"
    );

    // Reading the points axis name itself instead of one of its columns.
    let read_axis = replaced(
        base,
        "at_least(gain.dc_gain, r().min_gain, label = \"dc_gain\")",
        "at_least(condition()[\"pair\"], q(\"0 1\"), label = \"bad\")",
    );
    assert_eq!(
        diagnostics(BENCH, &read_axis),
        [
            "spec:15:32: condition()[\"pair\"] reads the points axis pair, not one of its columns: read one of its columns, a and b"
        ]
    );

    // Column with the same name as its own `points` axis.
    let self_col = replaced(
        base,
        "columns = [\"a\", \"b\"]",
        "columns = [\"pair\", \"b\"]",
    );
    assert_eq!(
        diagnostics(BENCH, &self_col),
        [
            "spec:8:28: column \"pair\" of points(\"pair\", ...) has the same name as its axis: a column is read and is no axis, so name them apart"
        ]
    );

    // An axis's name is a sweep's or a points table's, never both in a spec.
    let both_kinds = replaced(
        base,
        "\"t\": test(",
        "\"s\": test(\n            conditions = sweep(\"pair\", q(\"0 1\")),\n            measures = [gain := bench().response],\n            expect = [at_least(gain.dc_gain, r().min_gain, label = \"dc_gain\")],\n        ),\n        \"t\": test(",
    );
    assert!(
        diagnostics(BENCH, &both_kinds)
            .iter()
            .any(|d| d.contains("an axis's name is a sweep's or a table of points', never both")),
        "{:?}",
        diagnostics(BENCH, &both_kinds)
    );

    // Two `points` tables of one axis name with different columns.
    let diff_cols = replaced(
        base,
        "\"t\": test(",
        "\"t0\": test(\n            conditions = points(\"pair\", columns = [\"b\", \"a\"], rows = [[q(\"1 V\"), q(\"0 1\")]]),\n            measures = [gain := bench().response],\n            expect = [at_least(gain.dc_gain, r().min_gain, label = \"dc_gain\")],\n        ),\n        \"t\": test(",
    );
    assert!(
        diagnostics(BENCH, &diff_cols)
            .iter()
            .any(|d| d.contains("every table of one axis's name has the same columns")),
        "{:?}",
        diagnostics(BENCH, &diff_cols)
    );

    // A product assigning a name twice: sweep * points, points * sweep, and
    // points * points sharing a column.
    let dup_sweep_points = replaced(
        base,
        "conditions = points(",
        "conditions = sweep(\"a\", q(\"0 1\")) * points(",
    );
    assert_eq!(
        diagnostics(BENCH, &dup_sweep_points),
        [
            "spec:8:28: test t's conditions assign a twice, and a condition has one value of it: assign it once"
        ]
    );
    let dup_points_points = replaced(
        base,
        "            ),\n            measures",
        "            ) * points(\"other\", columns = [\"b\", \"c\"], rows = [[q(\"1 V\"), q(\"2 A\")]]),\n            measures",
    );
    assert_eq!(
        diagnostics(BENCH, &dup_points_points),
        [
            "spec:13:44: test t's conditions assign b twice, and a condition has one value of it: assign it once"
        ]
    );

    // A column of `points` doesn't choose a table of cases: both when `a` is
    // only a points column and when `a` is a sweep in another test.
    let table_on_column = format!(
        "chosen = {{0: q(\"1 V\"), 1: q(\"2 V\")}}[condition()[\"a\"]]\n\n{}",
        replaced(
            base,
            "at_least(gain.dc_gain, r().min_gain, label = \"dc_gain\")",
            "at_least(chosen, q(\"0 V\"), label = \"chosen\")",
        )
    );
    assert_eq!(
        diagnostics(BENCH, &table_on_column),
        [
            "spec:1:37: a table's key is an axis swept with sweep(...), and a is a column of points(\"pair\", ...): a column of points doesn't choose a table of cases"
        ]
    );
    let mixed_table = format!(
        "chosen = {{0: q(\"1 V\"), 1: q(\"2 V\")}}[condition()[\"a\"]]\n\n{}",
        replaced(
            base,
            "\"t\": test(",
            "\"swept\": test(\n            conditions = sweep(\"a\", q(\"0 1\"), q(\"1 1\")),\n            measures = [gain := bench().response],\n            expect = [at_least(chosen, q(\"0 V\"), label = \"chosen\")],\n        ),\n        \"t\": test(",
        )
    );
    // Test `swept` uses `chosen` with `sweep("a", ...)` -> allowed!
    assert_eq!(diagnostics(BENCH, &mixed_table), Vec::<String>::new());
    // Test `t` uses `chosen` with `points("pair", columns = ["a", "b"], ...)` -> refused!
    let mixed_table_used = replaced(
        &mixed_table,
        "expect = [at_least(gain.dc_gain, r().min_gain, label = \"dc_gain\")],",
        "expect = [at_least(chosen, q(\"0 V\"), label = \"chosen\")],",
    );
    assert_eq!(
        diagnostics(BENCH, &mixed_table_used),
        [
            "spec:22:32: chosen, a table of a, is read by test t, whose conditions assign a as a column of points(\"pair\", ...): a table's key is an axis swept with sweep(...), not a column of points"
        ]
    );
}

#[test]
fn derived_values_read_type_in_order_and_print_canonically() {
    // Plain arithmetic, chained derived values in order, collection reductions
    // (`sum`, `greatest`, `least`, `peak_to_peak`), a Monte Carlo statistic
    // with `holds = "RESISTOR_SIZE"` propagation, a numeric derived value
    // scaling a statistic, a derived value read in a limit, a derived value
    // reading a spec formula (marking the formula as used), a derived value
    // reading `layout().area` in a measureless test, framework names as
    // derived names (Stick's rule), and the same derived name in two tests.
    let spec = r#"gain_margin = q("1 V/V")

spec(
    dc_states = {"buffer": dc_state(bench().buffer, typical = True)},
    no_activity = "biased at DC",
    no_steering = "a buffer of a DC level",
    tests = {
        "response": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125),
            measures = [response := bench().response, levels := bench().levels],
            derived = [
                base_gain := response.dc_gain - gain_margin,
                layout := base_gain + q("2 V/V"),
                bound := r().min_gain,
            ],
            expect = [
                at_least(layout, bound, label = "gain"),
                within(levels.voltages["out"], condition().vdd / 2, absolute = r().max_offset, label = "level"),
            ],
        ),
        "offset": test(
            measures = [
                offsets := monte_carlo(bench().offset, samples = 30),
                cases := gradients(bench().offset),
            ],
            derived = [
                k := 3,
                s := sigma(offsets.offset),
                spread := k * s,
                slope := threshold_sensitivity(cases.offset),
                layout := q("1 mV"),
            ],
            expect = [
                at_most(spread, r().max_offset + layout, label = "offset_3sigma", holds = "RESISTOR_SIZE"),
                at_most(slope, r().max_offset / process().threshold_gradient, label = "threshold"),
            ],
        ),
        "area": test(
            derived = [a := layout().area, padded := a * 1.1],
            expect = [at_most(padded, r().max_area, label = "area")],
        ),
        "settled": test(
            measures = [step := bench().settling],
            derived = [
                total := sum(step.levels),
                hi := greatest(step.levels),
                lo := least(step.levels),
                pp := peak_to_peak(step.levels),
                combined := hi - lo + total * 0,
            ],
            expect = [
                at_most(combined, r().max_offset, label = "combined"),
                at_most(pp, r().max_offset, label = "pp"),
            ],
        ),
    },
)
"#;
    assert_eq!(diagnostics(BENCH, spec), Vec::<String>::new());

    // Canonical formatting keeps `derived` between `measures` and `expect`,
    // omits empty `derived = []`, and round-trips collection reductions.
    let parsed = read_spec(spec).expect("spec parses");
    let settled = parsed
        .tests
        .iter()
        .find(|t| t.name == "settled")
        .expect("settled");
    assert_eq!(settled.derived.len(), 5);
    assert!(settled.derived[0].sum);
    assert!(settled.derived[1].greatest);
    assert!(settled.derived[2].least);
    assert!(settled.derived[3].peak_to_peak);
    assert!(
        !settled.derived[4].sum
            && !settled.derived[4].greatest
            && !settled.derived[4].least
            && !settled.derived[4].peak_to_peak
    );

    let with_empty = replaced(
        SPEC,
        "measures = [response := bench().response, levels := bench().levels],",
        "measures = [response := bench().response, levels := bench().levels],\n            derived = [],",
    );
    let formatted = crate::format(&with_empty, File::Spec).expect("formats");
    assert!(!formatted.contains("derived = []"), "{formatted}");
    assert_eq!(formatted, crate::format(SPEC, File::Spec).expect("formats"));

    // `peak_to_peak` in `derived` types in `difference_unit` (`K` of `degC`),
    // a level's `greatest` in its unit, and a derived value can read a
    // collection's `keyed` dict.
    let with_diff_and_keyed = format!(
        "swings = {{\"out\": q(\"1 V\")}}\n\n{}",
        replaced(
            SPEC,
            "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],",
            concat!(
                "derived = [\n",
                "                pp_level := greatest(to(step.levels, \"dBV\")),\n",
                "                weighted := sum(step.levels * swings),\n",
                "            ],\n",
                "            expect = [\n",
                "                at_most(pp_level, q(\"6 dBV\"), label = \"pp_level\"),\n",
                "                at_most(weighted, q(\"1 V^2\"), label = \"weighted\"),\n",
                "            ],",
            ),
        )
    );
    assert_eq!(
        diagnostics(BENCH, &with_diff_and_keyed),
        Vec::<String>::new()
    );
}

#[test]
fn derived_values_refuse_clashes_cycles_unused_and_multiple_reductions() {
    let with_derived = |derived_clause: &str, expect_clause: &str| {
        let s = replaced(
            SPEC,
            "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],",
            &format!("derived = [{derived_clause}],\n            expect = [{expect_clause}],"),
        );
        diagnostics(BENCH, &s)
    };

    // Reader refusals: dict syntax, missing `:=`, duplicate name, Python keyword,
    // `each(...)` and `worst(...)`, nested collection reduction inside arithmetic.
    let dict_derived = replaced(
        SPEC,
        "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],",
        "derived = {\"k\": step.kick},\n            expect = [at_most(k, r().max_offset, label = \"kick\")],",
    );
    assert!(
        diagnostics(BENCH, &dict_derived)
            .iter()
            .any(|d| d.contains("derived are labelled where they stand, in a list")),
        "{:?}",
        diagnostics(BENCH, &dict_derived)
    );
    assert!(
        with_derived(
            "k := each(step.levels)",
            "at_most(k, r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("a derived value holds one figure, not each(...)'s several")),
    );
    assert!(
        with_derived(
            "k := worst(step.levels)",
            "at_most(k, r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("a derived value holds one figure, not worst(...)'s several")),
    );
    assert!(
        with_derived(
            "k := 2 * greatest(step.levels)",
            "at_most(k, r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("stands as an expectation's or derived value's whole value")),
    );
    assert!(
        with_derived(
            "k := step.kick, k := step.kick",
            "at_most(k, r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("derived has k twice")),
    );
    assert!(
        with_derived(
            "if := step.kick",
            "at_most(step.kick, r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| !d.is_empty()),
    );

    // Name clashes with a measure of the same test and with a spec formula.
    assert_eq!(
        with_derived(
            "step := q(\"1 V\")",
            "at_most(step.kick, r().max_offset, label = \"k\")"
        ),
        [
            "spec:48:24: step is a measure and a derived value of test settled: name them apart",
            "spec:48:24: the derived value step of test settled is read nowhere: read it, or remove it",
        ]
    );
    let formula_clash = format!(
        "margin = q(\"1 V\")\n\n{}",
        replaced(
            SPEC,
            "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],",
            "derived = [margin := step.kick],\n            expect = [at_most(margin, r().max_offset, label = \"k\")],",
        )
    );
    assert!(
        diagnostics(BENCH, &formula_clash)
            .iter()
            .any(|d| d.contains("margin is a formula")
                && d.contains("derived value of test settled")),
        "{:?}",
        diagnostics(BENCH, &formula_clash)
    );

    // Ordering: self-reference and forward reference.
    assert_eq!(
        with_derived(
            "a := a + q(\"1 V\")",
            "at_most(a, r().max_offset, label = \"k\")"
        ),
        ["spec:48:29: a reads itself: a derived value reads the derived values bound above it"]
    );
    assert_eq!(
        with_derived(
            "a := b + q(\"1 V\"), b := step.kick",
            "at_most(a, r().max_offset, label = \"k\")"
        ),
        ["spec:48:29: b is bound below a: a derived value reads the derived values bound above it"]
    );

    // Field access on a derived value is refused.
    assert_eq!(
        with_derived(
            "a := step.kick",
            "at_most(a.x, r().max_offset, label = \"k\")"
        ),
        ["spec:49:31: a is a derived value, which has no fields: read it whole, as a"]
    );

    // Unused derived value is refused.
    assert_eq!(
        with_derived(
            "unused := step.kick",
            "at_most(step.kick, r().max_offset, label = \"k\")"
        ),
        [
            "spec:48:24: the derived value unused of test settled is read nowhere: read it, or remove it"
        ]
    );

    // One reduction per `derived` entry:
    // 1. Two statistics in one `derived` entry are refused.
    assert!(
        with_derived(
            "bad := abs(threshold_sensitivity(shifts.levels[\"out\"])) * process().threshold_gradient + abs(current_factor_sensitivity(shifts.levels[\"out\"])) * process().current_factor_gradient",
            "at_most(bad, r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("a derived value holds at most one reduction, and this reads both threshold_sensitivity(...) and current_factor_sensitivity(...)")),
    );
    assert!(
        with_derived(
            "bad := sigma(steps.levels[\"out\"]) + mean(steps.levels[\"out\"])",
            "at_most(bad, r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("a derived value holds at most one reduction, and this reads both sigma(...) and mean(...)")),
    );
    // 2. Collection reduction wrapping a gradient sensitivity inside `derived`
    //    is refused.
    for word in [
        "sum",
        "greatest",
        "least",
        "peak_to_peak",
        "greatest_to_least_ratio",
    ] {
        assert!(
            with_derived(
                &format!("bad := {word}(threshold_sensitivity(shifts.levels))"),
                "at_most(bad, q(\"1 V/(V/m)\"), label = \"k\")"
            )
            .iter()
            .any(|d| d.contains(&format!(
                "a derived value holds at most one reduction, and {word}(...) holds threshold_sensitivity(...)"
            ))),
            "{word} inside derived should be refused",
        );
    }
    // 3. Collection reduction wrapping a Monte Carlo statistic in derived.
    assert!(
        with_derived(
            "bad := greatest(sigma(steps.levels))",
            "at_most(bad, r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("greatest(...) reduces quantities across a collection, and this is a statistic of Monte Carlo samples")),
    );
    // 4. Regression: every form accepted on main outside `derived` stays
    //    accepted — including arithmetic combining two gradient sensitivities,
    //    `each`/`worst`/`sum`/`greatest`/`least`/`peak_to_peak` over gradient
    //    sensitivities, and gradient sensitivities in limits.
    let combined_gradient_forms = replaced(
        SPEC,
        "at_most(step.kick, r().max_offset, label = \"kick\")",
        concat!(
            "at_most(abs(threshold_sensitivity(shifts.levels[\"out\"])) * process().threshold_gradient + abs(current_factor_sensitivity(shifts.levels[\"out\"])) * process().current_factor_gradient, r().max_offset, label = \"grad_sum\"),\n",
            "                at_most(each(abs(threshold_sensitivity(shifts.levels)) * process().threshold_gradient + abs(current_factor_sensitivity(shifts.levels)) * process().current_factor_gradient), r().max_offset, label = \"grad_each_{}\"),\n",
            "                at_most(worst(abs(threshold_sensitivity(shifts.levels)) * process().threshold_gradient + abs(current_factor_sensitivity(shifts.levels)) * process().current_factor_gradient), r().max_offset, label = \"grad_worst\"),\n",
            "                at_most(sum(abs(threshold_sensitivity(shifts.levels)) * process().threshold_gradient + abs(current_factor_sensitivity(shifts.levels)) * process().current_factor_gradient), r().max_offset, label = \"grad_sum_all\"),\n",
            "                at_most(sum(threshold_sensitivity(shifts.levels)), q(\"1 V/(V/m)\"), label = \"grad_sum_one\"),\n",
            "                at_most(greatest(threshold_sensitivity(shifts.levels)), q(\"1 V/(V/m)\"), label = \"grad_greatest\"),\n",
            "                at_least(least(threshold_sensitivity(shifts.levels)), q(\"-1 V/(V/m)\"), label = \"grad_least\"),\n",
            "                at_most(peak_to_peak(threshold_sensitivity(shifts.levels)), q(\"1 V/(V/m)\"), label = \"grad_pp\"),\n",
            "                within(threshold_sensitivity(shifts.levels[\"out\"]), threshold_sensitivity(shifts.levels[\"out\"]), absolute = q(\"1 V/(V/m)\"), label = \"grad_limit\")",
        ),
    );
    assert_eq!(
        diagnostics(BENCH, &combined_gradient_forms),
        Vec::<String>::new()
    );
    // Combining a derived gradient sensitivity with another gradient
    // sensitivity in an expectation also works cleanly.
    assert_eq!(
        with_derived(
            "vt_contrib := abs(threshold_sensitivity(shifts.levels[\"out\"])) * process().threshold_gradient",
            "at_most(vt_contrib + abs(current_factor_sensitivity(shifts.levels[\"out\"])) * process().current_factor_gradient, r().max_offset, label = \"grad_total\")",
        ),
        Vec::<String>::new(),
    );
    // Two Monte Carlo statistics in a plain expectation keep main's estimate
    // arithmetic refusal (not the derived one-reduction message).
    let two_mc_in_expect = spec_with(
        "at_most(step.kick, r().max_offset, label = \"kick\")",
        "at_most(sigma(steps.levels[\"out\"]) + mean(steps.levels[\"out\"]), r().max_offset, label = \"mc2\")",
    );
    assert!(
        two_mc_in_expect
            .iter()
            .any(|d| d.contains("two statistics") || d.contains("estimate")),
        "{two_mc_in_expect:?}"
    );
    assert!(
        !two_mc_in_expect
            .iter()
            .any(|d| d.contains("at most one reduction")),
        "{two_mc_in_expect:?}"
    );
}

#[test]
fn derived_values_check_statistics_limits_layout_size_and_structure() {
    let with_derived = |derived_clause: &str, expect_clause: &str| {
        let s = replaced(
            SPEC,
            "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],",
            &format!("derived = [{derived_clause}],\n            expect = [{expect_clause}],"),
        );
        diagnostics(BENCH, &s)
    };

    // A derived estimate cannot stand in a limit, a collection reduction or
    // another statistic; over a quantity, it is in the quotient of their
    // units, which a limit of its dimension holds.
    assert!(
        with_derived(
            "s := sigma(steps.levels[\"out\"])",
            "at_most(step.kick, s, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("a limit is a quantity, not a statistic of Monte Carlo samples")),
    );
    assert!(
        with_derived(
            "s := sigma(steps.levels[\"out\"])",
            "at_most(greatest(step.levels + s), r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("greatest(...) reduces quantities across a collection, and this is a statistic of Monte Carlo samples")),
    );
    assert!(
        with_derived(
            "s := sigma(steps.levels[\"out\"])",
            "at_most(sigma(steps.levels[\"out\"] - s), r().max_offset, label = \"k\")"
        )
        .iter()
        .any(|d| d.contains("nothing reduces an estimate: s is a statistic of Monte Carlo samples")),
    );
    assert_eq!(
        with_derived(
            "r := sigma(steps.levels[\"out\"]) / condition().vdd",
            "at_most(r, q(\"1 %\"), label = \"k\")"
        ),
        Vec::<String>::new()
    );

    // `is_true` refuses a derived value clearly.
    assert_eq!(
        with_derived("k := step.kick", "is_true(k, label = \"ok\")"),
        [
            "spec:49:31: ok: is_true reads a bool of a measure's result, and k is a derived value, which holds a figure, not a bool"
        ]
    );

    // Reading `layout().area` or `layout().width` through derived values in a
    // test with measures is refused.
    assert!(
        with_derived(
            "a := layout().area, b := a * 2",
            "at_most(b, r().max_area, label = \"area\")"
        )
        .iter()
        .any(|d| d.contains("area reads the drawn cell's size, layout().area or layout().width, in test settled, which measures")),
    );

    // Unswept condition axis read inside a derived value is refused once at
    // the derived value's read.
    let unswept = replaced(
        SPEC,
        "conditions = corners(\"tt\", \"ss\") * temperatures(-40, 125) * supplies(0.9, 1.1) * passive_corners(),",
        "conditions = corners(\"tt\") * sweep(\"iin\", q(\"5 uA\")),",
    );
    let unswept = replaced(
        &unswept,
        "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],",
        "derived = [cur := condition()[\"iin\"]],\n            expect = [at_most(cur, q(\"10 uA\"), label = \"i\")],",
    );
    assert_eq!(
        diagnostics(BENCH, &unswept),
        [
            "spec:48:31: condition()[\"iin\"] reads an axis of the block's own that test settled's conditions don't sweep, which they do as sweep(\"iin\", ...)"
        ]
    );

    // Structure checks on raw models: unset value, multiple reduction flags,
    // and stray `each = true` on a derived value's expression.
    let mut model = read_spec(SPEC).expect("parses");
    model.tests[3].derived.push(crate::model::Derived {
        name: "bad_unset".to_string(),
        ..Default::default()
    });
    model.tests[3].derived.push(crate::model::Derived {
        name: "bad_flags".to_string(),
        value: Expression {
            text: "step.levels".to_string(),
            each: true,
            ..Default::default()
        }
        .into(),
        sum: true,
        greatest: true,
        ..Default::default()
    });
    let structural: Vec<String> = crate::structure::spec(&model)
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert!(
        structural
            .iter()
            .any(|m| m.contains("derived value bad_unset of test settled has no value")),
        "{structural:?}"
    );
    assert!(
        structural
            .iter()
            .any(|m| m.contains("derived value bad_flags takes at most one collection reduction")),
        "{structural:?}"
    );
    assert!(
        structural
            .iter()
            .any(|m| m.contains(crate::names::EACH_LIMIT_ALONE)),
        "{structural:?}"
    );
}

#[test]
fn run_only_conditions_read_check_and_refuse() {
    let marked = |written: &str| {
        replaced(
            SPEC,
            "            measures = [response := bench().response, levels := bench().levels],\n",
            &format!(
                "            run_only = {written},\n            measures = [response := bench().response, levels := bench().levels],\n"
            ),
        )
    };
    // A product, a sum and a formula of conditions check, whichever of the
    // test's conditions they hold: the checks intersect them.
    for written in [
        "corners(\"tt\") * temperatures(27)",
        "corners(\"ff\") * supplies(1.1) + corners(\"ss\") * supplies(0.9)",
    ] {
        assert_eq!(
            diagnostics(BENCH, &marked(written)),
            Vec::<String>::new(),
            "{written}"
        );
    }
    let formula = "reading = corners(\"tt\") * temperatures(-40, 125)\n";
    assert_eq!(
        diagnostics(BENCH, &format!("{formula}{}", marked("reading"))),
        Vec::<String>::new()
    );
    // A formula that only the mark reads is read: removing the mark leaves
    // it read nowhere, which the checker refuses.
    let unread = format!("{formula}{SPEC}");
    assert!(
        diagnostics(BENCH, &unread)
            .iter()
            .any(|e| e.contains("the formula reading is read nowhere")),
    );
    // An axis that names no word is refused where it stands.
    let errs = read_spec(&marked("corner(\"tt\")")).expect_err("refused");
    assert!(
        errs[0].message.starts_with("an axis of conditions is"),
        "{errs:?}"
    );
    // An axis of the block's own that the test doesn't sweep could keep none
    // of its conditions.
    let errs = diagnostics(
        BENCH,
        &marked("sweep(\"iin\", q(\"5e-6 A\"), q(\"10e-6 A\"))"),
    );
    assert!(
        errs.iter().any(|e| e
            .contains("test response's run_only sweeps \"iin\", which its conditions don't sweep")),
        "{errs:?}"
    );
}

#[test]
fn after_layout_read_check_and_refuse() {
    // Valid after_layout with conditions formula, pdks and why.
    let valid = format!(
        "sub = corners(\"tt\") * temperatures(27) * supplies(1.0) * passive_corners(\"tt\")\n{}",
        replaced(
            SPEC,
            "            measures = [response := bench().response, levels := bench().levels],\n",
            "            measures = [response := bench().response, levels := bench().levels],\n            after_layout = after_layout(\n                conditions = sub,\n                pdks = [\"sky130A\"],\n                why = \"225 extracted corners exceed the budget on sky130A\",\n            ),\n",
        )
    );
    assert_eq!(diagnostics(BENCH, &valid), Vec::<String>::new());

    // Valid after_layout(samples = 10, why = "...") on a Monte Carlo test (without gradients).
    let mc_only = replaced(
        SPEC,
        "            measures = [\n                offsets := monte_carlo(bench().offset, samples = 30),\n                cases := gradients(bench().offset),\n            ],\n            expect = [\n                at_most(3 * sigma(offsets.offset), r().max_offset, label = \"offset_3sigma\"),\n                at_most(\n                    threshold_sensitivity(cases.offset),\n                    r().max_offset\n                    / process().threshold_gradient,\n                    label = \"threshold\",\n                ),\n            ],",
        "            measures = [offsets := monte_carlo(bench().offset, samples = 30)],\n            after_layout = after_layout(samples = 10, why = \"fewer MC samples after layout\"),\n            expect = [at_most(3 * sigma(offsets.offset), r().max_offset, label = \"offset_3sigma\")],",
    );
    assert_eq!(diagnostics(BENCH, &mc_only), Vec::<String>::new());

    // Empty after_layout (only why, or only pdks + why) is refused.
    let empty_after = replaced(
        SPEC,
        "            measures = [response := bench().response, levels := bench().levels],\n",
        "            measures = [response := bench().response, levels := bench().levels],\n            after_layout = after_layout(pdks = [\"sky130A\"], why = \"nothing changed\"),\n",
    );
    let errs = read_spec(&empty_after).expect_err("empty after_layout refused");
    assert!(
        errs[0]
            .message
            .contains("at least one of conditions or samples"),
        "{errs:?}"
    );

    // Empty or duplicate pdks are refused.
    let empty_pdks = replaced(
        SPEC,
        "            measures = [response := bench().response, levels := bench().levels],\n",
        "            measures = [response := bench().response, levels := bench().levels],\n            after_layout = after_layout(conditions = corners(\"tt\"), pdks = [], why = \"empty\"),\n",
    );
    let errs = read_spec(&empty_pdks).expect_err("empty pdks refused");
    assert!(errs[0].message.contains("at least one PDK"), "{errs:?}");

    let dup_pdks = replaced(
        SPEC,
        "            measures = [response := bench().response, levels := bench().levels],\n",
        "            measures = [response := bench().response, levels := bench().levels],\n            after_layout = after_layout(conditions = corners(\"tt\"), pdks = [\"sky130A\", \"sky130A\"], why = \"dup\"),\n",
    );
    let errs = read_spec(&dup_pdks).expect_err("duplicate pdks refused");
    assert!(errs[0].message.contains("twice"), "{errs:?}");

    // samples = 0 is refused (omitting MC after layout is not allowed).
    let zero_samples = replaced(mc_only.as_str(), "samples = 10", "samples = 0");
    let errs = read_spec(&zero_samples).expect_err("samples = 0 refused");
    assert!(
        errs[0]
            .message
            .contains("omitting Monte Carlo after layout is not supported"),
        "{errs:?}"
    );

    // samples >= pre-layout samples is refused by checker.
    let too_many = replaced(mc_only.as_str(), "samples = 10", "samples = 30");
    let errs = diagnostics(BENCH, &too_many);
    assert!(
        errs.iter()
            .any(|e| e.contains("must be fewer than offsets's pre-layout samples (30)")),
        "{errs:?}"
    );

    // samples on a test with no Monte Carlo measure is refused.
    let no_mc = replaced(
        SPEC,
        "            measures = [response := bench().response, levels := bench().levels],\n",
        "            measures = [response := bench().response, levels := bench().levels],\n            after_layout = after_layout(samples = 10, why = \"no mc\"),\n",
    );
    let errs = diagnostics(BENCH, &no_mc);
    assert!(
        errs.iter()
            .any(|e| e.contains("applies to Monte Carlo measures, and test response has none")),
        "{errs:?}"
    );

    // after_layout(samples = ...) on a test that needs layout (gradients) is refused.
    let on_grad = replaced(
        SPEC,
        "            measures = [\n                offsets := monte_carlo(bench().offset, samples = 30),\n                cases := gradients(bench().offset),\n            ],\n",
        "            measures = [\n                offsets := monte_carlo(bench().offset, samples = 30),\n                cases := gradients(bench().offset),\n            ],\n            after_layout = after_layout(samples = 10, why = \"grad test\"),\n",
    );
    let errs = diagnostics(BENCH, &on_grad);
    assert!(
        errs.iter()
            .any(|e| e.contains("needs the drawn layout and runs only after layout")),
        "{errs:?}"
    );
}

#[test]
fn the_reader_and_a_models_checker_hold_a_label_alike() {
    // A label of a selector's delimiter, `{}` in a label of one value or
    // twice in each(...)'s, and none in each(...)'s: the reader refuses
    // each where it is written, as spec_fmt reads a file, and the checker
    // of a model alike, as a GUI edits the model without a file.
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, label = \"level\")";
    let each = "within(each({\"a\": levels.voltages[\"out\"]}), condition().vdd / 2, absolute = r().max_offset, label = \"level_{}\")";
    let chars = |label: &str| {
        format!(
            "{} is no label: a label is ASCII letters, digits, _ and -, with {{}} where each(...)'s key stands, as \"dc_gain_at_output_{{}}\"",
            crate::print::quote(label)
        )
    };
    let one = |label: &str| {
        format!(
            "{label}: an expectation of one value is one measurement: a label without {{}}, which only each(...)'s label holds, where its key stands, as \"offset\""
        )
    };
    let several = |label: &str| {
        format!(
            "{label}: each(...)'s expectations are each labelled by its key in the label's {{}}, once, as \"{{}}_voltage\""
        )
    };
    for (written, label, why) in [
        (level, "foo:bar", chars("foo:bar")),
        (level, "foo_{}", one("foo_{}")),
        (each, "foo_{}_{}", several("foo_{}_{}")),
        (each, "foo", several("foo")),
    ] {
        // Its form's own label, which reads, and the label in its place.
        let base = if written == each { "level_{}" } else { "level" };
        let expectation = written.replace(
            &format!("label = {}", crate::print::quote(base)),
            &format!("label = {}", crate::print::quote(label)),
        );
        let spec = replaced(SPEC, level, &expectation);
        // The reader, at the label.
        let read = diagnostics(BENCH, &spec);
        assert_eq!(read.len(), 1, "{label}: {read:?}");
        assert!(read[0].ends_with(&why), "{label}: {read:?}");
        assert!(crate::format(&spec, File::Spec).is_err(), "{label}");
        // The checker of a model of the label, read of a spec of another.
        let model_spec = replaced(SPEC, level, written);
        let mut model = read_spec(&model_spec).expect("reads");
        let found = model
            .tests
            .iter_mut()
            .flat_map(|test| test.expectations.iter_mut())
            .find(|e| e.label == base)
            .expect("its expectation");
        found.label = label.to_string();
        let bench = read_bench(BENCH).expect("the bench reads");
        let checked: Vec<String> = check(&bench, &model, &schema())
            .into_iter()
            .map(|d| d.message)
            .collect();
        assert_eq!(checked, std::slice::from_ref(&why), "{label}");
    }
}

#[test]
fn a_label_is_ascii_letters_digits_underscores_and_hyphens_with_a_keys_braces() {
    // The selectors and the view's row ids name a line by its label, so
    // that a label holds none of their delimiters, `/`, `@` and `:`, nor
    // space, which they trim.
    let spec = |label: &str| {
        replaced(
            SPEC,
            "label = \"level\"",
            &format!("label = {}", crate::print::quote(label)),
        )
    };
    for label in ["level-2_B", "Level"] {
        assert_eq!(
            diagnostics(BENCH, &spec(label)),
            Vec::<String>::new(),
            "{label}"
        );
    }
    for label in [
        "offset:nominal",
        "offset@hot@low_vdd",
        "held_offset ",
        "a/b",
        "x.y",
        "#1",
        "p%q",
        "Δv",
        "x{y}",
        "{{}}",
    ] {
        let found = diagnostics(BENCH, &spec(label));
        assert_eq!(
            found,
            [format!(
                "spec:23:104: {} is no label: a label is ASCII letters, digits, _ and -, with {{}} where each(...)'s key stands, as \"dc_gain_at_output_{{}}\"",
                crate::print::quote(label)
            )],
            "{label}"
        );
    }
}

#[test]
fn within_states_its_bands_kind_by_one_keyword() {
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset";
    // Each keyword reads, prints as it is written and reads back as its
    // band's kind.
    for (written, band) in [
        (level, crate::Band::Absolute),
        (
            "within(levels.voltages[\"out\"], condition().vdd / 2, relative = 0.1",
            crate::Band::Relative,
        ),
        (
            "within(levels.voltages[\"out\"], condition().vdd / 2, factor = 1.1",
            crate::Band::Factor,
        ),
    ] {
        let text = replaced(SPEC, level, written);
        assert_eq!(diagnostics(BENCH, &text), Vec::<String>::new(), "{written}");
        let formatted = crate::format(&text, File::Spec).expect("formats");
        assert!(
            formatted.contains(&format!("{} = ", band.keyword())),
            "{formatted}"
        );
        let read = read_spec(&formatted).expect("reads");
        let Some(expectation::Limit::Within(tolerance)) = &read.tests[0].expectations[3].limit
        else {
            panic!("a band");
        };
        assert_eq!(crate::band(tolerance).map(|(found, _)| found), Some(band));
    }
    // It takes one of the three: none, two, or a tolerance by position.
    for (written, why) in [
        (
            "within(levels.voltages[\"out\"], condition().vdd / 2",
            format!("spec:23:17: {}", names::WITHIN_TAKES),
        ),
        (
            "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, relative = 0.1",
            "spec:23:96: within takes one of absolute, relative and factor, not both absolute and relative"
                .to_string(),
        ),
        (
            "within(levels.voltages[\"out\"], condition().vdd / 2, r().max_offset",
            "spec:23:69: within takes 2 arguments by position".to_string(),
        ),
    ] {
        assert_eq!(spec_with(level, written), [why], "{written}");
    }
    // A model that a GUI made states its band's kind, as its file does.
    let mut model = read_spec(SPEC).expect("reads");
    let Some(expectation::Limit::Within(tolerance)) = &mut model.tests[0].expectations[3].limit
    else {
        panic!("a band");
    };
    tolerance.by = None;
    let messages: Vec<String> = crate::structure::spec(&model)
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(messages, [names::WITHIN_TAKES]);
}

#[test]
fn a_label_is_typed_in_one_unit_by_every_expectation_that_states_it() {
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, label = \"level\"),";
    // The checker types each limit in its first bound's unit: a field's
    // declared unit, as `r().min_phase_margin`'s rad, an expression's own.
    let (found, typed) = check_typed(
        &read_bench(BENCH).expect("reads"),
        &read_spec(SPEC).expect("reads"),
        &schema(),
    );
    assert_eq!(found, Vec::new());
    assert_eq!(
        typed.get(&("response".to_string(), 3)).map(String::as_str),
        Some("V")
    );
    assert_eq!(
        typed.get(&("response".to_string(), 1)).map(String::as_str),
        Some("rad")
    );
    // Two expectations that share a label are typed in one unit, however
    // a file spells them.
    let alike = format!(
        "{level}\n                at_most(levels.voltages[\"out\"], q(\"0.9 V\"), label = \"level\"),"
    );
    assert_eq!(spec_with(level, &alike), Vec::<String>::new());
    let apart = format!(
        "{level}\n                at_most(levels.voltages[\"out\"], q(\"900 mV\"), label = \"level\"),"
    );
    assert_eq!(
        spec_with(level, &apart),
        [
            "spec:24:70: level labels expectations of test response whose limits are typed in V and in mV: a label is recorded in one unit, so state their limits in one, or give each a label of its own"
        ]
    );
}

#[test]
fn an_absolute_tolerance_is_of_its_targets_differences_where_a_unit_is_unfixed() {
    // A measured power held in dBm about a target in mW, by a tolerance that
    // a requirement in W states: the run converts the value into mW and reads
    // the tolerance there, so the checker holds it to the target's
    // differences, not the value's dB.
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset";
    assert_eq!(
        spec_with(
            level,
            "within(to(levels.voltages[\"out\"], \"dBV\"), q(\"1 V\"), absolute = r().max_offset"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        spec_with(
            level,
            "within(to(levels.voltages[\"out\"], \"dBV\"), q(\"1 V\"), absolute = r().max_area"
        ),
        ["spec:23:80: level's tolerance is a difference of its target's, in V, and this is in m^2"]
    );
}

#[test]
fn a_label_shared_across_a_swept_axis_is_typed_by_the_first_typing() {
    // An axis written 500 mV and 1 V types its reads in mV, the first
    // written value's unit, which the run records; the retyping in V that
    // checks the expressions at the axis's other unit holds no label to it.
    let level = "within(levels.voltages[\"out\"], condition().vdd / 2, absolute = r().max_offset, label = \"level\"),";
    let shared = SPEC
        .replace(
            "passive_corners(),",
            "passive_corners() * sweep(\"vref\", q(\"500 mV\"), q(\"1 V\")),",
        )
        .replace(
            level,
            "at_least(levels.voltages[\"out\"], condition()[\"vref\"], label = \"level\"),\n                at_least(levels.voltages[\"out\"], q(\"500 mV\"), label = \"level\"),",
        );
    assert_eq!(diagnostics(BENCH, &shared), Vec::<String>::new());
    let (_, typed) = check_typed(
        &read_bench(BENCH).expect("reads"),
        &read_spec(&shared).expect("reads"),
        &schema(),
    );
    assert_eq!(
        typed.get(&("response".to_string(), 3)).map(String::as_str),
        Some("mV")
    );
    // Typed in V by its first typing, it shares no label with one in mV.
    let apart = shared.replace("q(\"500 mV\"), q(\"1 V\")", "q(\"1 V\"), q(\"500 mV\")");
    assert_eq!(
        diagnostics(BENCH, &apart),
        [
            "spec:24:71: level labels expectations of test response whose limits are typed in V and in mV: a label is recorded in one unit, so state their limits in one, or give each a label of its own"
        ]
    );
}

/// A limit holds resistors' size where its value's final operand is an
/// arithmetic spread, as the core's `Statistic.spread` says: a spread
/// scaled, multiplied, divided or converted holds it, and one shifted, by a
/// number or a quantity, holds none, written in place, through a derived
/// value or in `each(...)`, so that the checker refuses what the run would.
#[test]
fn a_shifted_spread_holds_no_guideline() {
    let refused = |label: &str, at: &str| {
        vec![format!(
            "spec:{at}: {label} holds resistors' size, which only a spread of Monte Carlo samples holds, a standard deviation's bound, sigma(...), scaled, multiplied, divided, converted or its absolute value, and not shifted"
        )]
    };
    assert_eq!(
        spread_with(
            r#"at_most(sigma(offsets.offset) / r().max_offset - 0.01, 0.03, label = "offset_3sigma", holds = "RESISTOR_SIZE")"#
        ),
        refused("offset_3sigma", "32:111")
    );
    assert_eq!(
        spread_with(
            r#"at_most(3 * sigma(offsets.offset) - q("1 mV"), r().max_offset, label = "offset_3sigma", holds = "RESISTOR_SIZE")"#
        ),
        refused("offset_3sigma", "32:113")
    );
    for value in [
        r#"to(3 * sigma(offsets.offset) / r().max_offset, "%")"#,
        r#"abs(3 * sigma(offsets.offset) * q("2 1/V"))"#,
    ] {
        assert_eq!(
            spread_with(&format!(
                r#"at_most({value}, q("100 %"), label = "offset_3sigma", holds = "RESISTOR_SIZE")"#
            )),
            Vec::<String>::new(),
            "{value}"
        );
    }
    // Through a derived value, and in each(...).
    let kick = "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],";
    let derived = |clause: &str, expect: &str| {
        diagnostics(
            BENCH,
            &replaced(
                SPEC,
                kick,
                &format!("derived = [{clause}],\n            expect = [{expect}],"),
            ),
        )
    };
    let shifted = derived(
        r#"s := 3 * sigma(steps.levels["out"]) - q("1 mV")"#,
        r#"at_most(s, r().max_offset, label = "k", holds = "RESISTOR_SIZE")"#,
    );
    assert!(
        shifted.len() == 1 && shifted[0].contains("k holds resistors' size"),
        "{shifted:?}"
    );
    assert_eq!(
        derived(
            r#"s := 3 * sigma(steps.levels["out"])"#,
            r#"at_most(s, r().max_offset, label = "k", holds = "RESISTOR_SIZE")"#,
        ),
        Vec::<String>::new()
    );
    let each = |entries: &str| {
        diagnostics(
            BENCH,
            &replaced(
                SPEC,
                kick,
                &format!(
                    "expect = [at_most(each({{{entries}}}), r().max_offset, label = \"k_{{}}\", holds = \"RESISTOR_SIZE\")],"
                ),
            ),
        )
    };
    let one_shifted = each(
        r#""a": 3 * sigma(steps.levels["out"]), "b": 3 * sigma(steps.levels["out"]) - q("1 mV")"#,
    );
    assert!(
        one_shifted.len() == 1 && one_shifted[0].contains("holds resistors' size"),
        "{one_shifted:?}"
    );
    assert_eq!(
        each(r#""a": 3 * sigma(steps.levels["out"]), "b": sigma(steps.levels["out"])"#),
        Vec::<String>::new()
    );
}

#[test]
fn sources_for_checks_port_group_order_terminals_and_connectivity() {
    let check_with = |bench_text: &str, groups: Vec<(String, Vec<String>)>| -> Vec<String> {
        let model = match read_bench(bench_text) {
            Ok(model) => {
                crate::print_tests::round_trips_bench(&model);
                model
            }
            Err(errors) => return rendered(&errors, bench_text, ""),
        };
        let schema = Schema::new(
            descriptors(),
            "ledare.format_test.TestParameters",
            "ledare.format_test.TestRequirements",
            "ledare.Condition",
            types(),
            &["b0", "b1", "bd", "out", "vss"].map(String::from),
        )
        .expect("schema")
        .with_port_groups(groups);
        rendered(&check_bench(&model, &schema), bench_text, "")
    };

    let base_bench = |wires: &str, labels: &str, extra_elems: &str, call: &str| {
        format!(
            r#"f = fixture(
    ground = net("vss"),
    elements = {{
        "DUT": dut(at = (20, 10)),
        "VB0": vsource(q("0 V"), at = (4, 10)),
        "VB1": vsource(q("0 V"), at = (4, 16)),
        "VBD": vsource(q("0 V"), at = (4, 22)),{extra_elems}
    }},
    wires = [
{wires}
    ],
    labels = [
{labels}
    ],
)

bench(
    measurements = {{
        "levels": {call},
    }},
)
"#
        )
    };

    let p_wires = r#"        wire(net("b0"), [term("VB0.p"), port("DUT.b0")]),
        wire(net("b1"), [term("VB1.p"), port("DUT.b1")]),
        wire(net("bd"), [term("VBD.p"), port("DUT.bd")]),"#;
    let p_labels = r#"        label(net("out"), at = port("DUT.out")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("VB0.n")),
        label(net("vss"), at = term("VB1.n")),
        label(net("vss"), at = term("VBD.n")),"#;
    let groups = vec![
        (
            "plates".to_string(),
            vec!["b0".to_string(), "b1".to_string(), "bd".to_string()],
        ),
        ("single".to_string(), vec!["b0".to_string()]),
    ];

    // 1. Valid terminal = "p" and single-member group.
    assert_eq!(
        check_with(
            &base_bench(
                p_wires,
                p_labels,
                "",
                r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "p"))"#,
            ),
            groups.clone(),
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        check_with(
            &base_bench(
                p_wires,
                p_labels,
                "",
                r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("single"), [source("VB0")], terminal = "p"))"#,
            ),
            groups.clone(),
        ),
        Vec::<String>::new()
    );

    // 2. Valid terminal = "n" (like mirror_bank ammeters) and wrong terminal = "p".
    let n_wires = r#"        wire(net("b0"), [port("DUT.b0"), term("VB0.n")]),
        wire(net("b1"), [port("DUT.b1"), term("VB1.n")]),
        wire(net("bd"), [port("DUT.bd"), term("VBD.n")]),"#;
    let n_labels = r#"        label(net("out"), at = port("DUT.out")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("VB0.p")),
        label(net("vss"), at = term("VB1.p")),
        label(net("vss"), at = term("VBD.p")),"#;
    assert_eq!(
        check_with(
            &base_bench(
                n_wires,
                n_labels,
                "",
                r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "n"))"#,
            ),
            groups.clone(),
        ),
        Vec::<String>::new()
    );
    let wrong_terminal_side = check_with(
        &base_bench(
            n_wires,
            n_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(wrong_terminal_side.len(), 3, "{wrong_terminal_side:?}");
    assert!(
        wrong_terminal_side[0].contains(
            "currents: port group \"plates\" member b0 expects a source on DUT.b0 (net b0), but VB0.p is on net vss"
        ),
        "{wrong_terminal_side:?}"
    );

    // 3. Renamed fixture nets still match by the DUT's connections.
    let renamed_wires = r#"        wire(net("drv_0"), [term("VB0.p"), port("DUT.b0")]),
        wire(net("drv_1"), [term("VB1.p"), port("DUT.b1")]),
        wire(net("drv_d"), [term("VBD.p"), port("DUT.bd")]),"#;
    assert_eq!(
        check_with(
            &base_bench(
                renamed_wires,
                p_labels,
                "",
                r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "p"))"#,
            ),
            groups.clone(),
        ),
        Vec::<String>::new()
    );

    // 4. Swapped sources fail at both swapped positions.
    let swapped = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB1"), source("VB0"), source("VBD")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(swapped.len(), 2, "{swapped:?}");
    assert!(
        swapped[0].contains(
            "currents: port group \"plates\" member b0 expects a source on DUT.b0 (net b0), but VB1.p is on net b1"
        ),
        "{swapped:?}"
    );
    assert!(
        swapped[1].contains(
            "currents: port group \"plates\" member b1 expects a source on DUT.b1 (net b1), but VB0.p is on net b0"
        ),
        "{swapped:?}"
    );

    // 5. Omitted member / stale bit-count mismatch.
    let omitted = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(omitted.len(), 1, "{omitted:?}");
    assert!(
        omitted[0].contains(
            "currents: port group \"plates\" has 3 members (b0, b1 and bd), but 2 sources were given"
        ),
        "{omitted:?}"
    );

    // 6. Tied DUT ports are refused (shared excitation must use explicit list).
    let tied_wires = r#"        wire(net("shared"), [term("VB0.p"), port("DUT.b0")]),
        wire(net("shared"), [term("VB1.p"), port("DUT.b1")]),
        wire(net("bd"), [term("VBD.p"), port("DUT.bd")]),"#;
    let tied = check_with(
        &base_bench(
            tied_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(tied.len(), 1, "{tied:?}");
    assert!(
        tied[0].contains(
            "currents: port group \"plates\" members b0 and b1 are both connected to net shared in fixture f: sources_for requires distinct DUT nets"
        ),
        "{tied:?}"
    );

    // 7. Resistor-buffered source (like current_dac) is refused cleanly.
    let buffered_wires = r#"        wire(net("drive0"), [term("VB0.p"), term("R0.a")]),
        wire(net("b0"), [term("R0.b"), port("DUT.b0")]),
        wire(net("b1"), [term("VB1.p"), port("DUT.b1")]),
        wire(net("bd"), [term("VBD.p"), port("DUT.bd")]),"#;
    let buffered = check_with(
        &base_bench(
            buffered_wires,
            p_labels,
            "\n        \"R0\": resistor(q(\"100 ohm\"), at = (12, 10)),",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(buffered.len(), 1, "{buffered:?}");
    assert!(
        buffered[0].contains(
            "currents: port group \"plates\" member b0 expects a source on DUT.b0 (net b0), but VB0.p is on net drive0"
        ),
        "{buffered:?}"
    );

    // 8. Missing terminal (syntax error) and invalid terminal string.
    let missing_term = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")]))"#,
        ),
        groups.clone(),
    );
    assert_eq!(missing_term.len(), 1, "{missing_term:?}");
    assert!(missing_term[0].contains("terminal"), "{missing_term:?}");

    let bad_term = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "a"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(bad_term.len(), 1, "{bad_term:?}");
    assert!(
        bad_term[0].contains("sources_for's terminal is \"a\": expected \"p\" or \"n\""),
        "{bad_term:?}"
    );

    // 9. Unknown group (with and without declared groups).
    let unknown_group = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("nope"), [source("VB0")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(unknown_group.len(), 1, "{unknown_group:?}");
    assert!(
        unknown_group[0].contains(
            "the block under test has no port group \"nope\": its port groups are plates and single"
        ),
        "{unknown_group:?}"
    );
    let no_groups = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "p"))"#,
        ),
        Vec::new(),
    );
    assert_eq!(no_groups.len(), 1, "{no_groups:?}");
    assert!(
        no_groups[0].contains(
            "the block under test has no port group \"plates\" (no port groups are declared)"
        ),
        "{no_groups:?}"
    );

    // 10. Duplicate source, isource refused on ledare.Source, and non-source/singular roles refused.
    let dup = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("VB0"), source("VB0"), source("VBD")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(dup.len(), 1, "{dup:?}");
    assert!(dup[0].contains("currents binds VB0 twice"), "{dup:?}");

    let isrc_wires = r#"        wire(net("b0"), [term("IB0.p"), port("DUT.b0")]),
        wire(net("b1"), [term("VB1.p"), port("DUT.b1")]),
        wire(net("bd"), [term("VBD.p"), port("DUT.bd")]),"#;
    let isrc_labels = r#"        label(net("out"), at = port("DUT.out")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("IB0.n")),
        label(net("vss"), at = term("VB0.p")),
        label(net("vss"), at = term("VB0.n")),
        label(net("vss"), at = term("VB1.n")),
        label(net("vss"), at = term("VBD.n")),"#;
    let isrc = check_with(
        &base_bench(
            isrc_wires,
            isrc_labels,
            "\n        \"IB0\": isource(q(\"1 uA\"), at = (4, 4)),",
            r#"operating_point(f, voltages = [net("out")], currents = sources_for(dut_port_group("plates"), [source("IB0"), source("VB1"), source("VBD")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(isrc.len(), 1, "{isrc:?}");
    assert!(
        isrc[0].contains("IB0 is a current source of f, where currents binds a voltage source"),
        "{isrc:?}"
    );

    let on_net_role = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"operating_point(f, voltages = sources_for(dut_port_group("plates"), [source("VB0"), source("VB1"), source("VBD")], terminal = "p"))"#,
        ),
        groups.clone(),
    );
    assert_eq!(on_net_role.len(), 1, "{on_net_role:?}");
    assert!(
        on_net_role[0].contains("sources_for(...) binds a repeated source role"),
        "{on_net_role:?}"
    );

    let on_singular_role = check_with(
        &base_bench(
            p_wires,
            p_labels,
            "",
            r#"settling(f, source = sources_for(dut_port_group("single"), [source("VB0")], terminal = "p"))"#,
        ),
        groups,
    );
    assert_eq!(on_singular_role.len(), 1, "{on_singular_role:?}");
    assert!(
        on_singular_role[0].contains("source is a singular role"),
        "{on_singular_role:?}"
    );
}
