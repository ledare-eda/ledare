// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The bench view's tests' fixtures, on a block and a measurement type of
//! their own (bench_view_test.proto), drawn on a circuit of four ports:
//! the bench, the spec and the checks that each file's tests make views of.

use crate::fill::{Inputs, view};
use crate::proto::BenchView;
use crate::summary;
use buffa::{Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::{
    DynamicMessage, MapKey, MapValue, ReflectMessageMut, Value as Field,
};
use circuit_rust_proto::ledare::{Module, Package, Port, module, port};
use pdk_rust_proto::ledare::{DeviceClass, Pdk};
use quantity_rust_proto::ledare::Quantity;
use spec_fixtures::load::Text;
use spec_format::{FileDescriptorSet, MeasurementType, TypeRole, fixture_scene, read_bench};
pub(crate) use spec_report_rust_proto::ledare::spec_report::Netlist;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) const PARAMETERS: &str = "ledare.bench_view_test.TestParameters";

pub(crate) const REQUIREMENTS: &str = "ledare.bench_view_test.TestRequirements";

pub(crate) const BENCH: &str = r#"
half_supply = condition().vdd / 2

follower = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(half_supply, ac = q("1 V"), at = (6, 14)),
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
    doc = "The block as a follower.",
)

open = fixture(
    parameters = [level := parameter("V")],
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(level, at = (6, 14)),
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
        "gain": probe(
            follower,
            output = net("out"),
            source = source("VIN"),
            start = q("1 kHz"),
            doc = "The gain at the output.",
        ),
        "open_gain": probe(
            testbench(open, level = half_supply),
            output = net("out"),
            source = source("VIN"),
            start = q("1 kHz"),
            at = pvt(corner = "ss", temperature = 27, supply = 1.0),
        ),
        "unread": probe(follower, output = net("out"), source = source("VIN"), start = q("10 Hz")),
    },
)
"#;

pub(crate) const SPEC: &str = r#"
pvt = corners("tt", "ss") * temperatures(-40, 125)
reference = q("1 V")
target_level = r().high_per_supply * reference

spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "response": test(
            conditions = pvt,
            measures = [gain := bench().gain],
            expect = [
                at_least(amplitude_db(gain.gain), r().min_gain, label = "gain", doc = "In dB."),
                at_least(gain.high, r().high_per_supply * condition().vdd, label = "high"),
            ],
            doc = "The response.",
        ),
        "nominal": test(
            measures = [open := bench().open_gain],
            expect = [within(open.high, target_level, absolute = q("0.01 V"), label = "level")],
        ),
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 5)],
            expect = [at_most(3 * sigma(gains.gain), q("0.1 V/V"), label = "spread")],
        ),
        "area": test(expect = [at_most(layout().area, q("1e-9 m^2"), label = "area")]),
    },
)
"#;

pub(crate) fn q(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

pub(crate) fn descriptors() -> FileDescriptorSet {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("BENCH_VIEW_TEST_DESCRIPTORS").expect("the descriptors' path");
    let found = runfiles.rlocation(&path).expect("the descriptors");
    FileDescriptorSet::decode_from_slice(&std::fs::read(found).expect("the descriptors"))
        .expect("the tests' descriptors")
}

pub(crate) fn message(
    pool: &Arc<DescriptorPool>,
    full_name: &str,
    fields: Vec<(&str, Field)>,
) -> Vec<u8> {
    let mut found = DynamicMessage::new_by_name(pool.clone(), full_name).expect("the message");
    let descriptor = pool.message(found.message_index());
    for (name, value) in fields {
        let field = descriptor.field_by_name(name).expect("the field");
        found.try_set(field, value).expect("the value");
    }
    found.encode_to_vec()
}

pub(crate) fn quantity(pool: &Arc<DescriptorPool>, value: f64, unit: &str) -> Field {
    let mut found = DynamicMessage::new_by_name(pool.clone(), "ledare.Quantity").expect("Quantity");
    let descriptor = pool.message(found.message_index());
    found
        .try_set(
            descriptor.field_by_name("value").expect("value"),
            Field::F64(value),
        )
        .expect("value");
    found
        .try_set(
            descriptor.field_by_name("unit").expect("unit"),
            Field::String(unit.to_string()),
        )
        .expect("unit");
    Field::Message(found)
}

pub(crate) fn circuit() -> Package {
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: buffa::EnumValue::from(direction),
        role: buffa::EnumValue::from(role),
        ..Default::default()
    };
    Package {
        top: "amp".to_string(),
        modules: vec![Module {
            name: "amp".to_string(),
            kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                port("out", port::Direction::OUTPUT, port::Role::SIGNAL),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub(crate) fn probe(descriptors: &FileDescriptorSet) -> MeasurementType {
    let role = |field: &str, reference: &str| TypeRole {
        field: field.to_string(),
        reference: reference.to_string(),
        repeated: false,
    };
    MeasurementType {
        name: "probe".to_string(),
        parameters: "ledare.bench_view_test.ProbeParameters".to_string(),
        result: "ledare.bench_view_test.ProbeResult".to_string(),
        descriptors: descriptors.clone(),
        roles: vec![
            role("output", "ledare.Net"),
            role("source", "ledare.Source"),
        ],
        search: false,
        max_stages: 1,
    }
}

/// A PDK whose core devices' nominal supply is 1.8 V.
pub(crate) fn pdk() -> Pdk {
    Pdk {
        name: "test".to_string(),
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nominal_supply: MessageField::some(q(1.8, "V")),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub(crate) fn made() -> BenchView {
    made_with(None, None)
}

pub(crate) fn made_with(
    schematic: Option<crate::results::Check>,
    extracted: Option<crate::results::Check>,
) -> BenchView {
    made_with_all_curves(schematic, extracted, false)
}

pub(crate) fn made_with_all_curves(
    schematic: Option<crate::results::Check>,
    extracted: Option<crate::results::Check>,
    all_curves: bool,
) -> BenchView {
    made_of_options(SPEC, schematic, extracted, Vec::new(), all_curves, false)
        .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")))
}

/// The view of the tests' bench and the spec `spec`, of its checks, or
/// every reason that it can't be made.
pub(crate) fn made_of(
    spec: &'static str,
    schematic: Option<crate::results::Check>,
    extracted: Option<crate::results::Check>,
) -> Result<BenchView, Vec<String>> {
    made_of_unsimulated(spec, schematic, extracted, Vec::new())
}

/// The view of the tests' bench and `spec`, with `unsimulated` entries.
pub(crate) fn made_of_unsimulated(
    spec: &'static str,
    schematic: Option<crate::results::Check>,
    extracted: Option<crate::results::Check>,
    unsimulated: Vec<(String, String)>,
) -> Result<BenchView, Vec<String>> {
    made_of_options(spec, schematic, extracted, unsimulated, false, false)
}

/// The view of the tests' bench and `spec`, with `unsimulated`, `all_curves`,
/// and `saved_curves`.
pub(crate) fn made_of_options(
    spec: &'static str,
    schematic: Option<crate::results::Check>,
    extracted: Option<crate::results::Check>,
    unsimulated: Vec<(String, String)>,
    all_curves: bool,
    saved_curves: bool,
) -> Result<BenchView, Vec<String>> {
    made_of_bench(
        BENCH,
        spec,
        schematic,
        extracted,
        unsimulated,
        all_curves,
        saved_curves,
    )
}

/// The view of `bench` and `spec`, with `unsimulated`, `all_curves`, and
/// `saved_curves`.
pub(crate) fn made_of_bench(
    bench: &'static str,
    spec: &'static str,
    schematic: Option<crate::results::Check>,
    extracted: Option<crate::results::Check>,
    unsimulated: Vec<(String, String)>,
    all_curves: bool,
    saved_curves: bool,
) -> Result<BenchView, Vec<String>> {
    made_of_bench_on(
        bench,
        spec,
        pdk(),
        schematic,
        extracted,
        unsimulated,
        all_curves,
        saved_curves,
    )
}

/// A PDK as [`pdk`]'s whose core devices allow at most 1.95 V, as
/// sky130A's, so that a supply above 1.95 / 1.8 of nominal is capped.
pub(crate) fn capped_pdk() -> Pdk {
    use pdk_rust_proto::ledare::{
        DescriptorSignoff, MosfetVoltages, TerminalVoltages, VoltageFigure, VoltageFigures,
        Voltages, voltage_figure, voltages,
    };
    Pdk {
        signoff: MessageField::some(DescriptorSignoff {
            voltages: MessageField::some(Voltages {
                answer: Some(voltages::Answer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "core".to_string(),
                        nmos: MessageField::some(TerminalVoltages {
                            drain_source: MessageField::some(VoltageFigure {
                                figure: Some(voltage_figure::Figure::AtMost(Box::new(Quantity {
                                    value: Some(1.95),
                                    unit: Some("V".to_string()),
                                    ..Default::default()
                                }))),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..pdk()
    }
}

/// The view of `bench` and `spec` on `pdk`, as [`made_of_bench`] makes it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn made_of_bench_on(
    bench: &'static str,
    spec: &'static str,
    pdk: Pdk,
    schematic: Option<crate::results::Check>,
    extracted: Option<crate::results::Check>,
    unsimulated: Vec<(String, String)>,
    all_curves: bool,
    saved_curves: bool,
) -> Result<BenchView, Vec<String>> {
    let text = bench;
    let descriptors = descriptors();
    let pool = Arc::new(DescriptorPool::new(descriptors.clone()).expect("a pool"));
    let parameters = message(
        &pool,
        PARAMETERS,
        vec![("bias_current", quantity(&pool, 20.0, "uA"))],
    );
    let requirements = message(
        &pool,
        REQUIREMENTS,
        vec![
            ("load", quantity(&pool, 1e-12, "F")),
            ("min_gain", quantity(&pool, 30.0, "dB")),
            ("high_per_supply", Field::F64(0.9)),
            (
                "loads",
                Field::List(vec![
                    quantity(&pool, 1.0, "pF"),
                    quantity(&pool, 2e-12, "F"),
                ]),
            ),
            (
                "unbounded_loads",
                Field::List(vec![
                    quantity(&pool, 1.0, "pF"),
                    quantity(&pool, f64::INFINITY, "F"),
                ]),
            ),
            (
                "unvalued_loads",
                Field::List(vec![quantity(&pool, 1.0, "pF"), {
                    let mut unvalued = DynamicMessage::new_by_name(pool.clone(), "ledare.Quantity")
                        .expect("Quantity");
                    let unit = pool
                        .message(unvalued.message_index())
                        .field_by_name("unit")
                        .expect("unit");
                    unvalued
                        .try_set(unit, Field::String("F".to_string()))
                        .expect("its unit");
                    Field::Message(unvalued)
                }]),
            ),
            ("counts", Field::List(vec![Field::U32(3), Field::U32(2)])),
            (
                "fractions",
                Field::List(vec![Field::F64(0.5), Field::F64(1.0)]),
            ),
            (
                "load_groups",
                Field::Map(MapValue::from_entries(vec![(
                    MapKey::String("\x07".to_string()),
                    Field::Message({
                        let mut group = DynamicMessage::new_by_name(
                            pool.clone(),
                            "ledare.bench_view_test.LoadGroup",
                        )
                        .expect("a group");
                        let loads = pool
                            .message(group.message_index())
                            .field_by_name("loads")
                            .expect("loads");
                        group
                            .try_set(loads, Field::List(vec![quantity(&pool, 3.0, "pF")]))
                            .expect("its loads");
                        group
                    }),
                )])),
            ),
        ],
    );
    let package = circuit();
    let bench = read_bench(text).expect("the bench reads");
    let scenes: BTreeMap<_, _> = bench
        .fixtures
        .iter()
        .map(|fixture| {
            let resolved = fixture_scene(fixture, "test.bench", &package, None)
                .unwrap_or_else(|errors| panic!("{} draws: {errors:?}", fixture.name));
            (fixture.name.clone(), resolved.scene)
        })
        .collect();
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    unsafe {
        view(Inputs {
            block: "amp",
            pdk_name: "test",
            bench: Text {
                path: "test.bench",
                text,
            },
            spec: Text {
                path: "test.spec",
                text: spec,
            },
            types: vec![probe(&descriptors)],
            descriptors,
            parameters_type: PARAMETERS,
            requirements_type: REQUIREMENTS,
            circuit: package,
            parameters,
            requirements,
            pdk,
            scenes,
            schematic,
            extracted,
            probe_group: "//amp:amp@test",
            block_scene: None,
            block_levels: None,
            unsimulated,
            all_curves,
            saved_curves,
        })
    }
}

/// The scene of the tests' bench's fixture `follower`, as `bench_scenes`
/// checks it.
pub(crate) fn scene_of_follower() -> schematic_geometry::scene_proto::Scene {
    let bench = read_bench(BENCH).expect("the bench reads");
    let fixture = bench
        .fixtures
        .iter()
        .find(|f| f.name == "follower")
        .expect("the follower");
    fixture_scene(fixture, "test.bench", &circuit(), None)
        .unwrap_or_else(|errors| panic!("follower draws: {errors:?}"))
        .scene
}

pub(crate) fn shown(evaluated: Option<&crate::proto::Evaluated>) -> String {
    summary::value_text(evaluated)
}

/// A measurement of `test`'s `label` at a corner and a temperature, at the
/// nominal 1.8 V, against `at_least` in dB, as a check's report records it.
pub(crate) fn measured(
    test: &str,
    label: &str,
    corner: &str,
    temperature: f64,
    value: f64,
    at_least: f64,
) -> measurement_rust_proto::ledare::Measurement {
    use measurement_rust_proto::ledare::{Condition, Limit, Measurement, limit};
    let margin = value - at_least;
    Measurement {
        test: format!("test_{test}"),
        label: label.to_string(),
        condition: MessageField::some(Condition {
            corner: corner.to_string(),
            temperature: MessageField::some(q(temperature, "degC")),
            vdd: MessageField::some(q(1.8, "V")),
            ..Default::default()
        }),
        value,
        unit: "dB".to_string(),
        limit: MessageField::some(Limit {
            kind: Some(limit::Kind::AtLeast(at_least)),
            ..Default::default()
        }),
        passed: margin >= 0.0,
        margin,
        no_relative_margin: true,
        quantity: true,
        ..Default::default()
    }
}

/// A measurement of a spread of Monte Carlo samples, `test`'s `label` at
/// its nominal condition, 0.05 V/V against at most 0.1 V/V, as the run
/// records one of `3 * sigma(...)`: of its estimate, and of where its
/// figures stand on its samples' axis, a distance from their mean.
pub(crate) fn sampled_spread(
    test: &str,
    label: &str,
) -> measurement_rust_proto::ledare::Measurement {
    use measurement_rust_proto::ledare::{Limit, SampleAxis, Sampled, limit};
    let mut found = measured(test, label, "tt", 27.0, 0.05, 0.0);
    found.unit = "V/V".to_string();
    found.limit = MessageField::some(Limit {
        kind: Some(limit::Kind::AtMost(0.1)),
        ..Default::default()
    });
    found.margin = 0.05;
    found.passed = true;
    found.no_relative_margin = false;
    found.relative_margin = 0.5;
    found.sampled = MessageField::some(Sampled {
        estimate: 0.04,
        samples: 5,
        confidence: 0.95,
        axis: buffa::EnumValue::from(SampleAxis::DISTANCE),
        ..Default::default()
    });
    found
}

/// A check's report of `response/gain` at the test's four conditions but
/// the last, of which it records an error, with its pool's extractions,
/// none.
pub(crate) fn check(netlist: Netlist, module: &str, values: [f64; 3]) -> crate::results::Check {
    use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport, TestError};
    let measurements = vec![
        measured("response", "gain", "tt", -40.0, values[0], 30.0),
        measured("response", "gain", "tt", 125.0, values[1], 30.0),
        measured("response", "gain", "ss", -40.0, values[2], 30.0),
    ];
    let worst = measurements
        .iter()
        .min_by(|a, b| a.margin.total_cmp(&b.margin))
        .cloned()
        .expect("a worst");
    let report = SpecReport {
        block: "//test:amp".to_string(),
        pdk: "test".to_string(),
        module: module.to_string(),
        netlist: buffa::EnumValue::from(netlist),
        expectations: vec![ExpectationSummary {
            test: "test_response".to_string(),
            label: "gain".to_string(),
            passed: measurements.iter().all(|m| m.passed),
            evaluations: 3,
            failures: i32::try_from(measurements.iter().filter(|m| !m.passed).count()).unwrap_or(0),
            worst: MessageField::some(worst),
            ..Default::default()
        }],
        errors: vec![TestError {
            test: "test_response".to_string(),
            condition: MessageField::some(measurement_rust_proto::ledare::Condition {
                corner: "ss".to_string(),
                temperature: MessageField::some(q(125.0, "degC")),
                vdd: MessageField::some(q(1.8, "V")),
                ..Default::default()
            }),
            message: "the solver didn't converge".to_string(),
            ..Default::default()
        }],
        measurements,
        ..Default::default()
    };
    crate::results::Check {
        reports: vec![report],
        extracted: spec_fixtures::protocol::Responses::default().encode_to_vec(),
        pool: None,
        figures: Vec::new(),
        block_under_test: None,
    }
}

/// `check`'s before layout, which leaves `test_nominal` out, as though it
/// needed the drawn layout (`SpecReport.left_to_layout`), so that its line
/// `nominal/level` is unchecked.
pub(crate) fn check_leaving_nominal() -> crate::results::Check {
    let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
    found.reports[0].left_to_layout = vec![spec_report_rust_proto::ledare::LeftToLayout {
        test: "test_nominal".to_string(),
        labels: vec!["level".to_string()],
        why: "it reads the drawn cell's size, layout().area or layout().width".to_string(),
        ..Default::default()
    }];
    found
}

/// A check's report of `response/high`, in V, at the test's first three
/// conditions, each against its own bound where `limits` gives three.
pub(crate) fn high_check(
    netlist: Netlist,
    values: [f64; 3],
    limits: [f64; 3],
) -> crate::results::Check {
    use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};
    let measurements: Vec<_> = [("tt", -40.0), ("tt", 125.0), ("ss", -40.0)]
        .into_iter()
        .zip(values.into_iter().zip(limits))
        .map(|((corner, temperature), (value, limit))| {
            let mut found = measured("response", "high", corner, temperature, value, limit);
            found.unit = "V".to_string();
            found.no_relative_margin = false;
            found.relative_margin = found.margin / limit;
            found
        })
        .collect();
    let worst = measurements
        .iter()
        .min_by(|a, b| a.relative_margin.total_cmp(&b.relative_margin))
        .cloned()
        .expect("a worst");
    crate::results::Check {
        reports: vec![SpecReport {
            block: "//test:amp".to_string(),
            pdk: "test".to_string(),
            module: "amp_0".to_string(),
            netlist: buffa::EnumValue::from(netlist),
            expectations: vec![ExpectationSummary {
                test: "test_response".to_string(),
                label: "high".to_string(),
                passed: measurements.iter().all(|m| m.passed),
                evaluations: 3,
                worst: MessageField::some(worst),
                ..Default::default()
            }],
            measurements,
            ..Default::default()
        }],
        extracted: spec_fixtures::protocol::Responses::default().encode_to_vec(),
        pool: None,
        figures: Vec::new(),
        block_under_test: None,
    }
}

/// A call's extracted result of the tests' measurement type, `ProbeResult`:
/// its gain, in V/V, its high, in V, and each code's linearity.
pub(crate) fn probe_result(
    gain: f64,
    high: f64,
    linearity: &[f64],
) -> spec_fixtures::protocol::response::Outcome {
    probe_result_with_outputs(gain, high, linearity, &[])
}

/// Like `probe_result`, with named `outputs` (`ProbeSpan` entries with `low`
/// and `high` in V) for testing dotted paths through maps of messages.
pub(crate) fn probe_result_with_outputs(
    gain: f64,
    high: f64,
    linearity: &[f64],
    outputs: &[(&str, f64, f64)],
) -> spec_fixtures::protocol::response::Outcome {
    probe_result_with_collections(gain, high, linearity, outputs, &[])
}

/// Like `probe_result_with_outputs`, also filling `alt_outputs` for testing
/// two collections whose members share a key in one figure.
pub(crate) fn probe_result_with_collections(
    gain: f64,
    high: f64,
    linearity: &[f64],
    outputs: &[(&str, f64, f64)],
    alt_outputs: &[(&str, f64, f64)],
) -> spec_fixtures::protocol::response::Outcome {
    let with_settling: Vec<(&str, f64, f64, &[f64])> = outputs
        .iter()
        .map(|&(n, lo, hi)| (n, lo, hi, &[][..]))
        .collect();
    let alt_with_settling: Vec<(&str, f64, f64, &[f64])> = alt_outputs
        .iter()
        .map(|&(n, lo, hi)| (n, lo, hi, &[][..]))
        .collect();
    probe_result_with_settling(gain, high, linearity, &with_settling, &alt_with_settling)
}

/// One `ProbeSpan` entry for test fixtures: `(name, low_v, high_v, settling_s,
/// power_gain_w_per_w)`.
pub(crate) type SpanSpec<'a> = (&'a str, f64, f64, &'a [f64], &'a [f64]);

/// Like `probe_result_with_collections`, with optional `settling` times (in s)
/// on each `ProbeSpan` for testing indexed repeated fields after a map.
pub(crate) fn probe_result_with_settling(
    gain: f64,
    high: f64,
    linearity: &[f64],
    outputs: &[(&str, f64, f64, &[f64])],
    alt_outputs: &[(&str, f64, f64, &[f64])],
) -> spec_fixtures::protocol::response::Outcome {
    let with_power: Vec<SpanSpec<'_>> = outputs
        .iter()
        .map(|&(n, lo, hi, s)| (n, lo, hi, s, &[][..]))
        .collect();
    let alt_with_power: Vec<SpanSpec<'_>> = alt_outputs
        .iter()
        .map(|&(n, lo, hi, s)| (n, lo, hi, s, &[][..]))
        .collect();
    probe_result_with_span_fields(gain, high, linearity, &with_power, &alt_with_power)
}

/// Like `probe_result_with_settling`, also carrying optional `power_gain`
/// ratios (in W/W) on each `ProbeSpan`.
pub(crate) fn probe_result_with_span_fields(
    gain: f64,
    high: f64,
    linearity: &[f64],
    outputs: &[SpanSpec<'_>],
    alt_outputs: &[SpanSpec<'_>],
) -> spec_fixtures::protocol::response::Outcome {
    let descriptors = descriptors();
    let pool = Arc::new(DescriptorPool::new(descriptors).expect("a pool"));
    let mut fields = vec![
        ("gain", quantity(&pool, gain, "V/V")),
        ("high", quantity(&pool, high, "V")),
    ];
    if !linearity.is_empty() {
        fields.push((
            "linearity",
            Field::List(linearity.iter().map(|v| quantity(&pool, *v, "1")).collect()),
        ));
    }
    let build_spans = |entries: &[SpanSpec<'_>]| {
        let mut map = buffa_descriptor::reflect::MapValue::new();
        for &(name, low, high, settling, power_gain) in entries {
            let mut span =
                DynamicMessage::new_by_name(pool.clone(), "ledare.bench_view_test.ProbeSpan")
                    .expect("ProbeSpan");
            let mut span_fields = vec![
                ("low", quantity(&pool, low, "V")),
                ("high", quantity(&pool, high, "V")),
            ];
            if !settling.is_empty() {
                span_fields.push((
                    "settling",
                    Field::List(settling.iter().map(|t| quantity(&pool, *t, "s")).collect()),
                ));
            }
            if !power_gain.is_empty() {
                span_fields.push((
                    "power_gain",
                    Field::List(
                        power_gain
                            .iter()
                            .map(|p| quantity(&pool, *p, "W/W"))
                            .collect(),
                    ),
                ));
            }
            let span_bytes = message(&pool, "ledare.bench_view_test.ProbeSpan", span_fields);
            span.merge(&span_bytes).expect("span bytes");
            map.insert(
                buffa_descriptor::reflect::MapKey::String(name.to_string()),
                Field::Message(span),
            );
        }
        Field::Map(map)
    };
    if !outputs.is_empty() {
        fields.push(("outputs", build_spans(outputs)));
    }
    if !alt_outputs.is_empty() {
        fields.push(("alt_outputs", build_spans(alt_outputs)));
    }
    spec_fixtures::protocol::response::Outcome::Result(Box::new(spec_fixtures::protocol::Packed {
        type_name: "ledare.bench_view_test.ProbeResult".to_string(),
        payload: message(&pool, "ledare.bench_view_test.ProbeResult", fields),
        ..Default::default()
    }))
}

/// A pool's extractions of `outcomes`, each a call's by its id
/// (`<test>/<condition>/<measure>/<sample>`), as `Check.extracted` holds
/// them.
pub(crate) fn extracted(
    outcomes: Vec<(&str, spec_fixtures::protocol::response::Outcome)>,
) -> Vec<u8> {
    spec_fixtures::protocol::Responses {
        responses: outcomes
            .into_iter()
            .map(|(id, outcome)| spec_fixtures::protocol::Response {
                id: id.to_string(),
                outcome: Some(outcome),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec()
}

/// Builds a `BenchView` for a 2-bit grouped circuit whose `inputs` port group
/// `[inp0, inp1]` is bound through `sources_for(...)` in `bench_text`.
pub(crate) fn made_grouped_port_binding(
    bench_text: &'static str,
    with_scenes: bool,
) -> Result<BenchView, Vec<String>> {
    let descriptors = descriptors();
    let pool = Arc::new(DescriptorPool::new(descriptors.clone()).expect("a pool"));
    let parameters = message(
        &pool,
        PARAMETERS,
        vec![("bias_current", quantity(&pool, 20.0, "uA"))],
    );
    let requirements = message(
        &pool,
        REQUIREMENTS,
        vec![
            ("load", quantity(&pool, 1e-12, "F")),
            ("min_gain", quantity(&pool, 30.0, "dB")),
            ("high_per_supply", Field::F64(0.9)),
        ],
    );
    let port = |name: &str, dir: port::Direction, role: port::Role, group: &str| Port {
        name: name.to_string(),
        direction: buffa::EnumValue::from(dir),
        role: buffa::EnumValue::from(role),
        group: group.to_string(),
        ..Default::default()
    };
    let package = Package {
        top: "amp".to_string(),
        modules: vec![Module {
            name: "amp".to_string(),
            kind: buffa::EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port("inp0", port::Direction::INPUT, port::Role::SIGNAL, "inputs"),
                port("inp1", port::Direction::INPUT, port::Role::SIGNAL, "inputs"),
                port("out", port::Direction::OUTPUT, port::Role::SIGNAL, ""),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY, ""),
                port("vss", port::Direction::INOUT, port::Role::GROUND, ""),
            ],
            body: Some(module::Body::Netlist(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut probe_type = probe(&descriptors);
    probe_type.parameters = "ledare.bench_view_test.GroupedProbeParameters".to_string();
    probe_type.roles.push(TypeRole {
        field: "bit_sources".to_string(),
        reference: "ledare.Source".to_string(),
        repeated: true,
    });
    let scenes = if with_scenes {
        let bench = read_bench(bench_text).expect("the grouped bench reads");
        bench
            .fixtures
            .iter()
            .map(|fixture| {
                let resolved = fixture_scene(fixture, "grouped.bench", &package, None)
                    .unwrap_or_else(|errors| panic!("{} draws: {errors:?}", fixture.name));
                (fixture.name.clone(), resolved.scene)
            })
            .collect()
    } else {
        BTreeMap::new()
    };
    let spec_text = r#"
spec(
    no_dc_state = "grouped port test",
    no_activity = "grouped port test",
    no_steering = "grouped port test",
    tests = {
        "check": test(
            measures = [drive := bench().drive],
            expect = [at_least(drive.gain, q("1 V/V"), label = "gain")],
        ),
    },
)
"#;
    // SAFETY: the test's own in-memory inputs, no concurrent writes.
    unsafe {
        view(Inputs {
            block: "amp",
            pdk_name: "test",
            bench: Text {
                path: "grouped.bench",
                text: bench_text,
            },
            spec: Text {
                path: "grouped.spec",
                text: spec_text,
            },
            types: vec![probe_type],
            descriptors,
            parameters_type: PARAMETERS,
            requirements_type: REQUIREMENTS,
            circuit: package,
            parameters,
            requirements,
            pdk: pdk(),
            scenes,
            schematic: None,
            extracted: None,
            probe_group: "//amp:amp@test",
            block_scene: None,
            block_levels: None,
            unsimulated: Vec::new(),
            all_curves: false,
            saved_curves: false,
        })
    }
}
