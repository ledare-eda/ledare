// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Generates fixture HTML pages (`fixture_page.html`, `fixture_fragment.html`,
//! `fixture_plain.html`) exercising every UI section and Alpine branch of
//! `parameters_view` for the jsdom interactive test suite.

use std::process::ExitCode;

use parameters_view::enrich::Enrichment;
use parameters_view::html::Options;
use parameters_view_rust_proto::ledare::view::parameters::{
    ChildBlockValue, EdgePinEntry, EdgePinsValue, FieldDiff, FieldOrigin, FieldView, LengthValue,
    LifetimeValue, MatchLevelValue, MessageView, MosfetSizeValue, NestedMessageValue,
    NoMatchedEnclosuresEntry, NoMatchedEnclosuresListValue, OriginKind, ParametersViewData,
    Polarity, QuantityValue, RatioValue, RawTextproto, ScalarValue, SingleCutsEntry,
    SingleCutsListValue, field_view, scalar_value,
};

fn build_rich_variant_fixture() -> ParametersViewData {
    let mut params = MessageView {
        full_name: "fixture.FixtureParameters".into(),
        short_name: "FixtureParameters".into(),
        proto_file: "fixture/fixture.proto".into(),
        doc: "Fixture block parameters covering every Ledare built-in type.".into(),
        fields: Vec::new(),
        ..Default::default()
    };

    // 1. MosfetSize rows (NMOS + PMOS)
    params.fields.push(FieldView {
        name: "input".into(),
        number: 1,
        type_name: "ledare.MosfetSize".into(),
        required: true,
        doc: "The NMOS input pair, M1 and M2.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/pdkA.txtpb".into(),
            ..Default::default()
        })
        .into(),
        raw_text: "input { w { um: 2 } l { um: 0.3 } multiplier: 8 }".into(),
        value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
            w_nm: 2000,
            l_nm: 300,
            fingers: 1,
            fingers_default: true,
            multiplier: 8,
            multiplier_default: false,
            polarity: Polarity::POLARITY_NMOS.into(),
            parts: vec!["M1".into(), "M2".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "tail".into(),
        number: 2,
        type_name: "ledare.MosfetSize".into(),
        required: true,
        doc: "The clocked tail transistor, M0.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/pdkA.txtpb".into(),
            ..Default::default()
        })
        .into(),
        raw_text: "tail { w { um: 8 } l { um: 0.16 } fingers: 4 }".into(),
        value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
            w_nm: 8000,
            l_nm: 160,
            fingers: 4,
            fingers_default: false,
            multiplier: 1,
            multiplier_default: true,
            polarity: Polarity::POLARITY_NMOS.into(),
            parts: vec!["M0".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "latch_p".into(),
        number: 3,
        type_name: "ledare.MosfetSize".into(),
        required: true,
        doc: "Cross-coupled PMOS pair, M5 and M6.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/pdkA.txtpb".into(),
            ..Default::default()
        })
        .into(),
        raw_text: "latch_p { w { um: 1 } l { um: 0.15 } }".into(),
        value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
            w_nm: 1000,
            l_nm: 150,
            fingers: 1,
            fingers_default: true,
            multiplier: 1,
            multiplier_default: true,
            polarity: Polarity::POLARITY_PMOS.into(),
            parts: vec!["M5".into(), "M6".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });

    // 2. Options: Ratio, enum (changed), MatchGroup.Level, bool, nested message
    params.fields.push(FieldView {
        name: "output_dummy_switches".into(),
        number: 4,
        type_name: "ledare.Ratio".into(),
        required: true,
        doc: "Dummy switches MD7 and MD8 ratio.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/pdkA.txtpb".into(),
            ..Default::default()
        })
        .into(),
        raw_text: "output_dummy_switches { numerator: 1 denominator: 2 }".into(),
        value: Some(field_view::Value::Ratio(Box::new(RatioValue {
            numerator: 1,
            denominator: 2,
            parts: vec!["MD7".into(), "MD8".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "output_crossing".into(),
        number: 5,
        type_name: "OutputCrossing (enum)".into(),
        default_text: "THREE_LEVELS".into(),
        doc: "How outputs cross the axis above the PMOS row.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_VARIANT_BUILD.into(),
            badge: "variant".into(),
            location: "variant BUILD.bazel".into(),
            ..Default::default()
        })
        .into(),
        diff: Some(FieldDiff {
            old_summary: "THREE_LEVELS (default)".into(),
            new_summary: "FOUR_TRACKS".into(),
            ..Default::default()
        })
        .into(),
        raw_text: "output_crossing: FOUR_TRACKS".into(),
        value: Some(field_view::Value::Scalar(Box::new(ScalarValue {
            kind: scalar_value::Kind::SCALAR_ENUM.into(),
            display: "FOUR_TRACKS".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "input_matching".into(),
        number: 6,
        type_name: "ledare.MatchGroup.Level".into(),
        required: true,
        doc: "How tightly the input pair must match.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/pdkA.txtpb".into(),
            ..Default::default()
        })
        .into(),
        raw_text: "input_matching: PRECISE".into(),
        value: Some(field_view::Value::MatchLevel(Box::new(MatchLevelValue {
            level: "PRECISE".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "well_tap_between_rows".into(),
        number: 7,
        type_name: "bool".into(),
        variant_api: true,
        is_set: false,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_DEFAULT.into(),
            badge: "default".into(),
            location: "proto default".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::Scalar(Box::new(ScalarValue {
            kind: scalar_value::Kind::SCALAR_BOOL.into(),
            display: "false".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "nested_ratios".into(),
        number: 8,
        type_name: "fixture.NestedRatios".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/pdkA.txtpb".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::NestedMessage(Box::new(
            NestedMessageValue {
                message: Some(MessageView {
                    short_name: "NestedRatios".into(),
                    fields: vec![FieldView {
                        name: "precharge".into(),
                        number: 1,
                        type_name: "ledare.Ratio".into(),
                        is_set: true,
                        is_active: true,
                        raw_text: "precharge { numerator: 2 denominator: 1 }".into(),
                        value: Some(field_view::Value::Ratio(Box::new(RatioValue {
                            numerator: 2,
                            denominator: 1,
                            parts: Vec::new(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });

    // 3. EdgePin + SingleCuts (16 vias to test Show all toggle) + NoMatchedEnclosures
    params.fields.push(FieldView {
        name: "pins".into(),
        number: 9,
        type_name: "repeated ledare.EdgePin".into(),
        repeated: true,
        doc: "Stated input pin positions along the bottom edge.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/pdkA.txtpb".into(),
            ..Default::default()
        })
        .into(),
        raw_text: "pins { port: \"inp\" at { nm: -650 } } pins { port: \"inn\" at { nm: 650 } }"
            .into(),
        value: Some(field_view::Value::EdgePins(Box::new(EdgePinsValue {
            pins: vec![
                EdgePinEntry {
                    port: "inp".into(),
                    at_nm: -650,
                    given_in_nm: true,
                    edge: "bottom".into(),
                    ..Default::default()
                },
                EdgePinEntry {
                    port: "inn".into(),
                    at_nm: 650,
                    given_in_nm: true,
                    edge: "bottom".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "single_cuts".into(),
        number: 10,
        type_name: "repeated ledare.SingleCuts".into(),
        repeated: true,
        variant_api: true,
        doc: "Nets keeping single cuts where space forbids two.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/pdkA.txtpb".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::SingleCuts(Box::new(
            SingleCutsListValue {
                entries: vec![
                    SingleCutsEntry {
                        nets: vec!["top".into(), "bot".into()],
                        why: "Tight capacitor array pitch allows only one cut at trunk landings."
                            .into(),
                        at: (1..=16).map(|i| format!("via_cap_{i}")).collect(),
                        ..Default::default()
                    },
                    SingleCutsEntry {
                        nets: vec!["clk_local".into()],
                        why: "Second waiver entry justifies single cut on local clock jumper."
                            .into(),
                        at: vec!["via_clk_1".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "no_matched_enclosures".into(),
        number: 11,
        type_name: "repeated ledare.NoMatchedEnclosures".into(),
        repeated: true,
        variant_api: true,
        doc: "Matched devices keeping minimum layer enclosures.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_VARIANT_BUILD.into(),
            badge: "variant".into(),
            location: "variant BUILD.bazel".into(),
            ..Default::default()
        })
        .into(),
        diff: Some(FieldDiff {
            old_summary: "(empty)".into(),
            new_summary: "1 entry (all matched devices)".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::NoMatchedEnclosures(Box::new(
            NoMatchedEnclosuresListValue {
                entries: vec![NoMatchedEnclosuresEntry {
                    devices: Vec::new(),
                    why: "Extra li enclosure increases hysteresis beyond 150 uV.".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ))),
        ..Default::default()
    });

    // 4. Child block card (variant child)
    params.fields.push(FieldView {
        name: "driver".into(),
        number: 12,
        type_name: "fixture.InverterParameters".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_CHILD.into(),
            badge: "inv_x3".into(),
            location: "//fixture:inv_x3".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::ChildBlock(Box::new(ChildBlockValue {
            target: "//fixture:inv_x3".into(),
            name: "inv_x3".into(),
            variant_of: "//fixture:inv".into(),
            variant_of_name: "inv".into(),
            changed_count: 1,
            message: Some(MessageView {
                short_name: "InverterParameters".into(),
                fields: vec![
                    FieldView {
                        name: "wn".into(),
                        number: 1,
                        type_name: "ledare.Length".into(),
                        required: true,
                        variant_api: true,
                        doc: "NMOS total width.".into(),
                        is_set: true,
                        is_active: true,
                        origin: Some(FieldOrigin {
                            kind: OriginKind::ORIGIN_VARIANT_BUILD.into(),
                            badge: "variant".into(),
                            location: "variant BUILD.bazel".into(),
                            ..Default::default()
                        })
                        .into(),
                        diff: Some(FieldDiff {
                            old_summary: "0.84 um".into(),
                            new_summary: "2.52 um".into(),
                            ..Default::default()
                        })
                        .into(),
                        raw_text: "wn { um: 2.52 }".into(),
                        value: Some(field_view::Value::Length(Box::new(LengthValue {
                            nm: 2520,
                            polarity: Polarity::POLARITY_NMOS.into(),
                            parts: vec!["MN".into()],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    // Nested depth-2 -> depth-3 child hierarchy to verify live
                    // rendering never drops deep child levels.
                    FieldView {
                        name: "substage".into(),
                        number: 2,
                        type_name: "fixture.MidParameters".into(),
                        is_set: true,
                        is_active: true,
                        origin: Some(FieldOrigin {
                            kind: OriginKind::ORIGIN_CHILD.into(),
                            badge: "mid".into(),
                            location: "//fixture:mid".into(),
                            ..Default::default()
                        })
                        .into(),
                        value: Some(field_view::Value::ChildBlock(Box::new(ChildBlockValue {
                            target: "//fixture:mid".into(),
                            name: "mid".into(),
                            message: Some(MessageView {
                                short_name: "MidParameters".into(),
                                fields: vec![FieldView {
                                    name: "leaf".into(),
                                    number: 1,
                                    type_name: "fixture.LeafParameters".into(),
                                    is_set: true,
                                    is_active: true,
                                    origin: Some(FieldOrigin {
                                        kind: OriginKind::ORIGIN_CHILD.into(),
                                        badge: "leaf".into(),
                                        location: "//fixture:leaf".into(),
                                        ..Default::default()
                                    })
                                    .into(),
                                    value: Some(field_view::Value::ChildBlock(Box::new(
                                        ChildBlockValue {
                                            target: "//fixture:leaf".into(),
                                            name: "leaf".into(),
                                            message: Some(MessageView {
                                                short_name: "LeafParameters".into(),
                                                fields: vec![FieldView {
                                                    name: "deep_fingers".into(),
                                                    number: 1,
                                                    type_name: "int32".into(),
                                                    doc: "Depth-3 child parameter.".into(),
                                                    is_set: true,
                                                    is_active: true,
                                                    raw_text: "deep_fingers: 7".into(),
                                                    value: Some(field_view::Value::Scalar(
                                                        Box::new(ScalarValue {
                                                            kind: scalar_value::Kind::SCALAR_INT
                                                                .into(),
                                                            display: "7".into(),
                                                            ..Default::default()
                                                        }),
                                                    )),
                                                    ..Default::default()
                                                }],
                                                ..Default::default()
                                            })
                                            .into(),
                                            ..Default::default()
                                        },
                                    ))),
                                    ..Default::default()
                                }],
                                ..Default::default()
                            })
                            .into(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            })
            .into(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    // 5. Unset optional field
    params.fields.push(FieldView {
        name: "optional_hook".into(),
        number: 13,
        type_name: "int32".into(),
        variant_api: true,
        doc: "Optional knob not set by this variant.".into(),
        is_set: false,
        is_active: false,
        ..Default::default()
    });

    // Requirements: Lifetime + 3 Quantities
    let mut reqs = MessageView {
        full_name: "fixture.FixtureRequirements".into(),
        short_name: "FixtureRequirements".into(),
        proto_file: "fixture/fixture.proto".into(),
        fields: Vec::new(),
        ..Default::default()
    };
    reqs.fields.push(FieldView {
        name: "lifetime".into(),
        number: 1,
        type_name: "ledare.Lifetime".into(),
        doc: "Junction temperature and supply scales for EM and voltage sign-off.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_BUILD.into(),
            badge: "BUILD".into(),
            location: "BUILD.bazel".into(),
            ..Default::default()
        })
        .into(),
        raw_text:
            "lifetime { temperature { value: 90 unit: \"degC\" } supply_scales: [0.9, 1.0, 1.083] }"
                .into(),
        value: Some(field_view::Value::Lifetime(Box::new(LifetimeValue {
            temperature: Some(QuantityValue {
                value: 90.0,
                unit: "degC".into(),
                ..Default::default()
            })
            .into(),
            supply_scales: vec![0.9, 1.0, 1.083],
            ..Default::default()
        }))),
        ..Default::default()
    });
    for (num, name, dim, val, unit, badge, kind) in [
        (
            2,
            "clock_period",
            "s",
            3e-9,
            "s",
            "BUILD",
            OriginKind::ORIGIN_BUILD,
        ),
        (
            3,
            "load",
            "F",
            5e-15,
            "F",
            "BUILD",
            OriginKind::ORIGIN_BUILD,
        ),
        (
            4,
            "max_area",
            "m^2",
            193.75e-12,
            "m^2",
            "file",
            OriginKind::ORIGIN_FILE,
        ),
    ] {
        reqs.fields.push(FieldView {
            name: name.into(),
            number: num,
            type_name: "ledare.Quantity".into(),
            required: true,
            dimension: dim.into(),
            doc: format!("Requirement {name}."),
            is_set: true,
            is_active: true,
            origin: Some(FieldOrigin {
                kind: kind.into(),
                badge: badge.into(),
                location: if badge == "BUILD" {
                    "BUILD.bazel".into()
                } else {
                    "requirements/pdkA.txtpb".into()
                },
                ..Default::default()
            })
            .into(),
            raw_text: format!("{name} {{ value: {val} unit: \"{unit}\" }}"),
            value: Some(field_view::Value::Quantity(Box::new(QuantityValue {
                value: val,
                unit: unit.into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }

    ParametersViewData {
        block: "//fixture:fixture_four_tracks".into(),
        name: "fixture_four_tracks".into(),
        pdk: "pdkA".into(),
        nominal_supply_v: Some(1.8),
        nominal_supply_class: "core".into(),
        variant_of: "//fixture:fixture".into(),
        variant_of_name: "fixture".into(),
        parameters: Some(params).into(),
        requirements: Some(reqs).into(),
        parameters_raw: Some(RawTextproto {
            title: "fixture_four_tracks_pdkA_parameters.txtpb".into(),
            subtitle: "canonical merged textproto".into(),
            content: "# proto-file: fixture/fixture.proto\n# proto-message: fixture.FixtureParameters\noutput_crossing: FOUR_TRACKS\n".into(),
            ..Default::default()
        })
        .into(),
        requirements_raw: Some(RawTextproto {
            title: "fixture_four_tracks_pdkA_requirements.txtpb".into(),
            subtitle: "canonical merged textproto".into(),
            content: "# proto-file: fixture/fixture.proto\nclock_period { value: 3e-9 unit: \"s\" }\n".into(),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    }
}

fn build_plain_fixture() -> ParametersViewData {
    ParametersViewData {
        block: "//fixture:plain".into(),
        name: "plain".into(),
        pdk: "pdkA".into(),
        parameters: Some(MessageView {
            short_name: "NoParameters".into(),
            full_name: "ledare.NoParameters".into(),
            ..Default::default()
        })
        .into(),
        requirements: Some(MessageView {
            short_name: "NoRequirements".into(),
            full_name: "ledare.NoRequirements".into(),
            ..Default::default()
        })
        .into(),
        parameters_raw: Some(RawTextproto {
            title: "plain_pdkA_parameters.txtpb".into(),
            subtitle: "canonical merged textproto".into(),
            content:
                "# proto-file: ledare/parameters.proto\n# proto-message: ledare.NoParameters\n"
                    .into(),
            ..Default::default()
        })
        .into(),
        requirements_raw: Some(RawTextproto {
            title: "plain_pdkA_requirements.txtpb".into(),
            subtitle: "canonical merged textproto".into(),
            content:
                "# proto-file: ledare/parameters.proto\n# proto-message: ledare.NoRequirements\n"
                    .into(),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    }
}

fn main() -> ExitCode {
    let mut page_out = None;
    let mut frag_out = None;
    let mut plain_out = None;
    for arg in std::env::args().skip(1) {
        if let Some(p) = arg.strip_prefix("--page=") {
            page_out = Some(p.to_owned());
        } else if let Some(p) = arg.strip_prefix("--fragment=") {
            frag_out = Some(p.to_owned());
        } else if let Some(p) = arg.strip_prefix("--plain=") {
            plain_out = Some(p.to_owned());
        } else {
            eprintln!("unknown arg: {arg}");
            return ExitCode::FAILURE;
        }
    }
    let data = build_rich_variant_fixture();
    let opts = Options {
        id: Some("fixture-params".into()),
        ..Options::default()
    };
    let page =
        parameters_view::render(&data, &Enrichment::default(), &opts, false).expect("render page");
    let frag = parameters_view::render(&data, &Enrichment::default(), &opts, true)
        .expect("render fragment");
    let plain = parameters_view::render(
        &build_plain_fixture(),
        &Enrichment::default(),
        &Options {
            id: Some("fixture-plain".into()),
            ..Options::default()
        },
        false,
    )
    .expect("render plain");

    if let Some(p) = page_out {
        std::fs::write(p, page).expect("write page");
    }
    if let Some(p) = frag_out {
        std::fs::write(p, frag).expect("write fragment");
    }
    if let Some(p) = plain_out {
        std::fs::write(p, plain).expect("write plain");
    }
    ExitCode::SUCCESS
}
