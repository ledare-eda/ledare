//! The reader's and the checker's tests, on a buffer of the tests' own
//! (format_test.proto), the descriptions of the library's types that its
//! bench instantiates, and a type of the tests' own. Each refusal is held to
//! its words and its place, `file:line:column: message`.

use crate::diagnostic::{Diagnostic, File};
use crate::model::{Bench, Expression, Spec, argument, element, expectation, measure};
use buffa::Message;

use crate::{
    FileDescriptorSet, MeasurementType, ROLES, Schema, TypeRole, check, check_bench, read_bench,
    read_spec,
};

const BENCH: &str = r#"# A buffer's bench.
bench(
    fixtures = {
        "buffer": fixture(
            drawing = """
   [vdd]    [inp]    [out]
     |        |        |
     p        p        a
    VDD      VIN       CL
     n        n        b
     |        |        |
   [vss]    [vss]    [vss]

      DUT([inp] [out] [vdd] [vss])
""",
            ground = "vss",
            elements = {
                "DUT": dut(),
                "VDD": vsource(condition.vdd),
                "VIN": vsource(condition.vdd / 2, ac = q("1 V")),
                "CL": capacitor(requirements.load),
            },
        ),
        "biased": fixture(
            parameters = {"level": "V"},
            drawing = r"""
   [vdd]    [inp]    [out]
     |        |        |
     p        p        a
    VDD      VIN       RL
     n        n        b
     |        |        |
   [vss]    [vss]    [vss]

      DUT([inp] [out] [vdd] [vss])
""",
            ground = "vss",
            elements = {
                "DUT": dut(),
                "VDD": vsource(condition.vdd),
                "VIN": vsource(level),
                "RL": resistor(q("10 kohm")),
            },
        ),
    },
    measurements = {
        "offset": amplifier_offset("buffer", inp = "inp", held = "out"),
        "response": open_loop_response(
            "buffer",
            output = "out",
            source = "VIN",
            start = q("1 Hz"),
            stop = q("1 GHz"),
            per_decade = 10,
        ),
        "levels": operating_point("buffer", voltages = ["out"], currents = ["VDD", "VIN"]),
        "swing": amplifier_swing(
            biased(level = condition.vdd / 2),
            source = "VIN",
            output = "out",
            span = q("0.1 V"),
            step = q("1 mV"),
            at = condition(corner = "tt", temperature = 27, supply = 1.0),
        ),
    },
)
"#;

const SPEC: &str = r#"spec(
    dc_states = {"buffer": dc_state("buffer", typical = True)},
    no_activity = "biased at DC",
    no_steering = "a buffer of a DC level",
    tests = {
        "response": test(
            conditions = corners("tt", "ss") * temperatures(-40, 125) * supplies(0.9, 1.1) * passive_corners(),
            measures = {"response": bench.response, "levels": bench.levels},
            expect = [
                at_least(response.dc_gain, requirements.min_gain, label = "gain"),
                between(
                    response.phase_margin,
                    requirements.min_phase_margin,
                    q("180 deg"),
                    label = "phase_margin",
                ),
                within_relative(
                    levels.currents["VDD"],
                    parameters.bias_current * (1 + parameters.tail_ratio),
                    0.2,
                    label = "current",
                ),
                within(levels.voltages["out"], condition.vdd / 2, requirements.max_offset, label = "level"),
            ],
        ),
        "offset": test(
            measures = {
                "offsets": monte_carlo(bench.offset, samples = 30),
                "cases": gradients(bench.offset),
            },
            expect = [
                at_most(3 * sigma(offsets.offset), requirements.max_offset, label = "offset_3sigma"),
                at_most(
                    threshold_sensitivity(cases.offset),
                    requirements.max_offset
                    / process.threshold_gradient,
                    label = "threshold",
                ),
                at_most(layout.area, requirements.max_area, label = "area"),
            ],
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
/// own swing, whose span and step are required.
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
                File::Spec => ("spec", spec),
            };
            let rendered = diagnostic.render(path, text);
            rendered.lines().next().expect("a line").to_string()
        })
        .collect()
}

/// Every diagnostic of reading and checking `bench` and `spec`.
fn diagnostics(bench: &str, spec: &str) -> Vec<String> {
    let (read_bench, read_spec) = (read_bench(bench), read_spec(spec));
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

fn schema() -> Schema {
    Schema::new(
        descriptors(),
        "ledare.format_test.TestParameters",
        "ledare.format_test.TestRequirements",
        "ledare.Condition",
        types(),
        &ports(),
    )
    .expect("the tests' schema")
}

/// `text` with `old`, which it holds, replaced by `new`, once.
fn replaced(text: &str, old: &str, new: &str) -> String {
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
    assert_eq!((buffer.place.line, buffer.place.column), (4, 9));
    // The drawing's text is what its quotes hold, placed after them.
    assert!(buffer.drawing.text.starts_with("\n   [vdd]"));
    assert_eq!(
        (buffer.drawing.place.line, buffer.drawing.place.column),
        (5, 26)
    );
    let elements: Vec<&str> = buffer.elements.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(elements, ["DUT", "VDD", "VIN", "CL"]);
    let Some(element::Kind::VoltageSource(vin)) = &buffer.elements[2].kind else {
        panic!("VIN is a voltage source");
    };
    assert_eq!(vin.dc.text, "condition.vdd / 2");
    assert_eq!(vin.ac.text, "q(\"1 V\")");
    assert_eq!((vin.dc.place.line, vin.dc.place.column), (20, 32));
    // A raw drawing reads as one without escapes.
    assert!(bench.fixtures[1].drawing.text.contains("RL"));
    assert_eq!(bench.fixtures[1].parameters[0].dimension, "V");
    let swing = &bench.measurements[3];
    assert_eq!(swing.r#type.name, "amplifier_swing");
    assert_eq!(swing.fixture.fixture.name, "biased");
    assert_eq!(swing.fixture.parameters[0].value.text, "condition.vdd / 2");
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
fn a_file_is_one_call_of_its_word() {
    assert_eq!(
        diagnostics("x = 1\nbench(fixtures = {}, measurements = {})\n", SPEC),
        [
            "bench:1:1: a bench file is one call, bench(...), and comments: it has no other statement"
        ]
    );
    assert_eq!(
        diagnostics("# nothing\n", SPEC),
        ["bench:2:1: a bench file is a call bench(...), which it lacks"]
    );
    assert_eq!(
        diagnostics(BENCH, &format!("{SPEC}{SPEC}")),
        ["spec:44:1: a spec file has one spec(...)"]
    );
    assert_eq!(
        diagnostics("bench(fixtures = {}, measurements = {}\n", SPEC),
        ["bench:2:1: Python syntax error: unexpected EOF while parsing"]
    );
}

#[test]
fn a_call_takes_its_words_arguments() {
    assert_eq!(
        bench_with("ground = \"vss\",", "ground = \"vss\", earth = \"vss\","),
        [
            "bench:16:29: fixture has no keyword earth: fixture's keywords are drawing, ground, elements and parameters"
        ]
    );
    assert_eq!(
        bench_with("            ground = \"vss\",\n", ""),
        ["bench:4:19: fixture needs ground = ..."]
    );
    assert_eq!(
        bench_with(
            "vsource(condition.vdd),",
            "vsource(condition.vdd, condition.vdd),"
        ),
        ["bench:19:47: vsource takes one argument by position"]
    );
    assert_eq!(
        bench_with("\"CL\": capacitor(", "\"CL\": transistor("),
        [
            "bench:21:23: element CL is dut(...), vsource(...), isource(...), resistor(...), capacitor(...) or inductor(...)"
        ]
    );
    assert_eq!(
        spec_with("label = \"gain\"", "label = \"gain\", label = \"gain\""),
        ["spec:10:83: label is given twice"]
    );
}

#[test]
fn names_are_read_once_and_of_their_kinds() {
    assert_eq!(
        bench_with("\"CL\": capacitor", "\"Cl\": capacitor"),
        [
            "bench:21:17: \"Cl\" is no name of elements: a name is an element's name in the drawing: an upper-case letter, then upper-case letters and digits, as \"VDD\""
        ]
    );
    assert_eq!(
        bench_with("\"VIN\": vsource(level)", "\"VDD\": vsource(level)"),
        ["bench:41:17: elements has VDD twice"]
    );
    assert_eq!(
        bench_with("{\"level\": \"V\"}", "{\"condition\": \"V\"}"),
        ["bench:25:27: condition is reserved, as the expressions read it: name it otherwise"]
    );
    assert_eq!(
        spec_with("\"response\": test(", "\"test_response\": test("),
        ["spec:6:9: a test is named without test_, which its reports add: \"response\""]
    );
    assert_eq!(
        spec_with("\"offsets\": monte_carlo", "\"sigma\": monte_carlo"),
        ["spec:28:17: sigma is reserved, as the expressions read it: name it otherwise"]
    );
}

#[test]
fn a_drawing_holds_no_escape() {
    assert_eq!(
        bench_with(
            "   [vdd]    [inp]    [out]\n     |        |        |\n     p",
            "   [vdd]    [inp]    [out]\n     |        \\        |\n     p"
        ),
        [
            "bench:5:23: a drawing holds `\\`, which a string reads as an escape: write it raw, r\"\"\"...\"\"\""
        ]
    );
    assert_eq!(
        bench_with("drawing = \"\"\"", "drawing = f\"\"\""),
        ["bench:5:23: a drawing is a string, as \"\"\"...\"\"\" over its lines"]
    );
}

#[test]
fn values_are_of_their_shapes() {
    assert_eq!(
        bench_with("temperature = 27", "temperature = \"warm\""),
        ["bench:63:57: a temperature, in degC, is a number, as 27 or 0.9"]
    );
    assert_eq!(
        bench_with("biased(level = condition.vdd / 2)", "biased()"),
        [
            "bench:58:13: biased() gives no parameter: name a fixture that takes none as a string, \"biased\""
        ]
    );
    assert_eq!(
        spec_with("samples = 30", "samples = 1.5"),
        ["spec:28:64: samples is a whole number of samples, at least 2, as 50"]
    );
    assert_eq!(
        spec_with("bench.offset, samples", "offset, samples"),
        ["spec:28:40: a measure reads a measurement of the bench by its name, as bench.offset"]
    );
    assert_eq!(
        spec_with(
            "conditions = corners(\"tt\", \"ss\")",
            "conditions = corners(\"tt\", \"ss\") + supplies(1.0)"
        ),
        [
            "spec:7:26: an axis of conditions is corners(...), passive_corners(...), temperatures(...) or supplies(...)"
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
fn an_expression_converts_where_it_is_read() {
    assert_eq!(
        bench_with("condition.vdd / 2, ac", "condition.vdd >= 2, ac"),
        [
            "bench:20:32: a comparison is outside an expression of quantities: an expression holds numbers, quantities as q(\"0.95 V\"), names, `+ - * / **`, parentheses and calls of the functions"
        ]
    );
    // A unit that the registry lacks, at its place in its string.
    assert_eq!(
        bench_with("q(\"1 V\")", "q(\"1 Vx\")"),
        [
            "bench:20:61: unit \"Vx\": \"Vx\" is no unit of the registry's, nor one with a prefix: a quantity is q of a string of a number, a space and a unit, as q(\"0.95 V\")"
        ]
    );
    // A statistic is a spec's: a bench's expression has none.
    assert_eq!(
        bench_with("vsource(condition.vdd),", "vsource(sigma(condition.vdd)),"),
        [
            "bench:19:32: no function is named sigma: the functions are abs, exp, ln, log10, max, min, sqrt"
        ]
    );
    assert_eq!(
        spec_with("3 * sigma(offsets.offset)", "3 * sigma(offsets.offset + 1)"),
        [
            "spec:32:35: sigma takes one figure of a population of Monte Carlo samples, as sigma(offsets.offset)"
        ]
    );
}

#[test]
fn a_file_too_deep_is_refused_before_it_is_parsed() {
    let deep = format!(
        "bench(fixtures = {}{{}}{}, measurements = {{}})",
        "[".repeat(70),
        "]".repeat(70)
    );
    assert_eq!(
        diagnostics(&deep, SPEC),
        ["bench:1:81: a file nests at most 64 brackets"]
    );
    let long = format!(
        "bench(fixtures = {{}}, measurements = {{\"a\": {}}})",
        vec!["x"; 300].join(" + ")
    );
    assert_eq!(
        diagnostics(&long, SPEC),
        [
            "bench:1:1061: more than 256 operators, brackets and keywords in an expression and the brackets around it: compute a part of it apart"
        ]
    );
    let large = format!(
        "# {}\nbench(fixtures = {{}}, measurements = {{}})",
        "x".repeat(crate::MOST_LENGTH)
    );
    assert_eq!(
        diagnostics(&large, SPEC),
        ["bench:1:1: a file is at most 262144 bytes long: a bench or a spec is a few kilobytes"]
    );
}

// ---------------------------------------------------------------------------
// Checking.
// ---------------------------------------------------------------------------

#[test]
fn every_value_is_of_its_dimension() {
    assert_eq!(
        bench_with(
            "capacitor(requirements.load)",
            "capacitor(requirements.min_gain)"
        ),
        ["bench:21:33: CL's capacitance is of dimension F, and this is in V/V"]
    );
    assert_eq!(
        bench_with("resistor(q(\"10 kohm\"))", "resistor(q(\"10 kA\"))"),
        ["bench:42:32: RL's resistance is of dimension ohm, and this is in kA"]
    );
    assert_eq!(
        bench_with("ac = q(\"1 V\")", "ac = q(\"1 A\")"),
        [
            "bench:20:56: VIN's AC magnitude, of a voltage source, is of dimension V, and this is in A"
        ]
    );
    assert_eq!(
        bench_with("stop = q(\"1 GHz\")", "stop = q(\"1 GHz\") * condition.vdd"),
        ["bench:53:20: stop is of dimension Hz, and this is in GHz*V"]
    );
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = q(\"10 Hz\")"),
        ["bench:54:26: per_decade is a number, and this is in Hz"]
    );
    assert_eq!(
        bench_with(
            "level = condition.vdd / 2",
            "level = parameters.bias_current"
        ),
        ["bench:58:28: biased's parameter level is of dimension V, and this is in A"]
    );
    // The evaluator's own errors name each operand's place in the file.
    assert_eq!(
        bench_with(
            "vsource(condition.vdd)",
            "vsource(condition.vdd + requirements.load)"
        ),
        [
            "bench:19:32: can't add V (at 19:32) to F (at 19:48): an addition's operands are of one dimension"
        ]
    );
}

#[test]
fn every_name_exists_and_reads_a_figure() {
    assert_eq!(
        bench_with("requirements.load", "requirements.load_capacitance"),
        [
            "bench:21:33: requirements has no field load_capacitance: its fields are load, min_gain, min_phase_margin, max_offset, max_area and anything"
        ]
    );
    assert_eq!(
        bench_with("requirements.load", "requirements.anything"),
        [
            "bench:21:33: requirements.anything is of dimension any, which no check can type: an expression reads a figure of a stated dimension"
        ]
    );
    assert_eq!(
        bench_with("requirements.load", "parameters.sizes"),
        [
            "bench:21:33: parameters.sizes is a message, which an expression reads a figure of: its fields are width"
        ]
    );
    assert_eq!(
        bench_with("requirements.load", "parameters.steps"),
        ["bench:21:33: parameters.steps is a repeated field, which an expression can't read"]
    );
    assert_eq!(
        bench_with("vsource(condition.vdd)", "vsource(condition.corner)"),
        ["bench:19:32: condition.corner is a string, which an expression can't read"]
    );
    assert_eq!(
        bench_with("vsource(level)", "vsource(levels)"),
        [
            "bench:41:32: nothing is named levels here: a name is condition, parameters and requirements, or of the fixture's parameters level"
        ]
    );
    // A nested message's figure, the framework's condition.supply_scale.
    assert_eq!(
        bench_with(
            "vsource(level)",
            "vsource(level * parameters.sizes.width / parameters.sizes.width * condition.supply_scale)"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        bench_with("vsource(condition.vdd)", "vsource(layout.area)"),
        [
            "bench:19:32: nothing is named layout here: a name is condition, parameters and requirements"
        ]
    );
}

#[test]
fn a_drawing_parses_with_each_element_drawn_once() {
    assert_eq!(
        bench_with(
            "    VDD      VIN       CL",
            "    VDD      VIN       CL      C2"
        ),
        [
            "bench:9:32: C2 is drawn and has no entry in elements: give its kind and value there, as \"C2\": capacitor(q(\"1 pF\")); the kinds are dut(), vsource(...), isource(...), resistor(...), capacitor(...) and inductor(...)"
        ]
    );
    assert_eq!(
        bench_with(
            "     |        |        |\n   [vss]    [vss]    [vss]\n\n      DUT([inp] [out] [vdd] [vss])\n\"\"\",\n            ground = \"vss\",\n            elements = {\n                \"DUT\": dut(),",
            "     |        |        |\n   [vss]    [vss]    [vss]\n\n      DUT([inp] [out] [vdd] [vss])\n\"\"\",\n            ground = \"vss\",\n            elements = {\n                \"DUT\": dut(),\n                \"DUT2\": dut(),"
        ),
        [
            "bench:19:17: a fixture places the block under test once",
            "bench:19:17: DUT2 is not in the drawing: draw it, or leave it out",
        ]
    );
    assert_eq!(
        bench_with(
            "      DUT([inp] [out] [vdd] [vss])\n\"\"\",\n            ground",
            "      DUT([inp] [out] [vdd] vss)\n\"\"\",\n            ground"
        ),
        ["bench:14:7: pin vss of DUT is connected to nothing else: draw its wire to a net"]
    );
    assert_eq!(
        bench_with(
            "      DUT([inp] [out] [vdd] [vss])\n\"\"\",\n            ground",
            "      DUT([inp] [out] [vdd] [vss] [ibias])\n\"\"\",\n            ground"
        ),
        [
            "bench:14:35: the drawing doesn't parse: element DUT has no pin 'ibias' (its pins are: inp, out, vdd, vss)"
        ]
    );
    assert_eq!(
        bench_with("ground = \"vss\"", "ground = \"gnd\""),
        [
            "bench:16:22: the drawing has no net gnd: ground is one of its labelled nets, inp, out, vdd and vss"
        ]
    );
}

#[test]
fn every_role_is_bound_to_its_kind_in_the_drawing() {
    assert_eq!(
        bench_with("inp = \"inp\"", "inp = \"VIN\""),
        [
            "bench:47:52: VIN is a voltage source of buffer, where inp binds a net of the fixture's drawing, by its label: its nets are inp, out, vdd and vss"
        ]
    );
    assert_eq!(
        bench_with(
            "source = \"VIN\",\n            start",
            "source = \"out\",\n            start"
        ),
        [
            "bench:51:22: out is a net of buffer, where source binds a voltage source of the fixture, by its element's name: of its elements, VDD and VIN are"
        ]
    );
    assert_eq!(
        bench_with(
            "currents = [\"VDD\", \"VIN\"]",
            "currents = [\"VDD\", \"VDD\"]"
        ),
        ["bench:56:84: currents binds VDD twice"]
    );
    assert_eq!(
        bench_with("inp = \"inp\", held = \"out\"", "inp = \"inp\""),
        [
            "bench:47:9: amplifier_offset needs held, a net of the fixture's drawing, by its label: give held = ..."
        ]
    );
    assert_eq!(
        bench_with("inp = \"inp\"", "inp = [\"inp\"]"),
        [
            "bench:47:52: inp is a role, which binds a net of the fixture's drawing, by its label: write a name, as inp = \"...\""
        ]
    );
    assert_eq!(
        bench_with("currents = [\"VDD\", \"VIN\"]", "currents = \"VDD\""),
        [
            "bench:56:76: currents is a role, which binds a voltage source of the fixture, by its element's name: write a list of names, as currents = [\"...\"]"
        ]
    );
    assert_eq!(
        bench_with("            span = q(\"0.1 V\"),\n", ""),
        ["bench:57:9: amplifier_swing needs span, a quantity of dimension V: give span = ..."]
    );
    assert_eq!(
        bench_with("start = q(\"1 Hz\")", "start = \"1 Hz\""),
        [
            "bench:52:21: start is a quantity of dimension Hz: write it as an expression, as q(\"1 Hz\")"
        ]
    );
    assert_eq!(
        bench_with(
            "amplifier_offset(\"buffer\"",
            "amplifier_offset(\"buffers\""
        ),
        ["bench:47:36: the bench has no fixture buffers: its fixtures are biased and buffer"]
    );
    assert_eq!(
        bench_with(
            "biased(level = condition.vdd / 2)",
            "biased(level = condition.vdd / 2, depth = q(\"1 m\"))"
        ),
        ["bench:58:47: fixture biased has no parameter depth: it takes level"]
    );
    assert_eq!(
        bench_with("supply = 1.0", "supply = -1.0"),
        ["bench:63:18: a supply is a fraction of the nominal one, above 0, not -1"]
    );
}

#[test]
fn every_name_that_a_spec_reads_exists_in_its_bench() {
    assert_eq!(
        spec_with("bench.response,", "bench.responses,"),
        [
            "spec:8:43: the bench has no measurement responses: its measurements are levels, offset, response and swing"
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
            "spec:23:24: levels.voltages is a map of quantities, of which an expression reads one by its key, as levels.voltages[\"out\"]"
        ]
    );
    assert_eq!(
        spec_with("at_least(response.dc_gain", "at_least(levels.dc_gain"),
        ["spec:10:26: levels has no field dc_gain: its fields are voltages and currents"]
    );
    assert_eq!(
        spec_with("at_least(response.dc_gain", "at_least(swing.dc_gain"),
        [
            "spec:10:26: nothing is named swing here: a name is condition, parameters, requirements, layout and process, or of the test's measures levels and response"
        ]
    );
}

#[test]
fn a_statistic_reads_a_population_of_its_kind() {
    assert_eq!(
        spec_with("3 * sigma(offsets.offset)", "3 * sigma(cases.offset)"),
        [
            "spec:32:29: sigma reads a population of Monte Carlo samples, and cases is a population of gradients' cases: measure monte_carlo(bench.offset, samples = 50)"
        ]
    );
    assert_eq!(
        spec_with(
            "threshold_sensitivity(cases.offset)",
            "threshold_sensitivity(offsets.offset)"
        ),
        [
            "spec:34:21: threshold_sensitivity reads a population of gradients' cases, and offsets is a population of Monte Carlo samples: measure gradients(bench.offset)"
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
            "requirements.max_offset\n                    / process.threshold_gradient",
            "requirements.max_offset"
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
            "at_least(response.dc_gain, requirements.min_gain",
            "at_least(response.dc_gain, requirements.min_phase_margin"
        ),
        [
            "spec:10:44: gain's value is in V/V and its limit in rad, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    assert_eq!(
        spec_with("q(\"180 deg\")", "q(\"180 Hz\")"),
        [
            "spec:14:21: phase_margin's value is in rad and its upper bound in Hz, two dimensions: hold a figure to a limit of its own dimension"
        ]
    );
    assert_eq!(
        spec_with("0.2,", "q(\"0.2 A\"),"),
        ["spec:20:21: current's tolerance is a fraction of its target, a number, and this is in A"]
    );
    assert_eq!(
        spec_with(
            "condition.vdd / 2, requirements.max_offset",
            "condition.vdd / 2, requirements.max_area"
        ),
        ["spec:23:67: level's tolerance is a difference of its value's, in V, and this is in m^2"]
    );
    // A level's tolerance is a difference of levels: dB of a dBm figure.
    assert_eq!(
        spec_with(
            "within(levels.voltages[\"out\"], condition.vdd / 2, requirements.max_offset",
            "within(q(\"1 dBm\"), q(\"2 dBm\"), q(\"1 dB\")"
        ),
        Vec::<String>::new()
    );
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
            "dc_state(\"buffer\", typical = True)}",
            "dc_state(\"buffer\", typical = True), \"high\": dc_state(\"buffer\", steered = \"inq\")}"
        ),
        [
            "spec:2:101: the block under test has no port inq: steered names one of its inputs, of inp, out, vdd and vss",
            "spec:4:19: a state or an activity is steered, so the spec doesn't say why its use holds no input above the other: leave out no_steering",
        ]
    );
    assert_eq!(
        spec_with(
            "    no_activity = \"biased at DC\",\n",
            "    activities = {\"cycling\": activity(\"buffer\", stop = q(\"10 us\"), step = q(\"1 ns\"), period = q(\"1 V\"), steered = \"inp\")},\n",
        ),
        [
            "spec:3:95: an activity's period is of dimension s, and this is in V",
            "spec:4:19: a state or an activity is steered, so the spec doesn't say why its use holds no input above the other: leave out no_steering",
        ]
    );
    assert_eq!(
        spec_with("dc_state(\"buffer\"", "dc_state(\"biased\""),
        ["spec:2:37: fixture biased takes level, of dimension V: write biased(level = ...)"]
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
        ["bench:54:26: per_decade is an int32, a whole number, not 10.5"]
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
        text: "requirements.min_gain".to_string(),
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
    let text = replaced(
        BENCH,
        "capacitor(requirements.load)",
        "capacitor(requirements.min_gain)",
    );
    let bench = read_bench(&text).expect("it reads");
    let diagnostics = check_bench(&bench, &schema());
    assert_eq!(
        diagnostics[0].render("ota.bench", &text),
        "ota.bench:21:33: CL's capacitance is of dimension F, and this is in V/V\n                \"CL\": capacitor(requirements.min_gain),\n                                ^^^^^^^^^^^^^^^^^^^^^\n"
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
        Some("amplifier_offset's role inp is a ledare.Element, which the format's checker doesn't recognize: it recognizes ledare.Net and ledare.Source".to_string())
    );
}

#[test]
fn the_roles_are_recognized_by_their_full_names() {
    let names: Vec<&str> = ROLES.iter().map(|role| role.message).collect();
    assert_eq!(names, ["ledare.Net", "ledare.Source"]);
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
        "layout.area",
        &format!("({}1) * layout.area", "+\n".repeat(3000)),
    );
    assert_eq!(
        diagnostics(BENCH, &spec),
        [
            "spec:289:1: more than 256 operators, brackets and keywords in an expression and the brackets around it: compute a part of it apart"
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
fn a_drawing_larger_than_its_cell_budget_is_refused_before_it_is_parsed() {
    let mut bench = read_bench(BENCH).expect("the bench reads");
    // 20 KB of text, which the parser would make 100 million cells.
    bench.fixtures[0].drawing.get_or_insert_default().text =
        format!("{}{}", " ".repeat(10_000), "\n".repeat(10_000));
    assert_eq!(
        rendered(&check_bench(&bench, &schema()), BENCH, SPEC),
        [
            "bench:5:26: a drawing is at most 100000 cells, its widest line's width times its lines, and this is 10000 by 10001: draw it smaller"
        ]
    );
}

#[test]
fn to_states_a_computed_value_in_a_unit_of_its_dimension() {
    let limit = "requirements.max_offset\n                    / process.threshold_gradient";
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
fn a_dc_state_and_an_activity_are_named_apart() {
    // Hooks are one namespace, as a Python spec's methods are.
    assert_eq!(
        spec_with(
            "no_activity = \"biased at DC\",",
            "activities = {\"buffer\": activity(\"buffer\", stop = q(\"10 us\"), step = q(\"1 ns\"), period = q(\"1 us\"))},"
        ),
        ["spec:3:19: buffer is a DC state and an activity: name them apart"]
    );
}

#[test]
fn a_statistic_is_the_estimates_arithmetic_of_numbers_and_quantities() {
    let expectation = "3 * sigma(offsets.offset), requirements.max_offset,";
    let with = |value: &str, limit: &str| spec_with(expectation, &format!("{value}, {limit},"));
    // Over a quantity, an estimate of a number, stated in its unit by
    // to(...), as Python's `.stated(...)` states it.
    assert_eq!(
        with(
            "to(3 * sigma(offsets.offset) / q(\"1 V\"), \"V/V\")",
            "requirements.max_offset / q(\"1 V\")"
        ),
        Vec::<String>::new()
    );
    let refused = |value: &str, limit: &str| with(value, limit).join("\n");
    assert_eq!(
        refused(
            "3 * sigma(offsets.offset) / q(\"1 V\")",
            "requirements.max_offset / q(\"1 V\")"
        ),
        "spec:32:25: a statistic divided by a quantity is an estimate of a number, whose unit the spec states: write the value as to(..., \"V/V\")"
    );
    assert_eq!(
        refused(
            "to(3 * sigma(offsets.offset), \"mV\")",
            "requirements.max_offset"
        ),
        "spec:32:25: to(...) of an estimate states the unit of an estimate of a number, which a division by a quantity leaves, and this one is in its unit"
    );
    // A number scales it, a field of a number's too, and a quantity shifts
    // it; a quantity scales it not, nor is it taken from anything, as
    // Python's `Estimate` raises; and a number shifts no estimate in V, of
    // another dimension, which the units refuse first.
    assert_eq!(
        with(
            "3 * sigma(offsets.offset) * parameters.tail_ratio + q(\"1 mV\")",
            "requirements.max_offset"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        refused(
            "sigma(offsets.offset) * q(\"3 1\")",
            "requirements.max_offset"
        ),
        "spec:32:25: an estimate scales by a number; no arithmetic carries units, so a product with a quantity is made by hand where the spec computes it"
    );
    assert_eq!(
        refused("sigma(offsets.offset) + 1", "requirements.max_offset"),
        "spec:32:25: can't add V (at 32:25) to 1 (at 32:49): an addition's operands are of one dimension"
    );
    assert_eq!(
        refused(
            "q(\"1 V\") - sigma(offsets.offset)",
            "requirements.max_offset"
        ),
        "spec:32:25: an estimate scales by a number, divides by a number or a quantity, shifts by either, takes its absolute value, and of a number states its unit, to(..., \"<unit>\"): nothing else of it means anything"
    );
    // A limit is a quantity, no statistic.
    assert_eq!(
        refused("3 * sigma(offsets.offset)", "sigma(offsets.offset)"),
        "spec:32:52: a limit is a quantity, not a statistic of Monte Carlo samples: hold the statistic to it, as an expectation's value"
    );
}

#[test]
fn a_drawing_with_a_character_beyond_ascii_is_refused_at_it() {
    let text = replaced(
        BENCH,
        "    VDD      VIN       CL",
        "    éDD      VIN       CL",
    );
    let bench = read_bench(&text).expect("it reads");
    let diagnostics = check_bench(&bench, &schema());
    assert_eq!(
        diagnostics[0].render("bench", &text),
        "bench:9:5: the drawing doesn't parse: non-ASCII character 'é'\n    éDD      VIN       CL\n    ^\n"
    );
    // A range inside a character renders around it.
    let inside = Diagnostic {
        at: diagnostics[0].at.map(|at| crate::At {
            start: at.start + 1,
            end: at.start + 1,
            ..at
        }),
        ..diagnostics[0].clone()
    };
    assert!(inside.render("bench", &text).ends_with("    ^\n"));
}

#[test]
fn a_repeated_role_left_out_binds_nothing() {
    assert_eq!(
        bench_with(
            "voltages = [\"out\"], currents = [\"VDD\", \"VIN\"]",
            "voltages = [\"out\"]"
        ),
        [
            "spec:18:21: levels.currents has no \"VDD\": its instance reads no currents; bind them in the bench, currents = [\"VDD\"]"
        ]
    );
}

#[test]
fn a_file_of_crlf_lines_reads_and_checks_as_its_lf_one() {
    assert_eq!(diagnostics(&crlf(BENCH), &crlf(SPEC)), Vec::<String>::new());
    let text = crlf(&replaced(
        BENCH,
        "    VDD      VIN       CL",
        "    VDD      VIN       CL      C2",
    ));
    let bench = read_bench(&text).expect("it reads");
    let diagnostics = check_bench(&bench, &schema());
    assert!(
        diagnostics[0]
            .render("bench", &text)
            .starts_with("bench:9:32: C2 is drawn and has no entry in elements"),
    );
    assert!(
        diagnostics[0]
            .render("bench", &text)
            .ends_with("\n    VDD      VIN       CL      C2\n                               ^^\n")
    );
}

#[test]
fn pi_is_the_evaluators_constant() {
    assert_eq!(
        bench_with("vsource(condition.vdd)", "vsource(condition.vdd * pi / pi)"),
        Vec::<String>::new()
    );
}

#[test]
fn an_integer_parameter_is_held_to_its_fields_range() {
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = 2147483648"),
        ["bench:54:26: per_decade is an int32, from -2147483648 to 2147483647, not 2147483648"]
    );
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = 2 ** 31"),
        ["bench:54:26: per_decade is an int32, from -2147483648 to 2147483647, not 2147483648"]
    );
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = 2 * 5"),
        Vec::<String>::new()
    );
    assert_eq!(
        bench_with("per_decade = 10", "per_decade = pi"),
        ["bench:54:26: per_decade is an int32, a whole number, not 3.141592653589793"]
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
    // Each fault where the reader would refuse it, and what it leaves
    // unresolved besides: the element renamed isn't drawn, and the
    // reserved measure's statistics read no measure.
    assert_eq!(
        rendered(&check(&bench, &spec, &schema()), BENCH, SPEC),
        [
            "bench:9:24: CL is drawn and has no entry in elements: give its kind and value there, as \"CL\": capacitor(q(\"1 pF\")); the kinds are dut(), vsource(...), isource(...), resistor(...), capacitor(...) and inductor(...)",
            "bench:21:17: \"Cl\" is no name of elements: a name is an element's name in the drawing: an upper-case letter, then upper-case letters and digits, as \"VDD\"",
            "bench:21:17: Cl is not in the drawing: draw it, or leave it out",
            "bench:24:9: fixtures has biased twice",
            "bench:47:46: inp is given twice",
            "spec:6:9: a test is named without test_, which its reports add: \"response\"",
            "spec:28:17: sigma is reserved, as the expressions read it: name it otherwise",
            "spec:32:29: nothing is named offsets here: sigma reads a measure of the test, of cases and sigma",
            "spec:32:85: a label names the expectation in its report: it is empty",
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
fn every_fixture_use_gives_each_parameter_once() {
    // As a proto, which no reader read: the typical DC state's fixture and
    // an activity's, each given its parameter twice.
    let mut spec = read_spec(SPEC).expect("the spec reads");
    let binding = crate::model::Binding {
        name: "level".to_string(),
        value: Expression {
            text: "condition.vdd / 2".to_string(),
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
            "bench:63:18: a temperature, in degC, is a number, as 27 or 0.9",
            "bench:63:18: a supply, a fraction of the nominal one, is a number, as 27 or 0.9",
            "spec:7:48: a temperature, in degC, is a number, as 27 or 0.9",
            "spec:7:73: a supply, a fraction of the nominal one, is a number, as 27 or 0.9",
        ]
    );
}
