// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes Rust-encoded spec view fragments for `tab_samples_test.mjs`:
//! - `--output`: `worst(...)` over Monte Carlo statistics across conditions and
//!   stages, including a condition without a judged key.
//! - `--fixes`: built through the real `spec_runner::evaluation::Evaluation`,
//!   `fill::view` and `html::render` pipeline, exercising merged conditions,
//!   logarithmic-unit lines (dBV), spec formulas (keyed `weights` and `k = 4`),
//!   unevaluable expressions, and geometric statistics of linear samples, of
//!   samples in dB and of levels.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use bench_view::fill::{Inputs, view};
use bench_view::results::Check;
use bench_view::{html, proto};
use buffa::{DecodeOptions, EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::{
    DynamicMessage, MapKey, MapValue, ReflectMessageMut, Value as Field,
};
use circuit_rust_proto::ledare::{Module, Package, Port, module, port};
use measurement_rust_proto::ledare::Measurement;
use pdk_rust_proto::ledare::{DeviceClass, Pdk};
use quantity_rust_proto::ledare::Quantity;
use spec_fixtures::load::{Block, Text, loaded};
use spec_fixtures::protocol::{Packed, Response, Responses, response::Outcome};
use spec_format::{FileDescriptorSet, MeasurementType, TypeRole, fixture_scene, read_bench};
use spec_report_rust_proto::ledare::spec_report::Netlist;
use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};
use spec_runner::evaluation::Evaluation;
use spec_runner::figures::{ExpectedResults, Extracted};

fn cond(corner: &str, index: u32) -> proto::Condition {
    proto::Condition {
        corner: corner.into(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        vdd: 1.8,
        indices: vec![index],
        ..Default::default()
    }
}

fn samples_of(
    label: &str,
    condition: u32,
    statistic: &str,
    values: Vec<f64>,
    axis: &str,
) -> proto::Samples {
    let count = values.len() as f64;
    let mean = if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / count
    };
    let sigma = if values.len() > 1 {
        (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (count - 1.0)).sqrt()
    } else {
        0.0
    };
    proto::Samples {
        test: "mismatch".into(),
        label: label.into(),
        condition,
        statistic: statistic.into(),
        unit: if values.is_empty() {
            String::new()
        } else {
            "LSB".into()
        },
        values,
        mean,
        sigma,
        axis: axis.into(),
        ..Default::default()
    }
}

fn cell(
    condition: u32,
    value: f64,
    estimate: f64,
    high: f64,
    every: Option<(&str, i32)>,
    rank: u32,
) -> proto::Cell {
    let margin = high - value;
    let relative = margin / high;
    proto::Cell {
        condition,
        measured: true,
        value,
        text: format!("{value:.4}"),
        limit: format!("≤ {high} LSB"),
        margin,
        relative_margin: relative,
        margin_text: format!("{:+.1}%", relative * 100.0),
        passed: margin >= 0.0,
        tightness: relative,
        ranked: true,
        sampled: format!(
            "the 95% confidence bound of an estimate of {estimate} LSB from 10 samples"
        ),
        rank,
        every: every
            .map(|(k, n)| format!("the one nearest failing of {n}, at [{k}]"))
            .unwrap_or_default(),
        every_key: every.map(|(k, _)| k.to_string()),
        high: Some(high),
        unit_margin: margin,
        estimate: Some(estimate),
        samples: 10,
        confidence: 0.95,
        ..Default::default()
    }
}

fn build_view() -> proto::BenchView {
    let spread_s0 = vec![
        -0.08, -0.05, -0.03, -0.02, -0.01, 0.0, 0.01, 0.03, 0.05, 0.07,
    ];
    let spread_s1 = vec![-0.04, -0.03, -0.02, -0.01, 0.0, 0.0, 0.01, 0.02, 0.03, 0.04];
    let spread_x0 = vec![
        -0.07, -0.05, -0.04, -0.02, 0.0, 0.01, 0.02, 0.04, 0.05, 0.08,
    ];
    let abs_s0 = vec![
        -0.11, -0.10, -0.09, -0.09, -0.08, -0.08, -0.07, -0.07, -0.06, -0.05,
    ];
    let abs_s1 = vec![0.04, 0.05, 0.06, 0.06, 0.07, 0.07, 0.08, 0.08, 0.09, 0.10];
    let abs_x0 = vec![
        -0.10, -0.09, -0.08, -0.08, -0.07, -0.07, -0.06, -0.06, -0.05, -0.04,
    ];

    let schematic = proto::Results {
        netlist: "schematic".into(),
        module: "cdac_0".into(),
        lines: vec![
            proto::Line {
                test: "mismatch".into(),
                label: "dnl_3sigma".into(),
                limit: "≤ 0.25 LSB".into(),
                passed: true,
                evaluations: 2,
                worst: 0,
                unit: "LSB".into(),
                difference_unit: "LSB".into(),
                checked: true,
                expectation: "dnl_3sigma".into(),
                cells: vec![
                    cell(0, 0.1861, 0.1549, 0.25, Some(("16", 31)), 1),
                    cell(1, 0.1400, 0.1150, 0.25, Some(("8", 31)), 2),
                ],
                ..Default::default()
            },
            proto::Line {
                test: "mismatch".into(),
                label: "inl_abs_mean".into(),
                limit: "≤ 0.2 LSB".into(),
                passed: true,
                evaluations: 2,
                worst: 0,
                unit: "LSB".into(),
                difference_unit: "LSB".into(),
                checked: true,
                expectation: "inl_abs_mean".into(),
                cells: vec![
                    cell(0, 0.12, 0.08, 0.2, Some(("18", 32)), 1),
                    cell(1, 0.10, 0.07, 0.2, Some(("5", 32)), 2),
                ],
                ..Default::default()
            },
        ],
        samples: vec![
            samples_of(
                "dnl_3sigma",
                0,
                "3 * sigma(weights.dnl[1:])",
                spread_s0,
                "spread",
            ),
            samples_of(
                "dnl_3sigma",
                1,
                "3 * sigma(weights.dnl[1:])",
                spread_s1,
                "spread",
            ),
            samples_of("inl_abs_mean", 0, "abs(mean(weights.inl))", abs_s0, "abs"),
            samples_of("inl_abs_mean", 1, "abs(mean(weights.inl))", abs_s1, "abs"),
        ],
        ..Default::default()
    };

    let extracted = proto::Results {
        netlist: "extracted".into(),
        module: "cdac_0_extracted".into(),
        lines: vec![
            proto::Line {
                test: "mismatch".into(),
                label: "dnl_3sigma".into(),
                limit: "≤ 0.25 LSB".into(),
                passed: true,
                evaluations: 2,
                worst: 0,
                unit: "LSB".into(),
                difference_unit: "LSB".into(),
                checked: true,
                expectation: "dnl_3sigma".into(),
                cells: vec![
                    cell(0, 0.1849, 0.1539, 0.25, Some(("13", 31)), 1),
                    // Measured cell without a judged key (older report).
                    cell(1, 0.1500, 0.1200, 0.25, None, 2),
                ],
                ..Default::default()
            },
            proto::Line {
                test: "mismatch".into(),
                label: "inl_abs_mean".into(),
                limit: "≤ 0.2 LSB".into(),
                passed: false,
                evaluations: 1,
                worst: 0,
                unit: "LSB".into(),
                difference_unit: "LSB".into(),
                checked: true,
                expectation: "inl_abs_mean".into(),
                cells: vec![
                    cell(0, 0.11, 0.07, 0.2, Some(("13", 32)), 1),
                    // Errored condition with no measurement.
                    proto::Cell {
                        condition: 1,
                        error: "the solver didn't converge".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        samples: vec![
            samples_of(
                "dnl_3sigma",
                0,
                "3 * sigma(weights.dnl[1:])",
                spread_x0,
                "spread",
            ),
            samples_of(
                "dnl_3sigma",
                1,
                "3 * sigma(weights.dnl[1:])",
                Vec::new(),
                "spread",
            ),
            samples_of("inl_abs_mean", 0, "abs(mean(weights.inl))", abs_x0, "abs"),
            samples_of(
                "inl_abs_mean",
                1,
                "abs(mean(weights.inl))",
                Vec::new(),
                "abs",
            ),
        ],
        ..Default::default()
    };

    proto::BenchView {
        block: "cdac".into(),
        pdk: "test".into(),
        bench_file: "cdac.bench".into(),
        spec_file: "cdac.spec".into(),
        tests: vec![proto::Test {
            name: "mismatch".into(),
            conditions: MessageField::some(proto::Conditions {
                written: "corners(\"tt\", \"ss\")".into(),
                summary: "2 conditions: tt, ss".into(),
                conditions: vec![cond("tt", 0), cond("ss", 1)],
                ..Default::default()
            }),
            measures: vec![proto::Measure {
                name: "weights".into(),
                instance: "weights".into(),
                population: "monte_carlo".into(),
                samples: 10,
                written: "weights := monte_carlo(bench().weights, samples = 10)".into(),
                ..Default::default()
            }],
            expectations: vec![
                proto::Expectation {
                    label: "dnl_3sigma".into(),
                    kind: "at_most".into(),
                    value: "worst(3 * sigma(weights.dnl[1:]))".into(),
                    measures: vec!["weights".into()],
                    ..Default::default()
                },
                proto::Expectation {
                    label: "inl_abs_mean".into(),
                    kind: "at_most".into(),
                    value: "worst(abs(mean(weights.inl)))".into(),
                    measures: vec!["weights".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        schematic: MessageField::some(schematic),
        extracted: MessageField::some(extracted),
        ..Default::default()
    }
}

const PARAMETERS: &str = "ledare.bench_view_test.TestParameters";
const REQUIREMENTS: &str = "ledare.bench_view_test.TestRequirements";

const BENCH: &str = r#"
half_supply = condition().vdd / 2

follower = fixture(
    ground = "vss",
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(half_supply, ac = q("1 V"), at = (6, 14)),
        "CL": capacitor(r().load, at = (28, 14)),
    },
    wires = [
        wire("inp", ["VIN.p", "DUT.inp"]),
        wire("out", ["DUT.out", "CL.a"]),
    ],
    labels = [
        label("vdd", at = "VDD.p"),
        label("vdd", at = "DUT.vdd"),
        label("vss", at = "VDD.n"),
        label("vss", at = "VIN.n"),
        label("vss", at = "DUT.vss"),
        label("vss", at = "CL.b"),
    ],
)

bench(
    measurements = {
        "gain": probe(
            follower,
            output = "out",
            source = "VIN",
            start = q("1 kHz"),
        ),
    },
)
"#;

const FIXES_SPEC: &str = r#"
k = 4
weights = {"outa": q("1 1"), "outb": q("2 1")}

spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "merged": test(
            conditions = corners("tt") * supplies(0.56, 0.5600000000000002, 1.0),
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(3 * sigma(m.linearity)), q("2 1"), label = "lin_every"),
            ],
        ),
        "log_unit": test(
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(mean(m.outputs.low)), q("10 dBV"), label = "out_low_dbv"),
            ],
        ),
        "formulas": test(
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(mean(m.outputs.low * weights)), q("2 V"), label = "weighted_every"),
                at_most(worst(k * sigma(m.linearity[:-1])), q("5 1"), label = "k_sigma_every"),
            ],
        ),
        "unreadable": test(
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(mean(m.high * layout().coupling["inp"]["out"]), q("1 V*F"), label = "lay_mean"),
            ],
        ),
        "spread": test(
            conditions = corners("tt", "ss"),
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(3 * sigma(m.linearity)), q("1 1"), label = "lin_spread"),
            ],
        ),
        "missing_judged": test(
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(3 * sigma(m.linearity)), q("1 1"), label = "lin_missing"),
            ],
        ),
        "nonfinite": test(
            measures = [
                m_one := monte_carlo(bench().gain, samples = 3),
                m_all := monte_carlo(bench().gain, samples = 3),
                m_ends := monte_carlo(bench().gain, samples = 3),
            ],
            expect = [
                at_least(worst(mean(m_one.linearity)), q("0.5 1"), label = "lin_nonfinite"),
                at_least(worst(mean(m_all.linearity)), q("0.5 1"), label = "all_nonfinite"),
                at_least(worst(3 * sigma(m_ends.linearity)), q("0.5 1"), label = "ends_nonfinite"),
            ],
        ),
        "empty_key": test(
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(mean(m.outputs.low)), q("2 V"), label = "empty_map_every"),
            ],
        ),
        "tiny_spread": test(
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(3 * sigma(m.linearity)), q("1e-11 1"), label = "tight_lim"),
                at_most(worst(3 * sigma(m.linearity)), q("0.25 1"), label = "wide_lim"),
            ],
        ),
        "scaled_ulps": test(
            measures = [m := monte_carlo(bench().gain, samples = 2)],
            expect = [
                at_most(worst(3 * sigma(m.outputs.low)), q("2 V"), label = "high_mv_ulps"),
            ],
        ),
        "geometric": test(
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            derived = [squared := geometric_sigma(m.gain) ** 2],
            expect = [
                at_most(geometric_sigma(m.gain) ** 3, 2, label = "gain_factor"),
                at_least(geometric_mean(m.high), q("100 mV"), label = "high_mean"),
                at_most(geometric_sigma(amplitude_db(m.gain)) ** 3, q("8 dB"), label = "gain_3sigma"),
                at_least(geometric_mean(to(m.high, "dBV")), q("-30 dBV"), label = "high_dbv"),
                at_most(geometric_sigma(to(m.linearity[0], "%")) ** 3, q("150 %"), label = "lin_factor_pct"),
                at_most(squared ** 3, 5, label = "gain_chain"),
            ],
        ),
    },
)
"#;

fn q(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn dyn_message(pool: &Arc<DescriptorPool>, full_name: &str, fields: Vec<(&str, Field)>) -> Vec<u8> {
    let mut found = DynamicMessage::new_by_name(pool.clone(), full_name).expect("the message");
    let descriptor = pool.message(found.message_index());
    for (name, value) in fields {
        let field = descriptor.field_by_name(name).expect("the field");
        found.try_set(field, value).expect("the value");
    }
    found.encode_to_vec()
}

fn dyn_quantity(pool: &Arc<DescriptorPool>, value: f64, unit: &str) -> Field {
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

fn probe_outcome(
    pool: &Arc<DescriptorPool>,
    gain: f64,
    high: f64,
    linearity: &[f64],
    outputs: &[(&str, f64, f64)],
) -> Outcome {
    let mut map = MapValue::new();
    for &(name, low, high) in outputs {
        let mut msg = DynamicMessage::new_by_name(pool.clone(), "ledare.bench_view_test.ProbeSpan")
            .expect("ProbeSpan");
        let desc = pool.message(msg.message_index());
        msg.try_set(
            desc.field_by_name("low").expect("low"),
            dyn_quantity(pool, low, "V"),
        )
        .expect("low");
        msg.try_set(
            desc.field_by_name("high").expect("high"),
            dyn_quantity(pool, high, "V"),
        )
        .expect("high");
        map.insert(MapKey::String(name.to_string()), Field::Message(msg));
    }
    let payload = dyn_message(
        pool,
        "ledare.bench_view_test.ProbeResult",
        vec![
            ("gain", dyn_quantity(pool, gain, "V/V")),
            ("high", dyn_quantity(pool, high, "V")),
            (
                "linearity",
                Field::List(
                    linearity
                        .iter()
                        .map(|v| dyn_quantity(pool, *v, "1"))
                        .collect(),
                ),
            ),
            ("outputs", Field::Map(map)),
        ],
    );
    Outcome::Result(Box::new(Packed {
        type_name: "ledare.bench_view_test.ProbeResult".into(),
        payload,
        ..Default::default()
    }))
}

fn build_fixes_view(descriptors: FileDescriptorSet) -> proto::BenchView {
    let pool = Arc::new(DescriptorPool::new(descriptors.clone()).expect("a pool"));
    let parameters = dyn_message(
        &pool,
        PARAMETERS,
        vec![("bias_current", dyn_quantity(&pool, 20.0, "uA"))],
    );
    let requirements = dyn_message(
        &pool,
        REQUIREMENTS,
        vec![
            ("load", dyn_quantity(&pool, 1e-12, "F")),
            ("min_gain", dyn_quantity(&pool, 30.0, "dB")),
            ("high_per_supply", Field::F64(0.9)),
        ],
    );
    let pdk = Pdk {
        name: "test".to_string(),
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nominal_supply: MessageField::some(q(1.8, "V")),
            ..Default::default()
        }],
        ..Default::default()
    };
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    };
    let package = Package {
        top: "amp".to_string(),
        modules: vec![Module {
            name: "amp".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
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
    };
    let probe_type = MeasurementType {
        name: "probe".to_string(),
        parameters: "ledare.bench_view_test.ProbeParameters".to_string(),
        result: "ledare.bench_view_test.ProbeResult".to_string(),
        descriptors: descriptors.clone(),
        roles: vec![
            TypeRole {
                field: "output".into(),
                reference: "ledare.Net".into(),
                repeated: false,
            },
            TypeRole {
                field: "source".into(),
                reference: "ledare.Source".into(),
                repeated: false,
            },
        ],
        search: false,
        max_stages: 1,
    };

    let mut responses = Responses::default();
    let mut add = |id: String, outcome: Outcome| {
        responses.responses.push(Response {
            id,
            outcome: Some(outcome),
            ..Default::default()
        });
    };
    // Finding 1: conditions 0 and 1 merge into cell 0 (recorded alike),
    // condition 2 is unmerged cell 1 ([0.1, 0.3, 0.5] at [2], mean 0.3, sigma 0.2).
    let m0 = [[0.10, 0.20, 0.80], [0.11, 0.22, 0.70], [0.12, 0.21, 0.90]];
    let m1 = [[0.10, 0.20, 0.00], [0.11, 0.22, 0.10], [0.12, 0.21, 0.9583]];
    let m2 = [[0.10, 0.20, 0.10], [0.11, 0.22, 0.30], [0.12, 0.21, 0.50]];
    // Finding 2: judged samples [0.2, 0.4, 0.6] V against 10 dBV.
    let log_out = [
        [("outa", 0.2, 3.0), ("outb", 0.05, 3.0)],
        [("outa", 0.4, 3.0), ("outb", 0.06, 3.0)],
        [("outa", 0.6, 3.0), ("outb", 0.07, 3.0)],
    ];
    // Finding 3: keyed weights and k = 4.
    let form_out = [
        [("outa", 0.2, 3.0), ("outb", 0.3, 3.0)],
        [("outa", 0.25, 3.0), ("outb", 0.35, 3.0)],
        [("outa", 0.3, 3.0), ("outb", 0.4, 3.0)],
    ];
    let form_lin = [[0.1, 0.2, 0.9], [0.15, 0.4, 0.9], [0.12, 0.3, 0.9]];
    // Spread test: member [0] is unspread (all 0.0), [1] moderate, [2] judged
    // (widest), [3] small; condition 1 is marked budgeted after `fill::view`.
    let sp0 = [
        [0.0, 0.10, -0.08, 0.02],
        [0.0, 0.12, 0.00, 0.03],
        [0.0, 0.14, 0.08, 0.04],
    ];
    let sp1 = [
        [0.0, 0.05, -0.04, 0.01],
        [0.0, 0.06, 0.00, 0.02],
        [0.0, 0.07, 0.04, 0.03],
    ];
    // Missing-judged test: real evaluation runs on 5 elements where [4] is
    // widest (so the recorder judges [4]), then the view's `Check.extracted`
    // drops index 4 to simulate a pool extraction missing the judged key.
    let miss_eval = [
        [0.0, 0.10, -0.08, 0.02, -0.15],
        [0.0, 0.12, 0.00, 0.03, 0.00],
        [0.0, 0.14, 0.08, 0.04, 0.15],
    ];
    // Non-finite tests produced straight by the real recorder from finite
    // samples (the runner refuses non-finite input quantities, while finite
    // samples that overflow sum or squared deviation yield +/-inf or NaN
    // statistics):
    // - `m_one` (`at_least(worst(mean(...)))`): [0] and [3] finite; [1] sums to
    //   +inf -> estimate +inf, lower bound (+inf - +inf) = NaN, judged first;
    //   [2] has finite mean 0.0 and overflowing deviation -> estimate 0.0,
    //   lower bound -inf (partial non-finite).
    // - `m_all` (`at_least(worst(mean(...)))`): [0, 1, 3] sum to -inf -> bound
    //   -inf, estimate -inf, margin -inf; [2] sums to +inf -> bound NaN,
    //   estimate +inf, margin NaN (judged before any other).
    // - `m_ends` (`at_least(worst(3 * sigma(...)))`): [0, 3] overflow sigma to
    //   +inf (pass `at_least` with +inf margin); [1] has the smallest finite
    //   spread and is judged.
    let nf_one = [
        [0.10, 1e308, 0.0, 0.80],
        [0.20, 1e308, 1e200, 0.90],
        [0.30, 0.0, -1e200, 1.00],
    ];
    let nf_all = [
        [-1e308, -1e308, 1e308, -1e308],
        [-1e308, -1e308, 1e308, -1e308],
        [0.0, 0.0, 0.0, 0.0],
    ];
    let nf_ends = [
        [0.0, 0.10, -0.08, 0.0],
        [1e200, 0.12, 0.00, 1e200],
        [-1e200, 0.14, 0.08, -1e200],
    ];
    // Empty map key test: keys "", "outa", "outb".
    let empty_out = [
        [("", 0.15, 3.0), ("outa", 0.25, 3.0), ("outb", 0.45, 3.0)],
        [("", 0.20, 3.0), ("outa", 0.30, 3.0), ("outb", 0.50, 3.0)],
        [("", 0.25, 3.0), ("outa", 0.35, 3.0), ("outb", 0.55, 3.0)],
    ];
    // Tiny-spread test: samples [1 - 1e-13, 1, 1 + 1e-13] (differ by ~450 ULPs).
    let tiny = [
        [1.0 - 1e-13, 1.0 - 5e-14],
        [1.0, 1.0],
        [1.0 + 1e-13, 1.0 + 5e-14],
    ];
    // Scaled-ULP test: `outb` puts the line's shown unit in V so `outa`'s
    // samples [0.10028, 0.10028000000000001] arrive on the page in V and round
    // to one float64 when tab_samples.mjs scales them to mV (* 1000).
    let scaled_ulps = [
        [("outa", 0.10028_f64, 3.0), ("outb", 0.4_f64, 3.0)],
        [
            ("outa", 0.10028000000000001_f64, 3.0),
            ("outb", 2.0_f64, 3.0),
        ],
    ];
    for s in 0..3 {
        add(
            format!("merged/0/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &m0[s], &[]),
        );
        add(
            format!("merged/1/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &m1[s], &[]),
        );
        add(
            format!("merged/2/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &m2[s], &[]),
        );
        add(
            format!("log_unit/0/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &[], &log_out[s]),
        );
        add(
            format!("formulas/0/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &form_lin[s], &form_out[s]),
        );
        add(
            format!("unreadable/0/m/{s}"),
            probe_outcome(&pool, 2.0, [0.2, 0.4, 0.6][s], &[], &[]),
        );
        add(
            format!("spread/0/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &sp0[s], &[]),
        );
        add(
            format!("spread/1/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &sp1[s], &[]),
        );
        add(
            format!("missing_judged/0/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &miss_eval[s], &[]),
        );
        add(
            format!("nonfinite/0/m_one/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &nf_one[s], &[]),
        );
        add(
            format!("nonfinite/0/m_all/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &nf_all[s], &[]),
        );
        add(
            format!("nonfinite/0/m_ends/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &nf_ends[s], &[]),
        );
        add(
            format!("empty_key/0/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &[], &empty_out[s]),
        );
        add(
            format!("tiny_spread/0/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &tiny[s], &[]),
        );
    }
    for (s, out) in scaled_ulps.iter().enumerate() {
        add(
            format!("scaled_ulps/0/m/{s}"),
            probe_outcome(&pool, 2.0, 1.0, &[], out),
        );
    }
    // Geometric statistics: gains of 1.9, 2 and 2.1 V/V, highs of 0.2, 0.4
    // and 0.6 V, whose geometric mean is 0.3634 V, and linearities of 1,
    // 1.03 and 0.98, read in %.
    for (s, (gain, high, linearity)) in [(1.9, 0.2, 1.0), (2.0, 0.4, 1.03), (2.1, 0.6, 0.98)]
        .into_iter()
        .enumerate()
    {
        add(
            format!("geometric/0/m/{s}"),
            probe_outcome(&pool, gain, high, &[linearity], &[]),
        );
    }
    let extracted_bytes = responses.encode_to_vec();

    // Run real spec_runner Evaluation for all 9 tests (including `unreadable`,
    // which reads the layout's coupling, which the view's
    // `Check.block_under_test` below doesn't carry).
    let block = spec_fixtures::BlockUnderTest {
        pdk: MessageField::some(pdk.clone()),
        dut: MessageField::some(spec_fixtures::compile::Fixture {
            testbench: MessageField::some(package.clone()),
            ..Default::default()
        }),
        parameters: parameters.clone(),
        requirements: requirements.clone(),
        schematic: MessageField::some(package.clone()),
        area: MessageField::some(q(1.0, "m^2")),
        coupling: [(
            "inp".to_string(),
            spec_fixtures::Coupling {
                aggressors: [("out".to_string(), q(1.0, "F"))].into_iter().collect(),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    };
    let loaded_spec = loaded(
        Text {
            path: "test.bench",
            text: BENCH,
        },
        Text {
            path: "test.spec",
            text: FIXES_SPEC,
        },
        Block {
            block,
            descriptors: descriptors.clone(),
            parameters_type: PARAMETERS.to_string(),
            requirements_type: REQUIREMENTS.to_string(),
            types: vec![probe_type.clone()],
        },
    )
    .expect("loaded");
    let decoded_responses: Responses = DecodeOptions::new()
        .decode_from_slice(&extracted_bytes)
        .expect("responses");
    let expected = ExpectedResults::from_loaded(&loaded_spec);
    let extracted_map =
        Extracted::new(loaded_spec.pool.clone(), &expected, &decoded_responses).expect("extracted");
    let eval = Evaluation {
        spec_file: &loaded_spec.spec_file,
        formulas: &loaded_spec.spec_formulas,
        messages: &loaded_spec.messages,
        block: &loaded_spec.block,
        extracted: &extracted_map,
        typed: &spec_runner::evaluation::UNTYPED,
    };
    let mut report = SpecReport {
        netlist: EnumValue::from(Netlist::SCHEMATIC),
        module: "amp_0".into(),
        ..Default::default()
    };
    for test_name in [
        "merged",
        "log_unit",
        "formulas",
        "unreadable",
        "spread",
        "missing_judged",
        "nonfinite",
        "empty_key",
        "tiny_spread",
        "scaled_ulps",
        "geometric",
    ] {
        let spec_test = loaded_spec
            .spec
            .tests
            .iter()
            .find(|t| t.name == test_name)
            .expect("spec test");
        let expanded = loaded_spec
            .spec_formulas
            .expanded(
                &spec_test.conditions,
                &spec_test.added,
                &loaded_spec.spec_file,
            )
            .expect("expanded");
        let resolved = spec_fixtures::conditions::resolve(&expanded, &pdk).expect("resolved");
        for (idx, cond) in resolved.iter().enumerate() {
            let vdd = cond.vdd(&pdk).expect("vdd");
            let rec = eval.test(spec_test, idx, cond, vdd);
            assert!(rec.error.is_none(), "{test_name}@{idx}: {:?}", rec.error);
            report.measurements.extend(rec.measurements);
        }
    }
    // Every `SpecReport` measurement comes straight out of `Evaluation::test`
    // (`Made::record`) with zero hand edits. Verify the recorder's invariants
    // on every `worst(...)` measurement and assert the judged keys our tests
    // rely on.
    let same_f64 = |a: f64, b: f64| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan());
    for m in &report.measurements {
        if let Some(ev) = m.every.as_option() {
            assert_eq!(
                ev.count,
                i32::try_from(ev.members.len()).unwrap(),
                "{}/{} count vs members.len",
                m.test,
                m.label
            );
            let judged = ev
                .members
                .iter()
                .find(|x| x.key == ev.key)
                .expect("judged member in every.members");
            assert!(
                same_f64(judged.value, m.value),
                "{}/{}: member {} value {} != measurement value {}",
                m.test,
                m.label,
                ev.key,
                judged.value,
                m.value
            );
            let est_ok = match (judged.estimate, m.sampled.as_option()) {
                (Some(e), Some(s)) => same_f64(e, s.estimate),
                (None, None) => true,
                _ => false,
            };
            assert!(
                est_ok,
                "{}/{}: member {} estimate {:?} != sampled {:?}",
                m.test,
                m.label,
                ev.key,
                judged.estimate,
                m.sampled.as_option().map(|s| s.estimate)
            );
        }
    }
    let judged_key_of = |test: &str, label: &str| -> String {
        report
            .measurements
            .iter()
            .find(|m| m.test == test && m.label == label)
            .and_then(|m| m.every.as_option())
            .expect("every measurement")
            .key
            .clone()
    };
    assert_eq!(judged_key_of("test_missing_judged", "lin_missing"), "4");
    assert_eq!(judged_key_of("test_nonfinite", "lin_nonfinite"), "1");
    assert_eq!(judged_key_of("test_nonfinite", "all_nonfinite"), "2");
    assert_eq!(judged_key_of("test_nonfinite", "ends_nonfinite"), "1");

    // Build the view's `Check.extracted`: identical to evaluation's responses
    // except `missing_judged` drops element [4] so the view genuinely fails to
    // read the report's judged key [4] while keeping the report untouched.
    let mut view_responses = responses;
    for r in &mut view_responses.responses {
        if let Some(rest) = r.id.strip_prefix("missing_judged/0/m/") {
            let s: usize = rest.parse().expect("sample index");
            r.outcome = Some(probe_outcome(&pool, 2.0, 1.0, &sp0[s], &[]));
        }
    }
    let view_extracted_bytes = view_responses.encode_to_vec();
    let mut keys: Vec<(String, String)> = Vec::new();
    for m in &report.measurements {
        let pair = (m.test.clone(), m.label.clone());
        if !keys.contains(&pair) {
            keys.push(pair);
        }
    }
    for (test, label) in keys {
        let of: Vec<&Measurement> = report
            .measurements
            .iter()
            .filter(|m| m.test == test && m.label == label)
            .collect();
        let worst = of
            .iter()
            .min_by(|a, b| a.margin.total_cmp(&b.margin))
            .copied()
            .expect("worst")
            .clone();
        let failures = of.iter().filter(|m| !m.passed).count();
        report.expectations.push(ExpectationSummary {
            test,
            label,
            passed: failures == 0,
            evaluations: i32::try_from(of.len()).unwrap(),
            failures: i32::try_from(failures).unwrap(),
            worst: MessageField::some(worst),
            ..Default::default()
        });
    }

    let bench = read_bench(BENCH).expect("bench");
    let scenes: BTreeMap<_, _> = bench
        .fixtures
        .iter()
        .map(|fixture| {
            let resolved =
                fixture_scene(fixture, "test.bench", &package, None).expect("fixture draws");
            (fixture.name.clone(), resolved.scene)
        })
        .collect();
    // SAFETY: the fixture's own results' directories, which it made and nothing else writes while it reads them.
    let mut built = unsafe {
        view(Inputs {
            block: "amp",
            pdk_name: "test",
            bench: Text {
                path: "test.bench",
                text: BENCH,
            },
            spec: Text {
                path: "test.spec",
                text: FIXES_SPEC,
            },
            descriptors,
            parameters_type: PARAMETERS,
            requirements_type: REQUIREMENTS,
            types: vec![probe_type],
            circuit: package,
            parameters,
            requirements,
            pdk,
            scenes,
            schematic: Some(Check {
                reports: vec![report],
                extracted: view_extracted_bytes,
                pool: None,
                figures: Vec::new(),
                block_under_test: None,
            }),
            extracted: None,
            probe_group: "//amp:amp@test",
            block_scene: None,
            block_levels: None,
            unsimulated: Vec::new(),
            all_curves: false,
            saved_curves: false,
        })
    }
    .unwrap_or_else(|errors| panic!("fixes view: {}", errors.join("\n")));
    // Mark condition 1 of `spread/lin_spread` as budgeted so JS tests exercise
    // clicking a member whose samples were dropped by the size budget.
    if let Some(res) = built.schematic.as_option_mut()
        && let Some(smp) = res
            .samples
            .iter_mut()
            .find(|s| s.test == "spread" && s.label == "lin_spread" && s.condition == 1)
    {
        smp.members.clear();
        smp.members_budgeted = true;
    }
    built
}

fn main() -> ExitCode {
    let mut output: Option<PathBuf> = None;
    let mut fixes: Option<PathBuf> = None;
    let mut descriptors_path: Option<PathBuf> = None;
    for arg in std::env::args().skip(1) {
        if let Some(p) = arg.strip_prefix("--output=") {
            output = Some(PathBuf::from(p));
        } else if let Some(p) = arg.strip_prefix("--fixes=") {
            fixes = Some(PathBuf::from(p));
        } else if let Some(p) = arg.strip_prefix("--descriptors=") {
            descriptors_path = Some(PathBuf::from(p));
        }
    }
    let Some(output) = output else {
        eprintln!("samples_fixture: --output is required");
        return ExitCode::FAILURE;
    };
    let rendered = html::render(
        &build_view(),
        &html::Options {
            id: Some("ev".into()),
            ..Default::default()
        },
        true,
        "mismatch/dnl_3sigma",
    );
    if let Err(error) = std::fs::write(&output, rendered) {
        eprintln!("samples_fixture: {}: {error}", output.display());
        return ExitCode::FAILURE;
    }
    if let (Some(fixes), Some(descriptors_path)) = (fixes, descriptors_path) {
        let bytes = std::fs::read(&descriptors_path).expect("descriptors read");
        let descriptors = FileDescriptorSet::decode_from_slice(&bytes).expect("descriptors decode");
        let rendered_fixes = html::render(
            &build_fixes_view(descriptors),
            &html::Options {
                id: Some("fx".into()),
                ..Default::default()
            },
            true,
            "merged/lin_every",
        );
        if let Err(error) = std::fs::write(&fixes, rendered_fixes) {
            eprintln!("samples_fixture: {}: {error}", fixes.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
