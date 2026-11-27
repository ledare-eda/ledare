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
    Axis, Curve, CurveKind, FieldPlace, Figure, Marker, Panel, Reference, Side,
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
    doc = "The block as a follower.",
)

bench(
    measurements = {
        "gain": probe(
            follower,
            output = "out",
            source = "VIN",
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
    let build_spans = |entries: &[(&str, f64, f64)]| {
        let mut map = MapValue::new();
        for &(name, low, high) in entries {
            let mut span =
                DynamicMessage::new_by_name(pool.clone(), "ledare.bench_view_test.ProbeSpan")
                    .expect("ProbeSpan");
            let span_bytes = message(
                pool,
                "ledare.bench_view_test.ProbeSpan",
                vec![
                    ("low", quantity(pool, low, "V")),
                    ("high", quantity(pool, high, "V")),
                ],
            );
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
    })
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
/// curves (`collection="outputs"`), sliced `every(gain.linearity[1:])`, and a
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
                at_most(every(gain.linearity[1:]), q("0.05 1"), label = "dnl"),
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
            // `every(gain.linearity[1:])` picks the element of indices 1..=3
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
    ) = (
        flag("--descriptors="),
        flag("--keyed-and-sliced="),
        flag("--background-first="),
        flag("--missing-member="),
        flag("--two-collections="),
        flag("--partial-missing-member="),
        flag("--multi-missing-member="),
    )
    else {
        eprintln!(
            "tab_curve_fixtures: --descriptors, --keyed-and-sliced, --background-first, \
             --missing-member, --two-collections, --partial-missing-member and \
             --multi-missing-member are required"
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
    ];
    for (path, html) in outputs {
        if let Err(error) = std::fs::write(&path, html) {
            eprintln!("tab_curve_fixtures: {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
