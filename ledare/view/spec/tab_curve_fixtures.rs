// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes rendered spec-view HTML fixtures for `tab_curve_test.mjs` through the
//! real `bench_view` pipeline (`fill::view`, `figures::json`,
//! `results_html::json`, `html::render`) so the JavaScript tests exercise data
//! in the exact shape the Rust encoder produces, with report values and figure
//! markers derived from one result per call.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use bench_view::fill::{Inputs, view};
use bench_view::html::{Options, render};
use bench_view::proto;
use bench_view::results::Check;
use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::{
    DynamicMessage, MapKey, MapValue, ReflectMessageMut, Value as Field,
};
use circuit_rust_proto::ledare::{Module, Package, Port, module, port};
use figure_rust_proto::ledare::measurements::{
    Axis, Curve, CurveKind, FieldPlace, Figure, Marker, OpenRange, Panel, Reference, Side,
};
use measurement_rust_proto::ledare::{Condition, Every, Limit, Measurement, limit};
use pdk_rust_proto::ledare::{DeviceClass, Pdk};
use quantity_rust_proto::ledare::Quantity;
use spec_fixtures::load::Text;
use spec_fixtures::protocol::{Packed, Response, Responses, response::Outcome};
use spec_format::{FileDescriptorSet, MeasurementType, TypeRole, fixture_scene, read_bench};
use spec_report_rust_proto::ledare::spec_report::Netlist;
use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

const PARAMETERS: &str = "ledare.bench_view_test.TestParameters";
const REQUIREMENTS: &str = "ledare.bench_view_test.TestRequirements";

const BENCH: &str = r#"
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

bench(
    measurements = {
        "gain": probe(
            follower,
            output = net("out"),
            source = source("VIN"),
            start = q("1 kHz"),
            doc = "The gain at the output.",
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

fn message(pool: &Arc<DescriptorPool>, full_name: &str, fields: Vec<(&str, Field)>) -> Vec<u8> {
    let mut found = DynamicMessage::new_by_name(pool.clone(), full_name).expect("message");
    let descriptor = pool.message(found.message_index());
    for (name, value) in fields {
        let field = descriptor.field_by_name(name).expect("field");
        found.try_set(field, value).expect("value");
    }
    found.encode_to_vec()
}

fn quantity(pool: &Arc<DescriptorPool>, value: f64, unit: &str) -> Field {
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
    linearity: &[f64],
    outputs: &[(&str, f64, f64)],
    alt_outputs: &[(&str, f64, f64)],
) -> Outcome {
    let with_settling: Vec<(&str, f64, f64, &[f64])> = outputs
        .iter()
        .map(|&(n, lo, hi)| (n, lo, hi, &[][..]))
        .collect();
    let alt_with_settling: Vec<(&str, f64, f64, &[f64])> = alt_outputs
        .iter()
        .map(|&(n, lo, hi)| (n, lo, hi, &[][..]))
        .collect();
    probe_outcome_with_settling(pool, linearity, &with_settling, &alt_with_settling)
}

fn probe_outcome_with_settling(
    pool: &Arc<DescriptorPool>,
    linearity: &[f64],
    outputs: &[(&str, f64, f64, &[f64])],
    alt_outputs: &[(&str, f64, f64, &[f64])],
) -> Outcome {
    let mut fields = vec![
        ("gain", quantity(pool, 30.0, "V/V")),
        ("high", quantity(pool, 1.0, "V")),
    ];
    if !linearity.is_empty() {
        fields.push((
            "linearity",
            Field::List(linearity.iter().map(|v| quantity(pool, *v, "1")).collect()),
        ));
    }
    let build_spans = |entries: &[(&str, f64, f64, &[f64])]| {
        let mut map = MapValue::new();
        for &(name, low, high, settling) in entries {
            let mut span =
                DynamicMessage::new_by_name(pool.clone(), "ledare.bench_view_test.ProbeSpan")
                    .expect("ProbeSpan");
            let mut span_fields = vec![
                ("low", quantity(pool, low, "V")),
                ("high", quantity(pool, high, "V")),
            ];
            if !settling.is_empty() {
                span_fields.push((
                    "settling",
                    Field::List(settling.iter().map(|t| quantity(pool, *t, "s")).collect()),
                ));
            }
            let span_bytes = message(pool, "ledare.bench_view_test.ProbeSpan", span_fields);
            span.merge(&span_bytes).expect("span bytes");
            map.insert(MapKey::String(name.to_string()), Field::Message(span));
        }
        Field::Map(map)
    };
    if !outputs.is_empty() {
        fields.push(("outputs", build_spans(outputs)));
    }
    if !alt_outputs.is_empty() {
        fields.push(("alt_outputs", build_spans(alt_outputs)));
    }
    Outcome::Result(Box::new(Packed {
        type_name: "ledare.bench_view_test.ProbeResult".to_string(),
        payload: message(pool, "ledare.bench_view_test.ProbeResult", fields),
        ..Default::default()
    }))
}

fn circuit() -> Package {
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    };
    Package {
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
    }
}

fn pdk() -> Pdk {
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

fn build_view(
    descriptors: &FileDescriptorSet,
    pool: &Arc<DescriptorPool>,
    spec: &'static str,
    schematic: Option<Check>,
    extracted: Option<Check>,
) -> proto::BenchView {
    let parameters = message(
        pool,
        PARAMETERS,
        vec![("bias_current", quantity(pool, 20.0, "uA"))],
    );
    let requirements = message(
        pool,
        REQUIREMENTS,
        vec![
            ("load", quantity(pool, 1e-12, "F")),
            ("min_gain", quantity(pool, 30.0, "dB")),
            ("high_per_supply", Field::F64(0.9)),
        ],
    );
    let package = circuit();
    let bench = read_bench(BENCH).expect("bench");
    let scenes: BTreeMap<_, _> = bench
        .fixtures
        .iter()
        .map(|fixture| {
            let resolved = fixture_scene(fixture, "test.bench", &package, None)
                .unwrap_or_else(|errors| panic!("{} draws: {errors:?}", fixture.name));
            (fixture.name.clone(), resolved.scene)
        })
        .collect();
    let role = |field: &str, reference: &str| TypeRole {
        field: field.to_string(),
        reference: reference.to_string(),
        repeated: false,
    };
    let probe = MeasurementType {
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
    };
    // SAFETY: the fixture's own results' directories, which it made and nothing else writes while it reads them.
    unsafe {
        view(Inputs {
            block: "amp",
            pdk_name: "test",
            bench: Text {
                path: "test.bench",
                text: BENCH,
            },
            spec: Text {
                path: "test.spec",
                text: spec,
            },
            types: vec![probe],
            descriptors: descriptors.clone(),
            parameters_type: PARAMETERS,
            requirements_type: REQUIREMENTS,
            circuit: package,
            parameters,
            requirements,
            pdk: pdk(),
            scenes,
            schematic,
            extracted,
            probe_group: "//amp:amp@test",
            block_scene: None,
            block_levels: None,
            unsimulated: Vec::new(),
            all_curves: false,
            saved_curves: false,
        })
    }
    .unwrap_or_else(|errors| panic!("build_view: {}", errors.join("\n")))
}

fn measurement(
    corner: &str,
    label: &str,
    value: f64,
    unit: &str,
    kind: limit::Kind,
    margin: f64,
    every: Option<(i32, &str)>,
) -> Measurement {
    Measurement {
        test: "test_range".into(),
        label: label.into(),
        condition: MessageField::some(Condition {
            corner: corner.into(),
            temperature: MessageField::some(q(27.0, "degC")),
            vdd: MessageField::some(q(1.8, "V")),
            ..Default::default()
        }),
        value,
        unit: unit.into(),
        limit: MessageField::some(Limit {
            kind: Some(kind),
            ..Default::default()
        }),
        passed: margin >= 0.0,
        margin,
        no_relative_margin: true,
        quantity: true,
        every: match every {
            Some((count, key)) => MessageField::some(Every {
                count,
                key: key.into(),
                ..Default::default()
            }),
            None => MessageField::none(),
        },
        ..Default::default()
    }
}

fn summarize(netlist: Netlist, rows: Vec<Measurement>, labels: &[&str]) -> SpecReport {
    let summaries = labels
        .iter()
        .map(|&label| {
            let worst = rows
                .iter()
                .filter(|m| m.label == label)
                .min_by(|a, b| a.margin.total_cmp(&b.margin))
                .cloned()
                .expect("worst");
            let count = i32::try_from(rows.iter().filter(|m| m.label == label).count()).unwrap();
            ExpectationSummary {
                test: "test_range".into(),
                label: label.into(),
                passed: rows.iter().filter(|m| m.label == label).all(|m| m.passed),
                evaluations: count,
                worst: MessageField::some(worst),
                ..Default::default()
            }
        })
        .collect();
    SpecReport {
        block: "//test:amp".into(),
        pdk: "test".into(),
        module: "amp_0".into(),
        netlist: EnumValue::from(netlist),
        expectations: summaries,
        measurements: rows,
        ..Default::default()
    }
}

fn axis(label: &str, unit: &str) -> Axis {
    Axis {
        label: label.into(),
        unit: unit.into(),
        ..Default::default()
    }
}

fn drop_condition(results: &mut proto::Results, condition: u32) {
    let mut kept = Vec::new();
    for f in results.figures.drain(..) {
        if f.condition != condition {
            kept.push(f);
            continue;
        }
        if let Some(fig) = f.figure.as_option() {
            let fields: Vec<proto::PlacedField> = fig
                .fields
                .iter()
                .filter_map(|p| {
                    let panel = fig.panels.get(p.panel as usize)?;
                    let on = match p.axis.as_known() {
                        Some(Side::X) => panel.x.as_option()?,
                        Some(Side::Y) => panel.y.as_option()?,
                        _ => return None,
                    };
                    Some(proto::PlacedField {
                        field: p.field.clone(),
                        panel: p.panel,
                        axis: p.axis,
                        on: MessageField::some(on.clone()),
                        ..Default::default()
                    })
                })
                .collect();
            if !fields.is_empty() {
                results.dropped_figure_places.push(proto::CallFigurePlaces {
                    test: f.test,
                    condition: f.condition,
                    measure: f.measure,
                    fields,
                    ..Default::default()
                });
            }
        }
    }
    results.figures = kept;
}

/// Fixture 1: dotted map-of-messages (`outputs.low`, `outputs.high`), keyed
/// curves (`collection="outputs"`), sliced `worst(gain.linearity[1:])`, and a
/// budget-dropped condition 2 across both schematic and extracted stages.
/// Report values and figure markers come from one table of numbers per stage.
fn fixture_keyed_and_sliced(descriptors: &FileDescriptorSet, pool: &Arc<DescriptorPool>) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            conditions = corners("tt", "ss", "ff"),
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.outputs.low), q("0.6 V"), label = "compliance_{}"),
                at_least(each(gain.outputs.high), q("2.4 V"), label = "highest_{}"),
                at_most(worst(gain.linearity[1:]), q("0.05 1"), label = "dnl"),
            ],
        ),
    },
)
"#;
    struct CondData {
        corner: &'static str,
        outa: (f64, f64),
        outb: (f64, f64),
        linearity: [f64; 4],
    }
    let stage = |netlist: Netlist, conds: &[CondData; 3]| -> Check {
        let mut rows = Vec::new();
        let mut extracted_responses = Vec::new();
        let mut figure_responses = Vec::new();
        for (i, c) in conds.iter().enumerate() {
            let id = format!("range/{i}/gain/0");
            rows.push(measurement(
                c.corner,
                "compliance_outa",
                c.outa.0,
                "V",
                limit::Kind::AtMost(0.6),
                0.6 - c.outa.0,
                None,
            ));
            rows.push(measurement(
                c.corner,
                "compliance_outb",
                c.outb.0,
                "V",
                limit::Kind::AtMost(0.6),
                0.6 - c.outb.0,
                None,
            ));
            rows.push(measurement(
                c.corner,
                "highest_outa",
                c.outa.1,
                "V",
                limit::Kind::AtLeast(2.4),
                c.outa.1 - 2.4,
                None,
            ));
            rows.push(measurement(
                c.corner,
                "highest_outb",
                c.outb.1,
                "V",
                limit::Kind::AtLeast(2.4),
                c.outb.1 - 2.4,
                None,
            ));
            // `worst(gain.linearity[1:])` picks the element of indices 1..=3
            // with the largest value (least margin against at_most 0.05).
            let (worst_idx, &worst_val) = c.linearity[1..]
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .expect("slice");
            let whole_key = (worst_idx + 1).to_string();
            rows.push(measurement(
                c.corner,
                "dnl",
                worst_val,
                "1",
                limit::Kind::AtMost(0.05),
                0.05 - worst_val,
                Some((3, &whole_key)),
            ));
            extracted_responses.push(Response {
                id: id.clone(),
                outcome: Some(probe_outcome(
                    pool,
                    &c.linearity,
                    &[("outa", c.outa.0, c.outa.1), ("outb", c.outb.0, c.outb.1)],
                    &[],
                )),
                ..Default::default()
            });
            let fig = Figure {
                panels: vec![
                    Panel {
                        x: MessageField::some(axis("output voltage", "V")),
                        y: MessageField::some(axis("current / nominal", "A/A")),
                        curves: vec![
                            Curve {
                                name: "outa".into(),
                                x: vec![0.0, c.outa.0, 1.5, c.outa.1, 3.6],
                                y: vec![0.0, 0.975, 1.0, 1.025, 1.05],
                                collection: "outputs".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Curve {
                                name: "outb".into(),
                                x: vec![0.0, c.outb.0, 1.5, c.outb.1, 3.6],
                                y: vec![0.0, 0.975, 0.99, 1.025, 1.06],
                                collection: "outputs".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                        ],
                        markers: vec![
                            Marker {
                                x: c.outa.0,
                                y: 0.975,
                                label: "outa low".into(),
                                field: "outputs.low".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: c.outb.0,
                                y: 0.975,
                                label: "outb low".into(),
                                field: "outputs.low".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: c.outa.1,
                                y: 1.025,
                                label: "outa high".into(),
                                field: "outputs.high".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: c.outb.1,
                                y: 1.025,
                                label: "outb high".into(),
                                field: "outputs.high".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                        ],
                        references: vec![
                            Reference {
                                axis: EnumValue::from(Side::Y),
                                value: 0.975,
                                label: "1 − 2.5%".into(),
                                ..Default::default()
                            },
                            Reference {
                                axis: EnumValue::from(Side::Y),
                                value: 1.025,
                                label: "1 + 2.5%".into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                    Panel {
                        x: MessageField::some(axis("code", "1")),
                        y: MessageField::some(axis("|DNL|", "1")),
                        curves: vec![Curve {
                            name: "|DNL|".into(),
                            x: vec![1.0, 2.0, 3.0],
                            y: c.linearity[1..].to_vec(),
                            kind: EnumValue::from(CurveKind::POINTS),
                            ..Default::default()
                        }],
                        markers: (1..=3)
                            .map(|k| Marker {
                                x: k as f64,
                                y: c.linearity[k],
                                label: format!("code {k}"),
                                field: "linearity".into(),
                                key: Some(k.to_string()),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    },
                    Panel {
                        x: MessageField::some(axis("step", "1")),
                        y: MessageField::some(axis("code error", "1")),
                        curves: (0..c.linearity.len())
                            .map(|k| Curve {
                                name: format!("code {k}"),
                                x: vec![0.0, 1.0, 2.0],
                                y: vec![0.0, c.linearity[k], c.linearity[k] * 2.0],
                                collection: "linearity".into(),
                                key: Some(k.to_string()),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    },
                ],
                caption: "Outputs and |DNL| from code 1.".into(),
                fields: vec![
                    FieldPlace {
                        field: "outputs.low".into(),
                        panel: 0,
                        axis: EnumValue::from(Side::X),
                        ..Default::default()
                    },
                    FieldPlace {
                        field: "outputs.high".into(),
                        panel: 0,
                        axis: EnumValue::from(Side::X),
                        ..Default::default()
                    },
                    FieldPlace {
                        field: "linearity".into(),
                        panel: 1,
                        axis: EnumValue::from(Side::Y),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            figure_responses.push(Response {
                id,
                outcome: Some(Outcome::Figure(Box::new(fig))),
                ..Default::default()
            });
        }
        let report = summarize(
            netlist,
            rows,
            &[
                "compliance_outa",
                "compliance_outb",
                "highest_outa",
                "highest_outb",
                "dnl",
            ],
        );
        Check {
            reports: vec![report],
            extracted: Responses {
                responses: extracted_responses,
                ..Default::default()
            }
            .encode_to_vec(),
            pool: None,
            figures: vec![
                Responses {
                    responses: figure_responses,
                    ..Default::default()
                }
                .encode_to_vec(),
            ],
            block_under_test: None,
        }
    };
    let before = stage(
        Netlist::SCHEMATIC,
        &[
            CondData {
                corner: "tt",
                outa: (0.25, 3.10),
                outb: (0.28, 3.05),
                linearity: [0.0, 0.005, 0.002, 0.003],
            },
            CondData {
                corner: "ss",
                outa: (0.26, 3.08),
                outb: (0.29, 3.02),
                linearity: [0.0, 0.002, 0.004, 0.003],
            },
            CondData {
                corner: "ff",
                outa: (0.24, 3.12),
                outb: (0.27, 3.06),
                linearity: [0.0, 0.001, 0.003, 0.002],
            },
        ],
    );
    let after = stage(
        Netlist::EXTRACTED,
        &[
            CondData {
                corner: "tt",
                outa: (0.27, 3.06),
                outb: (0.30, 3.01),
                linearity: [0.0, 0.003, 0.007, 0.004],
            },
            CondData {
                corner: "ss",
                outa: (0.28, 3.04),
                outb: (0.31, 2.98),
                linearity: [0.0, 0.004, 0.004, 0.006],
            },
            CondData {
                corner: "ff",
                outa: (0.26, 3.08),
                outb: (0.29, 3.03),
                linearity: [0.0, 0.002, 0.005, 0.003],
            },
        ],
    );
    let mut built = build_view(descriptors, pool, SPEC, Some(before), Some(after));
    drop_condition(built.schematic.as_option_mut().expect("s"), 2);
    drop_condition(built.extracted.as_option_mut().expect("x"), 2);
    render(&built, &Options::default(), true, "results")
}

/// Fixture 2: an unkeyed background curve stands first in a keyed panel,
/// before keyed `outa` and `outb` curves.
fn fixture_background_first(descriptors: &FileDescriptorSet, pool: &Arc<DescriptorPool>) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.outputs.low), q("0.6 V"), label = "compliance_{}"),
            ],
        ),
    },
)
"#;
    let rows = vec![
        measurement(
            "tt",
            "compliance_outa",
            0.25,
            "V",
            limit::Kind::AtMost(0.6),
            0.35,
            None,
        ),
        measurement(
            "tt",
            "compliance_outb",
            0.28,
            "V",
            limit::Kind::AtMost(0.6),
            0.32,
            None,
        ),
    ];
    let fig = Figure {
        panels: vec![Panel {
            x: MessageField::some(axis("output voltage", "V")),
            y: MessageField::some(axis("current / nominal", "A/A")),
            curves: vec![
                Curve {
                    name: "background".into(),
                    x: vec![0.0, 1.0, 2.0],
                    y: vec![0.5, 0.5, 0.5],
                    ..Default::default()
                },
                Curve {
                    name: "outa".into(),
                    x: vec![0.0, 1.0, 2.0],
                    y: vec![0.8, 1.0, 1.01],
                    collection: "outputs".into(),
                    key: Some("outa".into()),
                    ..Default::default()
                },
                Curve {
                    name: "outb".into(),
                    x: vec![0.0, 1.0, 2.0],
                    y: vec![0.7, 0.9, 0.92],
                    collection: "outputs".into(),
                    key: Some("outb".into()),
                    ..Default::default()
                },
            ],
            markers: vec![
                Marker {
                    x: 0.25,
                    y: 0.85,
                    label: "outa low".into(),
                    field: "outputs.low".into(),
                    key: Some("outa".into()),
                    ..Default::default()
                },
                Marker {
                    x: 0.28,
                    y: 0.756,
                    label: "outb low".into(),
                    field: "outputs.low".into(),
                    key: Some("outb".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        caption: "Background curve before keyed outputs.".into(),
        fields: vec![FieldPlace {
            field: "outputs.low".into(),
            panel: 0,
            axis: EnumValue::from(Side::X),
            ..Default::default()
        }],
        ..Default::default()
    };
    let check = Check {
        reports: vec![summarize(
            Netlist::SCHEMATIC,
            rows,
            &["compliance_outa", "compliance_outb"],
        )],
        extracted: Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(probe_outcome(
                    pool,
                    &[],
                    &[("outa", 0.25, 3.1), ("outb", 0.28, 3.05)],
                    &[],
                )),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
        pool: None,
        figures: vec![
            Responses {
                responses: vec![Response {
                    id: "range/0/gain/0".into(),
                    outcome: Some(Outcome::Figure(Box::new(fig))),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        ],
        block_under_test: None,
    };
    let built = build_view(descriptors, pool, SPEC, Some(check), None);
    render(&built, &Options::default(), true, "results")
}

/// Fixture 3: `outa`'s curve is absent from the keyed panel while `outa`'s
/// marker and `outb`'s curve remain.
fn fixture_missing_member(descriptors: &FileDescriptorSet, pool: &Arc<DescriptorPool>) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.outputs.low), q("0.6 V"), label = "compliance_{}"),
            ],
        ),
    },
)
"#;
    let rows = vec![
        measurement(
            "tt",
            "compliance_outa",
            0.25,
            "V",
            limit::Kind::AtMost(0.6),
            0.35,
            None,
        ),
        measurement(
            "tt",
            "compliance_outb",
            0.28,
            "V",
            limit::Kind::AtMost(0.6),
            0.32,
            None,
        ),
    ];
    let fig = Figure {
        panels: vec![Panel {
            x: MessageField::some(axis("output voltage", "V")),
            y: MessageField::some(axis("current / nominal", "A/A")),
            curves: vec![Curve {
                name: "outb".into(),
                x: vec![0.0, 1.0, 2.0],
                y: vec![0.7, 0.9, 0.92],
                collection: "outputs".into(),
                key: Some("outb".into()),
                ..Default::default()
            }],
            markers: vec![
                Marker {
                    x: 0.25,
                    y: 0.975,
                    label: "outa low".into(),
                    field: "outputs.low".into(),
                    key: Some("outa".into()),
                    ..Default::default()
                },
                Marker {
                    x: 0.28,
                    y: 0.756,
                    label: "outb low".into(),
                    field: "outputs.low".into(),
                    key: Some("outb".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        caption: "Only outb has a curve on this panel.".into(),
        fields: vec![FieldPlace {
            field: "outputs.low".into(),
            panel: 0,
            axis: EnumValue::from(Side::X),
            ..Default::default()
        }],
        ..Default::default()
    };
    let check = Check {
        reports: vec![summarize(
            Netlist::SCHEMATIC,
            rows,
            &["compliance_outa", "compliance_outb"],
        )],
        extracted: Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(probe_outcome(
                    pool,
                    &[],
                    &[("outa", 0.25, 3.1), ("outb", 0.28, 3.05)],
                    &[],
                )),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
        pool: None,
        figures: vec![
            Responses {
                responses: vec![Response {
                    id: "range/0/gain/0".into(),
                    outcome: Some(Outcome::Figure(Box::new(fig))),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        ],
        block_under_test: None,
    };
    let built = build_view(descriptors, pool, SPEC, Some(check), None);
    render(&built, &Options::default(), true, "results")
}

/// Fixture 4: two collections (`outputs` and `alt_outputs`) whose members share
/// the key `outa`, shown both on separate panels (0 and 1) and together on one
/// panel (2).
fn fixture_two_collections(descriptors: &FileDescriptorSet, pool: &Arc<DescriptorPool>) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.outputs.low), q("0.6 V"), label = "compliance_{}"),
                at_most(each(gain.alt_outputs.low), q("0.6 V"), label = "alt_{}"),
            ],
        ),
    },
)
"#;
    let rows = vec![
        measurement(
            "tt",
            "compliance_outa",
            0.25,
            "V",
            limit::Kind::AtMost(0.6),
            0.35,
            None,
        ),
        measurement(
            "tt",
            "compliance_outb",
            0.28,
            "V",
            limit::Kind::AtMost(0.6),
            0.32,
            None,
        ),
        measurement(
            "tt",
            "alt_outa",
            0.40,
            "V",
            limit::Kind::AtMost(0.6),
            0.20,
            None,
        ),
        measurement(
            "tt",
            "alt_outb",
            0.45,
            "V",
            limit::Kind::AtMost(0.6),
            0.15,
            None,
        ),
    ];
    let curve = |name: &str, y: f64, collection: &str, key: &str| Curve {
        name: name.into(),
        x: vec![0.0, 1.0, 2.0],
        y: vec![y, y, y],
        collection: collection.into(),
        key: Some(key.into()),
        ..Default::default()
    };
    let fig = Figure {
        panels: vec![
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("outputs ratio", "A/A")),
                curves: vec![
                    curve("outputs outa", 1.0, "outputs", "outa"),
                    curve("outputs outb", 0.9, "outputs", "outb"),
                ],
                markers: vec![
                    Marker {
                        x: 0.25,
                        y: 1.0,
                        label: "outputs outa".into(),
                        field: "outputs.low".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Marker {
                        x: 0.28,
                        y: 0.9,
                        label: "outputs outb".into(),
                        field: "outputs.low".into(),
                        key: Some("outb".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("alt ratio", "A/A")),
                curves: vec![
                    curve("alt outa", 0.6, "alt_outputs", "outa"),
                    curve("alt outb", 0.5, "alt_outputs", "outb"),
                ],
                markers: vec![
                    Marker {
                        x: 0.40,
                        y: 0.6,
                        label: "alt outa".into(),
                        field: "alt_outputs.low".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Marker {
                        x: 0.45,
                        y: 0.5,
                        label: "alt outb".into(),
                        field: "alt_outputs.low".into(),
                        key: Some("outb".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("both collections", "A/A")),
                curves: vec![
                    curve("shared outputs outa", 1.0, "outputs", "outa"),
                    curve("shared outputs outb", 0.9, "outputs", "outb"),
                    curve("shared alt outa", 0.6, "alt_outputs", "outa"),
                    curve("shared alt outb", 0.5, "alt_outputs", "outb"),
                ],
                ..Default::default()
            },
        ],
        caption: "Two collections sharing key outa.".into(),
        fields: vec![
            FieldPlace {
                field: "outputs.low".into(),
                panel: 0,
                axis: EnumValue::from(Side::X),
                ..Default::default()
            },
            FieldPlace {
                field: "alt_outputs.low".into(),
                panel: 1,
                axis: EnumValue::from(Side::X),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let check = Check {
        reports: vec![summarize(
            Netlist::SCHEMATIC,
            rows,
            &["compliance_outa", "compliance_outb", "alt_outa", "alt_outb"],
        )],
        extracted: Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(probe_outcome(
                    pool,
                    &[],
                    &[("outa", 0.25, 3.1), ("outb", 0.28, 3.05)],
                    &[("outa", 0.40, 2.8), ("outb", 0.45, 2.75)],
                )),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
        pool: None,
        figures: vec![
            Responses {
                responses: vec![Response {
                    id: "range/0/gain/0".into(),
                    outcome: Some(Outcome::Figure(Box::new(fig))),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        ],
        block_under_test: None,
    };
    let built = build_view(descriptors, pool, SPEC, Some(check), None);
    render(&built, &Options::default(), true, "results")
}

/// Fixture 5: two keyed panels over `outputs`, where panel 0 has `outa` and
/// `outb`, panel 1 ("output current") has `outb` alone, and neither has `outc`.
fn fixture_partial_missing_member(
    descriptors: &FileDescriptorSet,
    pool: &Arc<DescriptorPool>,
) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.outputs.low), q("0.6 V"), label = "compliance_{}"),
            ],
        ),
    },
)
"#;
    let rows = vec![
        measurement(
            "tt",
            "compliance_outa",
            0.25,
            "V",
            limit::Kind::AtMost(0.6),
            0.35,
            None,
        ),
        measurement(
            "tt",
            "compliance_outb",
            0.28,
            "V",
            limit::Kind::AtMost(0.6),
            0.32,
            None,
        ),
        measurement(
            "tt",
            "compliance_outc",
            0.31,
            "V",
            limit::Kind::AtMost(0.6),
            0.29,
            None,
        ),
    ];
    let fig = Figure {
        panels: vec![
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("current / nominal", "A/A")),
                curves: vec![
                    Curve {
                        name: "outa".into(),
                        x: vec![0.0, 1.0, 2.0],
                        y: vec![0.8, 1.0, 1.01],
                        collection: "outputs".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Curve {
                        name: "outb".into(),
                        x: vec![0.0, 1.0, 2.0],
                        y: vec![0.7, 0.9, 0.92],
                        collection: "outputs".into(),
                        key: Some("outb".into()),
                        ..Default::default()
                    },
                ],
                markers: vec![
                    Marker {
                        x: 0.25,
                        y: 0.85,
                        label: "outa low".into(),
                        field: "outputs.low".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Marker {
                        x: 0.28,
                        y: 0.756,
                        label: "outb low".into(),
                        field: "outputs.low".into(),
                        key: Some("outb".into()),
                        ..Default::default()
                    },
                    Marker {
                        x: 0.31,
                        y: 0.8,
                        label: "outc low".into(),
                        field: "outputs.low".into(),
                        key: Some("outc".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("output current", "A")),
                curves: vec![Curve {
                    name: "outb".into(),
                    x: vec![0.0, 1.0, 2.0],
                    y: vec![80e-6, 100e-6, 110e-6],
                    collection: "outputs".into(),
                    key: Some("outb".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        caption: "Two keyed panels; output current lacks outa, both lack outc.".into(),
        fields: vec![FieldPlace {
            field: "outputs.low".into(),
            panel: 0,
            axis: EnumValue::from(Side::X),
            ..Default::default()
        }],
        ..Default::default()
    };
    let check = Check {
        reports: vec![summarize(
            Netlist::SCHEMATIC,
            rows,
            &["compliance_outa", "compliance_outb", "compliance_outc"],
        )],
        extracted: Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(probe_outcome(
                    pool,
                    &[],
                    &[
                        ("outa", 0.25, 3.1),
                        ("outb", 0.28, 3.05),
                        ("outc", 0.31, 3.0),
                    ],
                    &[],
                )),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
        pool: None,
        figures: vec![
            Responses {
                responses: vec![Response {
                    id: "range/0/gain/0".into(),
                    outcome: Some(Outcome::Figure(Box::new(fig))),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        ],
        block_under_test: None,
    };
    let built = build_view(descriptors, pool, SPEC, Some(check), None);
    render(&built, &Options::default(), true, "results")
}

/// Fixture 6: three keyed panels over `outputs`, where panel 0 has `outa` and
/// `outb`, while panels 1 ("output current") and 2 ("output power") have `outb`
/// alone.
fn fixture_multi_missing_member(
    descriptors: &FileDescriptorSet,
    pool: &Arc<DescriptorPool>,
) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.outputs.low), q("0.6 V"), label = "compliance_{}"),
            ],
        ),
    },
)
"#;
    let rows = vec![
        measurement(
            "tt",
            "compliance_outa",
            0.25,
            "V",
            limit::Kind::AtMost(0.6),
            0.35,
            None,
        ),
        measurement(
            "tt",
            "compliance_outb",
            0.28,
            "V",
            limit::Kind::AtMost(0.6),
            0.32,
            None,
        ),
    ];
    let fig = Figure {
        panels: vec![
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("current / nominal", "A/A")),
                curves: vec![
                    Curve {
                        name: "outa".into(),
                        x: vec![0.0, 1.0, 2.0],
                        y: vec![0.8, 1.0, 1.01],
                        collection: "outputs".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Curve {
                        name: "outb".into(),
                        x: vec![0.0, 1.0, 2.0],
                        y: vec![0.7, 0.9, 0.92],
                        collection: "outputs".into(),
                        key: Some("outb".into()),
                        ..Default::default()
                    },
                ],
                markers: vec![
                    Marker {
                        x: 0.25,
                        y: 0.85,
                        label: "outa low".into(),
                        field: "outputs.low".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Marker {
                        x: 0.28,
                        y: 0.756,
                        label: "outb low".into(),
                        field: "outputs.low".into(),
                        key: Some("outb".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("output current", "A")),
                curves: vec![Curve {
                    name: "outb".into(),
                    x: vec![0.0, 1.0, 2.0],
                    y: vec![80e-6, 100e-6, 110e-6],
                    collection: "outputs".into(),
                    key: Some("outb".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("output power", "W")),
                curves: vec![Curve {
                    name: "outb".into(),
                    x: vec![0.0, 1.0, 2.0],
                    y: vec![1e-4, 2e-4, 3e-4],
                    collection: "outputs".into(),
                    key: Some("outb".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        caption: "Three keyed panels; two lack outa.".into(),
        fields: vec![FieldPlace {
            field: "outputs.low".into(),
            panel: 0,
            axis: EnumValue::from(Side::X),
            ..Default::default()
        }],
        ..Default::default()
    };
    let check = Check {
        reports: vec![summarize(
            Netlist::SCHEMATIC,
            rows,
            &["compliance_outa", "compliance_outb"],
        )],
        extracted: Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(probe_outcome(
                    pool,
                    &[],
                    &[("outa", 0.25, 3.1), ("outb", 0.28, 3.05)],
                    &[],
                )),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
        pool: None,
        figures: vec![
            Responses {
                responses: vec![Response {
                    id: "range/0/gain/0".into(),
                    outcome: Some(Outcome::Figure(Box::new(fig))),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        ],
        block_under_test: None,
    };
    let built = build_view(descriptors, pool, SPEC, Some(check), None);
    render(&built, &Options::default(), true, "results")
}

/// Fixture 7: shared-stride curves with dropped marker-pinned samples across
/// two conditions and both stages (schematic and extracted): panel 0 carries
/// keyed linear compliance curves on one shared 120-point grid, panel 1 carries
/// a logarithmic Bode-like curve on one shared 120-point log grid, and panel 2
/// carries a discrete point series.
fn fixture_stride_pins(descriptors: &FileDescriptorSet, pool: &Arc<DescriptorPool>) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            conditions = corners("tt", "ss"),
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.outputs.low), q("0.6 V"), label = "compliance_{}"),
            ],
        ),
    },
)
"#;
    let lin_x: Vec<f64> = (0..401).map(|i| f64::from(i) * 3.6 / 400.0).collect();
    let log_x: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    // Smooth compliance curve `y(v) = 1 - 0.8 * exp(-v / tau)` stays within 1%
    // of the 120-point stride everywhere while bending ~0.17% off the stride
    // chord between kept 20 (0.18 V) and 24 (0.216 V).
    let compliance_curve = |tau: f64| -> Vec<f64> {
        lin_x
            .iter()
            .map(|&v| 1.0 - 0.8 * (-v / tau).exp())
            .collect()
    };
    let bode_curve = |fc: f64| -> Vec<f64> {
        log_x
            .iter()
            .map(|&f| 40.0 - 20.0 * (1.0 + (f / fc).powi(2)).sqrt().log10())
            .collect()
    };
    let crossing = |xs: &[f64], ys: &[f64], target: f64, is_log: bool| -> f64 {
        for i in 0..xs.len() - 1 {
            let (ya, yb) = (ys[i], ys[i + 1]);
            if (ya <= target && target <= yb) || (yb <= target && target <= ya) {
                let t = (target - ya) / (yb - ya);
                return if is_log {
                    10f64.powf(xs[i].log10() + t * (xs[i + 1].log10() - xs[i].log10()))
                } else {
                    xs[i] + t * (xs[i + 1] - xs[i])
                };
            }
        }
        panic!("target {target} not crossed");
    };
    let stage = |netlist: Netlist, configs: &[(&str, f64, f64, f64); 2]| -> Check {
        let mut rows = Vec::new();
        let mut extracted_responses = Vec::new();
        let mut figure_responses = Vec::new();
        for (i, &(corner, tau_a, tau_b, fc)) in configs.iter().enumerate() {
            let ya = compliance_curve(tau_a);
            let yb = compliance_curve(tau_b);
            let low_a = crossing(&lin_x, &ya, 0.78, false);
            let low_b = crossing(&lin_x, &yb, 0.78, false);
            let bode = bode_curve(fc);
            let ugf = crossing(&log_x, &bode, 0.0, true);
            let id = format!("range/{i}/gain/0");
            rows.push(measurement(
                corner,
                "compliance_outa",
                low_a,
                "V",
                limit::Kind::AtMost(0.6),
                0.6 - low_a,
                None,
            ));
            rows.push(measurement(
                corner,
                "compliance_outb",
                low_b,
                "V",
                limit::Kind::AtMost(0.6),
                0.6 - low_b,
                None,
            ));
            extracted_responses.push(Response {
                id: id.clone(),
                outcome: Some(probe_outcome(
                    pool,
                    &[0.01, 0.02, 0.015],
                    &[("outa", low_a, 3.0), ("outb", low_b, 3.0)],
                    &[],
                )),
                ..Default::default()
            });
            let fig = Figure {
                panels: vec![
                    Panel {
                        x: MessageField::some(axis("output voltage", "V")),
                        y: MessageField::some(axis("current / nominal", "A/A")),
                        curves: vec![
                            Curve {
                                name: "outa".into(),
                                x: lin_x.clone(),
                                y: ya,
                                collection: "outputs".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Curve {
                                name: "outb".into(),
                                x: lin_x.clone(),
                                y: yb,
                                collection: "outputs".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                        ],
                        markers: vec![
                            Marker {
                                x: low_a,
                                y: 0.78,
                                label: "outa low".into(),
                                field: "outputs.low".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: low_b,
                                y: 0.78,
                                label: "outb low".into(),
                                field: "outputs.low".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                    Panel {
                        x: MessageField::some(Axis {
                            label: "frequency".into(),
                            unit: "Hz".into(),
                            log: true,
                            ..Default::default()
                        }),
                        y: MessageField::some(axis("gain", "dB")),
                        curves: vec![Curve {
                            name: "gain".into(),
                            x: log_x.clone(),
                            y: bode,
                            ..Default::default()
                        }],
                        markers: vec![Marker {
                            x: ugf,
                            y: 0.0,
                            label: "unity".into(),
                            field: "gain".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    Panel {
                        x: MessageField::some(axis("code", "1")),
                        y: MessageField::some(axis("|DNL|", "1")),
                        curves: vec![Curve {
                            name: "|DNL|".into(),
                            x: vec![1.0, 2.0, 3.0],
                            y: vec![0.01, 0.02, 0.015],
                            kind: EnumValue::from(CurveKind::POINTS),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                caption: "Compliance on a shared stride, Bode gain, and discrete points.".into(),
                fields: vec![FieldPlace {
                    field: "outputs.low".into(),
                    panel: 0,
                    axis: EnumValue::from(Side::X),
                    ..Default::default()
                }],
                ..Default::default()
            };
            figure_responses.push(Response {
                id,
                outcome: Some(Outcome::Figure(Box::new(fig))),
                ..Default::default()
            });
        }
        Check {
            reports: vec![summarize(
                netlist,
                rows,
                &["compliance_outa", "compliance_outb"],
            )],
            extracted: Responses {
                responses: extracted_responses,
                ..Default::default()
            }
            .encode_to_vec(),
            pool: None,
            figures: vec![
                Responses {
                    responses: figure_responses,
                    ..Default::default()
                }
                .encode_to_vec(),
            ],
            block_under_test: None,
        }
    };
    let before = stage(
        Netlist::SCHEMATIC,
        &[("tt", 0.15, 0.16, 1.35e4), ("ss", 0.17, 0.18, 1.15e4)],
    );
    let after = stage(
        Netlist::EXTRACTED,
        &[("tt", 0.155, 0.165, 1.25e4), ("ss", 0.175, 0.185, 1.05e4)],
    );
    let built = build_view(descriptors, pool, SPEC, Some(before), Some(after));
    render(&built, &Options::default(), true, "results")
}

/// Fixture 8: real Rust-encoded curves covering every supported encoding shape
/// for `data_test.mjs`: ascending linear (unkeyed, keyed, constant, no-marker),
/// descending linear, logarithmic x, 12-decade logarithmic y, high-offset
/// float64 x (Cases 2A and 2B), logarithmic-y non-positive gap (Finding 1),
/// curve-end marker (Finding 4), and discrete points (unkeyed and empty key).
fn fixture_data_extras(descriptors: &FileDescriptorSet, pool: &Arc<DescriptorPool>) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.outputs.low), q("0.6 V"), label = "compliance_{}"),
            ],
        ),
    },
)
"#;
    let lin_x: Vec<f64> = (0..401).map(|i| f64::from(i) * 3.6 / 400.0).collect();
    let lin_y_a: Vec<f64> = lin_x
        .iter()
        .map(|&v| 1.0 - 0.8 * (-v / 0.15).exp())
        .collect();
    let lin_y_b: Vec<f64> = lin_x
        .iter()
        .map(|&v| 1.0 - 0.8 * (-v / 0.18).exp())
        .collect();
    let desc_x: Vec<f64> = lin_x.iter().rev().copied().collect();
    let desc_y: Vec<f64> = lin_y_a.iter().rev().copied().collect();
    let log_x: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let log_y_bode: Vec<f64> = log_x
        .iter()
        .map(|&f| 40.0 - 20.0 * (1.0 + (f / 1.35e4).powi(2)).sqrt().log10())
        .collect();
    let idx_x: Vec<f64> = (0..401).map(f64::from).collect();
    // 12-decade log-y sweep: linear in log10(y) so stride error in log10(y) is 0.
    let decade_y: Vec<f64> = (0..401)
        .map(|i| 10f64.powf(-12.0 + 12.0 * f64::from(i) / 400.0))
        .collect();
    // High-offset sweeps (Cases 2A and 2B).
    let off_x_a: Vec<f64> = (0..401).map(|i| 1e6 + 0.1 * f64::from(i)).collect();
    let off_y_a: Vec<f64> = (0..401).map(|i| 1e8 + 1e-6 * f64::from(i)).collect();
    let off_x_b: Vec<f64> = (0..401).map(|i| 1e6 + 0.02 * f64::from(i)).collect();
    let off_y_b = vec![7.0; 401];
    // Log-y gap case (Finding 1).
    let mut gap_y = vec![2e-5; 401];
    gap_y[199] = -1e-6;
    gap_y[200] = -1e-6;
    gap_y[201] = 1e-6;
    gap_y[202] = -1e-6;
    // Curve-end marker where f64 end rounds down in f32 (Finding 4).
    let end_x_val = 3.2999999999999736_f64;
    let end_x: Vec<f64> = (0..401)
        .map(|i| {
            if i == 400 {
                end_x_val
            } else {
                f64::from(i) * end_x_val / 400.0
            }
        })
        .collect();
    let end_y: Vec<f64> = end_x.iter().map(|&v| 0.95 + 0.025 * v).collect();

    let mk_a_x = 0.35 * lin_x[21] + 0.65 * lin_x[22];
    let mk_a_y = 0.35 * lin_y_a[21] + 0.65 * lin_y_a[22];
    let mk_b_x = 0.4 * lin_x[30] + 0.6 * lin_x[31];
    let mk_b_y = 0.4 * lin_y_b[30] + 0.6 * lin_y_b[31];
    let mk_unkeyed_x = 0.5 * (lin_x[188] + lin_x[189]);
    let mk_unkeyed_y = 0.5 * (lin_y_a[188] + lin_y_a[189]);
    let mk_desc_x = 0.35 * desc_x[21] + 0.65 * desc_x[22];
    let mk_desc_y = 0.35 * desc_y[21] + 0.65 * desc_y[22];
    let mk_log_x = 10f64.powf(0.4 * log_x[79].log10() + 0.6 * log_x[80].log10());
    let mk_log_y = 0.4 * log_y_bode[79] + 0.6 * log_y_bode[80];
    let mk_dec_x = 198.5_f64;
    let mk_dec_y = 10f64.powf(0.5 * (decade_y[198].log10() + decade_y[199].log10()));

    let rows = vec![
        measurement(
            "tt",
            "compliance_outa",
            mk_a_x,
            "V",
            limit::Kind::AtMost(0.6),
            0.6 - mk_a_x,
            None,
        ),
        measurement(
            "tt",
            "compliance_outb",
            mk_b_x,
            "V",
            limit::Kind::AtMost(0.6),
            0.6 - mk_b_x,
            None,
        ),
    ];
    let fig = Figure {
        panels: vec![
            // Panel 0: ascending linear with unkeyed, keyed (outa, outb),
            // constant, and a mix of keyed + unkeyed markers.
            Panel {
                x: MessageField::some(axis("input", "V")),
                y: MessageField::some(axis("output", "A/A")),
                curves: vec![
                    Curve {
                        name: "plain".into(),
                        x: lin_x.clone(),
                        y: lin_y_a.clone(),
                        ..Default::default()
                    },
                    Curve {
                        name: "outa".into(),
                        x: lin_x.clone(),
                        y: lin_y_a,
                        collection: "outputs".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Curve {
                        name: "outb".into(),
                        x: lin_x.clone(),
                        y: lin_y_b,
                        collection: "outputs".into(),
                        key: Some("outb".into()),
                        ..Default::default()
                    },
                    Curve {
                        name: "flat".into(),
                        x: lin_x.clone(),
                        y: vec![0.75; 401],
                        ..Default::default()
                    },
                ],
                markers: vec![
                    Marker {
                        x: mk_a_x,
                        y: mk_a_y,
                        label: "outa low".into(),
                        field: "outputs.low".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Marker {
                        x: mk_b_x,
                        y: mk_b_y,
                        label: "outb low".into(),
                        field: "outputs.low".into(),
                        key: Some("outb".into()),
                        ..Default::default()
                    },
                    Marker {
                        x: mk_unkeyed_x,
                        y: mk_unkeyed_y,
                        label: "mid".into(),
                        field: "gain".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            // Panel 1: descending linear with dropped + kept pins.
            Panel {
                x: MessageField::some(axis("input", "V")),
                y: MessageField::some(axis("output", "A/A")),
                curves: vec![Curve {
                    name: "desc".into(),
                    x: desc_x,
                    y: desc_y,
                    ..Default::default()
                }],
                markers: vec![Marker {
                    x: mk_desc_x,
                    y: mk_desc_y,
                    label: "desc".into(),
                    field: "gain".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // Panel 2: logarithmic x axis.
            Panel {
                x: MessageField::some(Axis {
                    label: "frequency".into(),
                    unit: "Hz".into(),
                    log: true,
                    ..Default::default()
                }),
                y: MessageField::some(axis("gain", "dB")),
                curves: vec![Curve {
                    name: "bode".into(),
                    x: log_x,
                    y: log_y_bode,
                    ..Default::default()
                }],
                markers: vec![Marker {
                    x: mk_log_x,
                    y: mk_log_y,
                    label: "bode".into(),
                    field: "gain".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // Panel 3: 12-decade logarithmic y axis with marker between kept 198
            // and dropped 199 (Finding 3).
            Panel {
                x: MessageField::some(axis("index", "1")),
                y: MessageField::some(Axis {
                    label: "density".into(),
                    unit: "V/sqrt(Hz)".into(),
                    log: true,
                    ..Default::default()
                }),
                curves: vec![Curve {
                    name: "decades".into(),
                    x: idx_x.clone(),
                    y: decade_y,
                    ..Default::default()
                }],
                markers: vec![Marker {
                    x: mk_dec_x,
                    y: mk_dec_y,
                    label: "dec".into(),
                    field: "gain".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // Panel 4: high-offset sweep Case 2A.
            Panel {
                x: MessageField::some(axis("x", "1")),
                y: MessageField::some(axis("y", "1")),
                curves: vec![Curve {
                    name: "case2a".into(),
                    x: off_x_a,
                    y: off_y_a,
                    ..Default::default()
                }],
                markers: vec![Marker {
                    x: 1_000_019.95,
                    y: 1e8 + 199.5e-6,
                    label: "2a".into(),
                    field: "gain".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // Panel 5: high-offset constant sweep Case 2B.
            Panel {
                x: MessageField::some(axis("x", "1")),
                y: MessageField::some(axis("y", "1")),
                curves: vec![Curve {
                    name: "case2b".into(),
                    x: off_x_b,
                    y: off_y_b,
                    ..Default::default()
                }],
                markers: vec![Marker {
                    x: 1e6 + 0.02 * 22.0,
                    y: 7.0,
                    label: "2b".into(),
                    field: "gain".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // Panel 6: log-y non-positive gap (Finding 1).
            Panel {
                x: MessageField::some(axis("index", "1")),
                y: MessageField::some(Axis {
                    label: "density".into(),
                    unit: "V/sqrt(Hz)".into(),
                    log: true,
                    ..Default::default()
                }),
                curves: vec![Curve {
                    name: "log_gap".into(),
                    x: idx_x,
                    y: gap_y,
                    ..Default::default()
                }],
                markers: vec![Marker {
                    x: 201.0,
                    y: 1e-6,
                    label: "isolated".into(),
                    field: "gain".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // Panel 7: marker at exact curve end where f32 rounds down (Finding 4).
            Panel {
                x: MessageField::some(axis("output voltage", "V")),
                y: MessageField::some(axis("current / nominal", "A/A")),
                curves: vec![Curve {
                    name: "end_curve".into(),
                    x: end_x,
                    y: end_y.clone(),
                    ..Default::default()
                }],
                markers: vec![Marker {
                    x: end_x_val,
                    y: end_y[400],
                    label: "end".into(),
                    field: "gain".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // Panel 8: markerless shared-stride curve and discrete points
            // (unkeyed and keyed with empty key).
            Panel {
                x: MessageField::some(axis("code", "1")),
                y: MessageField::some(axis("value", "1")),
                curves: vec![
                    Curve {
                        name: "nomarker".into(),
                        x: lin_x,
                        y: vec![0.5; 401],
                        ..Default::default()
                    },
                    Curve {
                        name: "codes".into(),
                        x: vec![0.0, 1.0, 2.0],
                        y: vec![0.0, 0.5, 1.0],
                        kind: EnumValue::from(CurveKind::POINTS),
                        ..Default::default()
                    },
                    Curve {
                        name: "empty".into(),
                        x: vec![0.0, 1.0, 2.0],
                        y: vec![0.5, 0.5, 0.5],
                        kind: EnumValue::from(CurveKind::POINTS),
                        collection: "outputs".into(),
                        key: Some(String::new()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            // Panel 9: sub-f32 sweep x[i] = 1e6 + 0.02*i with markers at
            // dropped samples 1 and 399 (unmarked endpoints 0 and 400 stay).
            Panel {
                x: MessageField::some(axis("x", "1")),
                y: MessageField::some(axis("y", "1")),
                curves: vec![Curve {
                    name: "fine_ends".into(),
                    x: (0..401).map(|i| 1e6 + 0.02 * f64::from(i)).collect(),
                    y: (0..401).map(f64::from).collect(),
                    ..Default::default()
                }],
                markers: vec![
                    Marker {
                        x: 1e6 + 0.02,
                        y: 1.0,
                        label: "m1".into(),
                        field: "gain".into(),
                        ..Default::default()
                    },
                    Marker {
                        x: 1e6 + 0.02 * 399.0,
                        y: 399.0,
                        label: "m399".into(),
                        field: "gain".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            // Panel 10: descending sub-f32 sweep x[i] = 1e6 + 0.00001*(400 - i)
            // where all 120 grid points round to 1e6; marker between 21 and 22.
            Panel {
                x: MessageField::some(axis("x", "1")),
                y: MessageField::some(axis("y", "1")),
                curves: vec![Curve {
                    name: "fine_desc".into(),
                    x: (0..401)
                        .map(|i| 1e6 + 0.00001 * f64::from(400 - i))
                        .collect(),
                    y: (0..401).map(f64::from).collect(),
                    ..Default::default()
                }],
                markers: vec![Marker {
                    x: 1e6 + 0.00001 * 378.5,
                    y: 21.5,
                    label: "mid".into(),
                    field: "gain".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            // Panel 11: log-x sweep with early positive samples underflowing to
            // 0 in float32 (including 7.08e-46 at sample 17).
            Panel {
                x: MessageField::some(Axis {
                    label: "x".into(),
                    unit: "1".into(),
                    log: true,
                    ..Default::default()
                }),
                y: MessageField::some(axis("y", "1")),
                curves: vec![Curve {
                    name: "log_underflow".into(),
                    x: (0..201)
                        .map(|i| 10f64.powf(-46.0 + 0.05 * f64::from(i)))
                        .collect(),
                    y: (0..201).map(f64::from).collect(),
                    ..Default::default()
                }],
                markers: vec![
                    Marker {
                        x: 10f64.powf(-46.0 + 0.05 * 15.5),
                        y: 15.5,
                        label: "underflow".into(),
                        field: "gain".into(),
                        ..Default::default()
                    },
                    Marker {
                        x: 10f64.powf(-46.0 + 0.05 * 17.0),
                        y: 17.0,
                        label: "at17".into(),
                        field: "gain".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            // Panel 12: 10-decade noise spectrum (`1e-13..1e-3`) and reviewer's
            // `[1e-13, 2e-13, 1e-3]` case on a log-y axis (`ql`/`qdl`).
            Panel {
                x: MessageField::some(Axis {
                    label: "frequency".into(),
                    unit: "Hz".into(),
                    log: true,
                    ..Default::default()
                }),
                y: MessageField::some(Axis {
                    label: "density".into(),
                    unit: "V/sqrt(Hz)".into(),
                    log: true,
                    ..Default::default()
                }),
                curves: vec![
                    Curve {
                        name: "noise_10dec".into(),
                        x: (0..100)
                            .map(|i| 10f64.powf(f64::from(i) * 8.0 / 99.0))
                            .collect(),
                        y: (0..100)
                            .map(|i| {
                                if i == 50 {
                                    0.0
                                } else {
                                    10f64.powf(-3.0 - 10.0 * f64::from(i) / 99.0)
                                }
                            })
                            .collect(),
                        ..Default::default()
                    },
                    Curve {
                        name: "noise_three".into(),
                        x: vec![1.0, 10.0, 100.0],
                        y: vec![1e-13, 2e-13, 1e-3],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        caption: "Real Rust-encoded curve decoding cases.".into(),
        fields: vec![FieldPlace {
            field: "outputs.low".into(),
            panel: 0,
            axis: EnumValue::from(Side::X),
            ..Default::default()
        }],
        ..Default::default()
    };
    let check = Check {
        reports: vec![summarize(
            Netlist::SCHEMATIC,
            rows,
            &["compliance_outa", "compliance_outb"],
        )],
        extracted: Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(probe_outcome(
                    pool,
                    &[],
                    &[("outa", mk_a_x, 3.0), ("outb", mk_b_x, 3.0)],
                    &[],
                )),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
        pool: None,
        figures: vec![
            Responses {
                responses: vec![Response {
                    id: "range/0/gain/0".into(),
                    outcome: Some(Outcome::Figure(Box::new(fig))),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        ],
        block_under_test: None,
    };
    let built = build_view(descriptors, pool, SPEC, Some(check), None);
    render(&built, &Options::default(), true, "results")
}

/// Fixture 9: bare indexed members (`gain.linearity[0]`), bare map-keyed
/// members (`gain.outputs["outa"].low`), `each({...})` over map-key-then-index
/// (`outputs["outa"].settling[1]`), mixed-place and mixed-expression
/// `each({...})` dicts, an unwrapped unmeasured `each({...})` placeholder, and
/// non-resolving expressions (`abs(...)`, negative index).
fn fixture_indexed_members(descriptors: &FileDescriptorSet, pool: &Arc<DescriptorPool>) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            conditions = corners("tt", "ss"),
            measures = [gain := bench().gain],
            expect = [
                at_most(gain.linearity[0], q("0.05 1"), label = "code0_error"),
                at_most(gain.outputs["outa"].low, q("0.6 V"), label = "outa_low"),
                at_most(
                    each({
                        "outa": gain.outputs["outa"].settling[1],
                        "outb": gain.outputs["outb"].settling[1],
                    }),
                    q("80 ns"),
                    label = "settling_fine_{}",
                ),
                at_most(
                    each({
                        "a": gain.outputs["outa"].settling[0],
                        "b": gain.outputs["outb"].settling[1],
                    }),
                    q("50 ns"),
                    label = "mixed_places_{}",
                ),
                at_most(
                    each({
                        "ok": gain.outputs["outa"].settling[0],
                        "expr": abs(gain.outputs["outb"].settling[0]),
                    }),
                    q("40 ns"),
                    label = "partial_expr_{}",
                ),
                at_most(
                    each({
                        "a": gain.outputs["outa"].settling[0],
                        "b": gain.outputs["outb"].settling[1],
                    }),
                    q("45 ns"),
                    label = "unmeasured_{}",
                ),
                at_most(abs(gain.linearity[0]), q("0.05 1"), label = "abs_code0"),
                at_most(gain.linearity[-1], q("0.05 1"), label = "last_code"),
            ],
        ),
    },
)
"#;
    struct Cond {
        corner: &'static str,
        linearity: [f64; 3],
        outa_low: f64,
        outb_low: f64,
        outa_settle: [f64; 2],
        outb_settle: [f64; 2],
    }
    let stage = |netlist: Netlist, conds: &[Cond; 2]| -> Check {
        let mut rows = Vec::new();
        let mut extracted_responses = Vec::new();
        let mut figure_responses = Vec::new();
        for (i, c) in conds.iter().enumerate() {
            let id = format!("range/{i}/gain/0");
            rows.push(measurement(
                c.corner,
                "code0_error",
                c.linearity[0],
                "1",
                limit::Kind::AtMost(0.05),
                0.05 - c.linearity[0],
                None,
            ));
            rows.push(measurement(
                c.corner,
                "outa_low",
                c.outa_low,
                "V",
                limit::Kind::AtMost(0.6),
                0.6 - c.outa_low,
                None,
            ));
            rows.push(measurement(
                c.corner,
                "settling_fine_outa",
                c.outa_settle[1],
                "s",
                limit::Kind::AtMost(80e-9),
                80e-9 - c.outa_settle[1],
                None,
            ));
            rows.push(measurement(
                c.corner,
                "settling_fine_outb",
                c.outb_settle[1],
                "s",
                limit::Kind::AtMost(80e-9),
                80e-9 - c.outb_settle[1],
                None,
            ));
            rows.push(measurement(
                c.corner,
                "mixed_places_a",
                c.outa_settle[0],
                "s",
                limit::Kind::AtMost(50e-9),
                50e-9 - c.outa_settle[0],
                None,
            ));
            rows.push(measurement(
                c.corner,
                "mixed_places_b",
                c.outb_settle[1],
                "s",
                limit::Kind::AtMost(50e-9),
                50e-9 - c.outb_settle[1],
                None,
            ));
            rows.push(measurement(
                c.corner,
                "partial_expr_ok",
                c.outa_settle[0],
                "s",
                limit::Kind::AtMost(40e-9),
                40e-9 - c.outa_settle[0],
                None,
            ));
            rows.push(measurement(
                c.corner,
                "partial_expr_expr",
                c.outb_settle[0],
                "s",
                limit::Kind::AtMost(40e-9),
                40e-9 - c.outb_settle[0],
                None,
            ));
            rows.push(measurement(
                c.corner,
                "abs_code0",
                c.linearity[0],
                "1",
                limit::Kind::AtMost(0.05),
                0.05 - c.linearity[0],
                None,
            ));
            rows.push(measurement(
                c.corner,
                "last_code",
                c.linearity[2],
                "1",
                limit::Kind::AtMost(0.05),
                0.05 - c.linearity[2],
                None,
            ));
            extracted_responses.push(Response {
                id: id.clone(),
                outcome: Some(probe_outcome_with_settling(
                    pool,
                    &c.linearity,
                    &[
                        ("outa", c.outa_low, 3.0, &c.outa_settle),
                        ("outb", c.outb_low, 3.0, &c.outb_settle),
                    ],
                    &[],
                )),
                ..Default::default()
            });
            let fig = Figure {
                panels: vec![
                    Panel {
                        x: MessageField::some(axis("time", "ns")),
                        y: MessageField::some(axis("output voltage", "V")),
                        curves: vec![
                            Curve {
                                name: "outa".into(),
                                x: vec![0.0, 50.0, 100.0],
                                y: vec![c.outa_low, 1.0, 1.0],
                                collection: "outputs".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Curve {
                                name: "outb".into(),
                                x: vec![0.0, 50.0, 100.0],
                                y: vec![c.outb_low, 0.8, 0.8],
                                collection: "outputs".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                        ],
                        markers: vec![
                            Marker {
                                x: c.outa_settle[0] * 1e9,
                                y: 1.0,
                                label: "outa 1%".into(),
                                field: "outputs.settling[0]".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: c.outb_settle[0] * 1e9,
                                y: 0.8,
                                label: "outb 1%".into(),
                                field: "outputs.settling[0]".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: c.outa_settle[1] * 1e9,
                                y: 1.0,
                                label: "outa 0.2%".into(),
                                field: "outputs.settling[1]".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: c.outb_settle[1] * 1e9,
                                y: 0.8,
                                label: "outb 0.2%".into(),
                                field: "outputs.settling[1]".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: 0.0,
                                y: c.outa_low,
                                label: "outa low".into(),
                                field: "outputs.low".into(),
                                key: Some("outa".into()),
                                ..Default::default()
                            },
                            Marker {
                                x: 0.0,
                                y: c.outb_low,
                                label: "outb low".into(),
                                field: "outputs.low".into(),
                                key: Some("outb".into()),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                    Panel {
                        x: MessageField::some(axis("code", "1")),
                        y: MessageField::some(axis("|error|", "1")),
                        curves: vec![Curve {
                            name: "|error|".into(),
                            x: vec![0.0, 1.0, 2.0],
                            y: c.linearity.to_vec(),
                            kind: EnumValue::from(CurveKind::POINTS),
                            ..Default::default()
                        }],
                        markers: (0..3)
                            .map(|k| Marker {
                                x: k as f64,
                                y: c.linearity[k],
                                label: format!("code {k}"),
                                field: "linearity".into(),
                                key: Some(k.to_string()),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    },
                    Panel {
                        x: MessageField::some(axis("step", "1")),
                        y: MessageField::some(axis("code trace", "1")),
                        curves: (0..3)
                            .map(|k| Curve {
                                name: format!("code {k}"),
                                x: vec![0.0, 1.0, 2.0],
                                y: vec![0.0, c.linearity[k], c.linearity[k] * 2.0],
                                collection: "linearity".into(),
                                key: Some(k.to_string()),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    },
                ],
                caption: "Step settling and code errors.".into(),
                fields: vec![
                    FieldPlace {
                        field: "outputs.settling[0]".into(),
                        panel: 0,
                        axis: EnumValue::from(Side::X),
                        ..Default::default()
                    },
                    FieldPlace {
                        field: "outputs.settling[1]".into(),
                        panel: 0,
                        axis: EnumValue::from(Side::X),
                        ..Default::default()
                    },
                    FieldPlace {
                        field: "outputs.low".into(),
                        panel: 0,
                        axis: EnumValue::from(Side::Y),
                        ..Default::default()
                    },
                    FieldPlace {
                        field: "linearity".into(),
                        panel: 1,
                        axis: EnumValue::from(Side::Y),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            figure_responses.push(Response {
                id,
                outcome: Some(Outcome::Figure(Box::new(fig))),
                ..Default::default()
            });
        }
        let report = summarize(
            netlist,
            rows,
            &[
                "code0_error",
                "outa_low",
                "settling_fine_outa",
                "settling_fine_outb",
                "mixed_places_a",
                "mixed_places_b",
                "partial_expr_ok",
                "partial_expr_expr",
                "abs_code0",
                "last_code",
            ],
        );
        Check {
            reports: vec![report],
            extracted: Responses {
                responses: extracted_responses,
                ..Default::default()
            }
            .encode_to_vec(),
            pool: None,
            figures: vec![
                Responses {
                    responses: figure_responses,
                    ..Default::default()
                }
                .encode_to_vec(),
            ],
            block_under_test: None,
        }
    };
    let before = stage(
        Netlist::SCHEMATIC,
        &[
            Cond {
                corner: "tt",
                linearity: [0.012, 0.020, 0.008],
                outa_low: 0.25,
                outb_low: 0.30,
                outa_settle: [15e-9, 32e-9],
                outb_settle: [18e-9, 45e-9],
            },
            Cond {
                corner: "ss",
                linearity: [0.014, 0.022, 0.009],
                outa_low: 0.27,
                outb_low: 0.32,
                outa_settle: [17e-9, 36e-9],
                outb_settle: [20e-9, 49e-9],
            },
        ],
    );
    let after = stage(
        Netlist::EXTRACTED,
        &[
            Cond {
                corner: "tt",
                linearity: [0.015, 0.025, 0.010],
                outa_low: 0.28,
                outb_low: 0.33,
                outa_settle: [16e-9, 35e-9],
                outb_settle: [19e-9, 48e-9],
            },
            Cond {
                corner: "ss",
                linearity: [0.018, 0.028, 0.011],
                outa_low: 0.30,
                outb_low: 0.35,
                outa_settle: [18e-9, 39e-9],
                outb_settle: [22e-9, 52e-9],
            },
        ],
    );
    let built = build_view(descriptors, pool, SPEC, Some(before), Some(after));
    render(&built, &Options::default(), true, "results")
}

/// Fixture 10: a 2-panel `shared_x` figure with per-condition opening x and y
/// ranges, an off-panel own limit on the shared x axis, and a multi-collection
/// curve (`outputs` + `alt_outputs`) shared between two expectation lines.
fn fixture_open_range(descriptors: &FileDescriptorSet, pool: &Arc<DescriptorPool>) -> String {
    const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "range": test(
            conditions = corners("tt", "ss"),
            measures = [gain := bench().gain],
            expect = [
                at_least(gain.high, q("5 mV"), label = "output"),
                at_most(each(gain.outputs.settling[0]), q("500 ns"), label = "settle_{}"),
                at_most(each(gain.outputs.low), q("0.6 V"), label = "out_low_{}"),
                at_least(each(gain.alt_outputs.high), q("2.4 V"), label = "alt_high_{}"),
            ],
        ),
    },
)
"#;
    struct Cond {
        corner: &'static str,
        reading: f64,
        open_x: (f64, f64),
        open_y: (f64, f64),
        settle_a: f64,
        settle_b: f64,
    }
    let conds = [
        Cond {
            corner: "tt",
            reading: 0.011,
            open_x: (0.0, 5.0),
            open_y: (-0.02, 0.03),
            settle_a: 2.0,
            settle_b: 3.0,
        },
        Cond {
            corner: "ss",
            reading: 0.016,
            open_x: (0.0, 8.0),
            open_y: (-0.025, 0.04),
            settle_a: 3.5,
            settle_b: 4.5,
        },
    ];
    let mut rows = Vec::new();
    let mut extracted_responses = Vec::new();
    let mut figure_responses = Vec::new();
    for (i, c) in conds.iter().enumerate() {
        let id = format!("range/{i}/gain/0");
        rows.push(measurement(
            c.corner,
            "output",
            c.reading,
            "V",
            limit::Kind::AtLeast(0.005),
            c.reading - 0.005,
            None,
        ));
        rows.push(measurement(
            c.corner,
            "settle_outa",
            c.settle_a,
            "ns",
            limit::Kind::AtMost(500.0),
            500.0 - c.settle_a,
            None,
        ));
        rows.push(measurement(
            c.corner,
            "settle_outb",
            c.settle_b,
            "ns",
            limit::Kind::AtMost(500.0),
            500.0 - c.settle_b,
            None,
        ));
        rows.push(measurement(
            c.corner,
            "out_low_outa",
            0.25,
            "V",
            limit::Kind::AtMost(0.6),
            0.35,
            None,
        ));
        rows.push(measurement(
            c.corner,
            "out_low_outb",
            0.30,
            "V",
            limit::Kind::AtMost(0.6),
            0.30,
            None,
        ));
        rows.push(measurement(
            c.corner,
            "alt_high_outa",
            3.0,
            "V",
            limit::Kind::AtLeast(2.4),
            0.6,
            None,
        ));
        rows.push(measurement(
            c.corner,
            "alt_high_outb",
            2.9,
            "V",
            limit::Kind::AtLeast(2.4),
            0.5,
            None,
        ));
        extracted_responses.push(Response {
            id: id.clone(),
            outcome: Some(probe_outcome_with_settling(
                pool,
                &[],
                &[
                    ("outa", 0.25, 3.0, &[c.settle_a * 1e-9]),
                    ("outb", 0.30, 2.9, &[c.settle_b * 1e-9]),
                ],
                &[("outa", 0.25, 3.0, &[]), ("outb", 0.30, 2.9, &[])],
            )),
            ..Default::default()
        });
        // Waveform dense in [0, 10] ns and continuing to 600 ns; dips to -0.93 V
        // at t = 1 ns then settles to `c.reading`.
        let mut t = Vec::with_capacity(260);
        let mut vout = Vec::with_capacity(260);
        let mut va = Vec::with_capacity(260);
        let mut vb = Vec::with_capacity(260);
        for j in 0..=160 {
            let x = f64::from(j) * 10.0 / 160.0;
            t.push(x);
            vout.push(if x < 1.0 {
                -0.93 * x
            } else {
                c.reading + (-0.93 - c.reading) * (-(x - 1.0) / 0.2).exp()
            });
            va.push(0.25 + 2.75 * (1.0 - (-x / 2.0).exp()));
            vb.push(0.30 + 2.60 * (1.0 - (-x / 3.0).exp()));
        }
        for j in 1..=100 {
            let x = 10.0 + f64::from(j) * 590.0 / 100.0;
            t.push(x);
            vout.push(c.reading);
            va.push(3.0);
            vb.push(2.9);
        }
        let fig = Figure {
            shared_x: true,
            open_x: MessageField::some(OpenRange {
                low: c.open_x.0,
                high: c.open_x.1,
                ..Default::default()
            }),
            panels: vec![
                Panel {
                    x: MessageField::some(axis("time", "ns")),
                    y: MessageField::some(axis("output", "V")),
                    open_y: MessageField::some(OpenRange {
                        low: c.open_y.0,
                        high: c.open_y.1,
                        ..Default::default()
                    }),
                    curves: vec![Curve {
                        name: "output".into(),
                        x: t.clone(),
                        y: vout,
                        ..Default::default()
                    }],
                    markers: vec![
                        Marker {
                            x: c.settle_a,
                            y: c.reading,
                            label: "outa".into(),
                            field: "outputs.settling[0]".into(),
                            key: Some("outa".into()),
                            ..Default::default()
                        },
                        Marker {
                            x: c.settle_b,
                            y: c.reading,
                            label: "outb".into(),
                            field: "outputs.settling[0]".into(),
                            key: Some("outb".into()),
                            ..Default::default()
                        },
                        Marker {
                            x: 3.0,
                            y: c.reading,
                            label: "reading".into(),
                            field: "high".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                Panel {
                    x: MessageField::some(axis("time", "ns")),
                    y: MessageField::some(axis("node voltage", "V")),
                    curves: vec![
                        Curve {
                            name: "outa".into(),
                            x: t.clone(),
                            y: va,
                            collection: "outputs".into(),
                            more_collections: vec!["alt_outputs".into()],
                            key: Some("outa".into()),
                            ..Default::default()
                        },
                        Curve {
                            name: "outb".into(),
                            x: t,
                            y: vb,
                            collection: "outputs".into(),
                            more_collections: vec!["alt_outputs".into()],
                            key: Some("outb".into()),
                            ..Default::default()
                        },
                    ],
                    markers: vec![
                        Marker {
                            x: 0.0,
                            y: 0.25,
                            label: "low".into(),
                            field: "outputs.low".into(),
                            key: Some("outa".into()),
                            ..Default::default()
                        },
                        Marker {
                            x: 0.0,
                            y: 0.30,
                            label: "low".into(),
                            field: "outputs.low".into(),
                            key: Some("outb".into()),
                            ..Default::default()
                        },
                        Marker {
                            x: 4.5,
                            y: 3.0,
                            label: "high".into(),
                            field: "alt_outputs.high".into(),
                            key: Some("outa".into()),
                            ..Default::default()
                        },
                        Marker {
                            x: 4.5,
                            y: 2.9,
                            label: "high".into(),
                            field: "alt_outputs.high".into(),
                            key: Some("outb".into()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ],
            caption: "Output settling and node voltages.".into(),
            fields: vec![
                FieldPlace {
                    field: "high".into(),
                    panel: 0,
                    axis: EnumValue::from(Side::Y),
                    ..Default::default()
                },
                FieldPlace {
                    field: "outputs.settling[0]".into(),
                    panel: 0,
                    axis: EnumValue::from(Side::X),
                    ..Default::default()
                },
                FieldPlace {
                    field: "outputs.low".into(),
                    panel: 1,
                    axis: EnumValue::from(Side::Y),
                    ..Default::default()
                },
                FieldPlace {
                    field: "alt_outputs.high".into(),
                    panel: 1,
                    axis: EnumValue::from(Side::Y),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        figure_responses.push(Response {
            id,
            outcome: Some(Outcome::Figure(Box::new(fig))),
            ..Default::default()
        });
    }
    let report = summarize(
        Netlist::SCHEMATIC,
        rows,
        &[
            "output",
            "settle_outa",
            "settle_outb",
            "out_low_outa",
            "out_low_outb",
            "alt_high_outa",
            "alt_high_outb",
        ],
    );
    let check = Check {
        reports: vec![report],
        extracted: Responses {
            responses: extracted_responses,
            ..Default::default()
        }
        .encode_to_vec(),
        pool: None,
        figures: vec![
            Responses {
                responses: figure_responses,
                ..Default::default()
            }
            .encode_to_vec(),
        ],
        block_under_test: None,
    };
    let built = build_view(descriptors, pool, SPEC, Some(check), None);
    render(&built, &Options::default(), true, "results")
}

fn main() -> ExitCode {
    let flag = |name: &str| {
        std::env::args()
            .skip(1)
            .find_map(|a| a.strip_prefix(name).map(str::to_owned))
    };
    let (
        Some(desc_path),
        Some(keyed_and_sliced),
        Some(background_first),
        Some(missing_member),
        Some(two_collections),
        Some(partial_missing_member),
        Some(multi_missing_member),
        Some(stride_pins),
        Some(data_extras),
        Some(indexed_members),
        Some(open_range),
    ) = (
        flag("--descriptors="),
        flag("--keyed-and-sliced="),
        flag("--background-first="),
        flag("--missing-member="),
        flag("--two-collections="),
        flag("--partial-missing-member="),
        flag("--multi-missing-member="),
        flag("--stride-pins="),
        flag("--data-extras="),
        flag("--indexed-members="),
        flag("--open-range="),
    )
    else {
        eprintln!(
            "tab_curve_fixtures: --descriptors, --keyed-and-sliced, --background-first, \
             --missing-member, --two-collections, --partial-missing-member, \
             --multi-missing-member, --stride-pins, --data-extras, --indexed-members and \
             --open-range are required"
        );
        return ExitCode::FAILURE;
    };
    let raw = match std::fs::read(&desc_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("tab_curve_fixtures: {desc_path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let descriptors =
        FileDescriptorSet::decode_from_slice(&raw).expect("bench_view_test descriptors");
    let pool = Arc::new(DescriptorPool::new(descriptors.clone()).expect("descriptor pool"));
    let outputs = [
        (
            PathBuf::from(keyed_and_sliced),
            fixture_keyed_and_sliced(&descriptors, &pool),
        ),
        (
            PathBuf::from(background_first),
            fixture_background_first(&descriptors, &pool),
        ),
        (
            PathBuf::from(missing_member),
            fixture_missing_member(&descriptors, &pool),
        ),
        (
            PathBuf::from(two_collections),
            fixture_two_collections(&descriptors, &pool),
        ),
        (
            PathBuf::from(partial_missing_member),
            fixture_partial_missing_member(&descriptors, &pool),
        ),
        (
            PathBuf::from(multi_missing_member),
            fixture_multi_missing_member(&descriptors, &pool),
        ),
        (
            PathBuf::from(stride_pins),
            fixture_stride_pins(&descriptors, &pool),
        ),
        (
            PathBuf::from(data_extras),
            fixture_data_extras(&descriptors, &pool),
        ),
        (
            PathBuf::from(indexed_members),
            fixture_indexed_members(&descriptors, &pool),
        ),
        (
            PathBuf::from(open_range),
            fixture_open_range(&descriptors, &pool),
        ),
    ];
    for (path, html) in outputs {
        if let Err(error) = std::fs::write(&path, html) {
            eprintln!("tab_curve_fixtures: {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
