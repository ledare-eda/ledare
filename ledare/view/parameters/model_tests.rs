// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use parameters_view_rust_proto::ledare::view::parameters::{
    ChildBlockValue, EdgePinEntry, EdgePinsValue, FieldDiff, FieldOrigin, LengthValue,
    LifetimeValue, MapEntry, MapValue, MatchLevelValue, MosfetSizeValue, NestedMessageValue,
    NoMatchedEnclosuresEntry, NoMatchedEnclosuresListValue, OriginKind, QuantityValue, RatioValue,
    ScalarValue, SingleCutsEntry, SingleCutsListValue, scalar_value,
};

fn sample_variant_data() -> ParametersViewData {
    let mut params = MessageView {
        full_name: "demo.DemoParameters".into(),
        short_name: "DemoParameters".into(),
        proto_file: "demo/demo.proto".into(),
        doc: "Demo parameters.".into(),
        fields: Vec::new(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "input".into(),
        number: 1,
        type_name: "ledare.MosfetSize".into(),
        required: true,
        doc: "Input differential pair.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/demo.txtpb".into(),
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
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_FILE.into(),
            badge: "file".into(),
            location: "parameters/demo.txtpb".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
            w_nm: 8000,
            l_nm: 160,
            fingers: 4,
            multiplier: 1,
            multiplier_default: true,
            polarity: Polarity::POLARITY_PMOS.into(),
            parts: vec!["M0".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "output_crossing".into(),
        number: 3,
        type_name: "OutputCrossing (enum)".into(),
        default_text: "THREE_LEVELS".into(),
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
        value: Some(field_view::Value::Scalar(Box::new(ScalarValue {
            kind: scalar_value::Kind::SCALAR_ENUM.into(),
            display: "FOUR_TRACKS".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "input_matching".into(),
        number: 4,
        type_name: "ledare.MatchGroup.Level".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::MatchLevel(Box::new(MatchLevelValue {
            level: "PRECISE".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "dummy_ratio".into(),
        number: 5,
        type_name: "ledare.Ratio".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::Ratio(Box::new(RatioValue {
            numerator: 1,
            denominator: 2,
            parts: vec!["MD1".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "pins".into(),
        number: 6,
        type_name: "repeated ledare.EdgePin".into(),
        repeated: true,
        is_set: true,
        is_active: true,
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
        number: 7,
        type_name: "repeated ledare.SingleCuts".into(),
        repeated: true,
        is_set: false,
        is_active: false,
        variant_api: true,
        doc: "Optional single cut waivers.".into(),
        ..Default::default()
    });

    let mut reqs = MessageView {
        full_name: "demo.DemoRequirements".into(),
        short_name: "DemoRequirements".into(),
        proto_file: "demo/demo.proto".into(),
        fields: Vec::new(),
        ..Default::default()
    };
    reqs.fields.push(FieldView {
        name: "lifetime".into(),
        number: 1,
        type_name: "ledare.Lifetime".into(),
        is_set: true,
        is_active: true,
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
    reqs.fields.push(FieldView {
        name: "clock_period".into(),
        number: 2,
        type_name: "ledare.Quantity".into(),
        required: true,
        dimension: "s".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_BUILD.into(),
            badge: "BUILD".into(),
            location: "BUILD.bazel".into(),
            ..Default::default()
        })
        .into(),
        diff: Some(FieldDiff {
            old_summary: "5e-9 s".into(),
            new_summary: "3e-9 s".into(),
            old_quantity: Some(QuantityValue {
                value: 5e-9,
                unit: "s".into(),
                ..Default::default()
            })
            .into(),
            new_quantity: Some(QuantityValue {
                value: 3e-9,
                unit: "s".into(),
                ..Default::default()
            })
            .into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::Quantity(Box::new(QuantityValue {
            value: 3e-9,
            unit: "s".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    reqs.fields.push(FieldView {
        name: "max_area".into(),
        number: 3,
        type_name: "ledare.Quantity".into(),
        required: true,
        dimension: "m^2".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::Quantity(Box::new(QuantityValue {
            value: 193.75e-12,
            unit: "m^2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    ParametersViewData {
        block: "//demo:demo_fast".into(),
        name: "demo_fast".into(),
        pdk: "pdkA".into(),
        nominal_supply_v: Some(1.8),
        nominal_supply_class: "core".into(),
        variant_of: "//demo:demo".into(),
        variant_of_name: "demo".into(),
        parameters: Some(params).into(),
        requirements: Some(reqs).into(),
        parameters_raw: Some(RawTextproto {
            title: "demo_fast_pdkA_parameters.txtpb".into(),
            subtitle: "canonical merged textproto".into(),
            content: "output_crossing: FOUR_TRACKS\n".into(),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    }
}

#[test]
fn builds_mosfet_metrics_lifetime_voltages_quantities_diffs_and_unset_fields() {
    let data = sample_variant_data();
    let page = build(&data, None);

    assert_eq!(page.badge, "demo_fast \u{b7} pdkA");
    assert_eq!(page.probe_group, "//demo:demo_fast@pdkA");
    assert_eq!(page.tabs.len(), 3);
    assert_eq!(page.tabs[1].label, "Diff vs demo (2)");
    assert!(page.tabs[1].has_dot);
    assert_eq!(
        page.diff_summary,
        "1 parameter field \u{b7} 1 requirement field"
    );

    assert_eq!(
        page.parameters.heading_hint,
        "for the block's schematics and layout"
    );
    assert_eq!(page.parameters.mosfets.len(), 2);
    let inp = &page.parameters.mosfets[0];
    assert_eq!(inp.pol_letter, "N");
    assert_eq!(inp.w_text, "2 \u{b5}m");
    assert_eq!(inp.l_text, "0.3 \u{b5}m");
    assert_eq!(inp.w_eff_text, "16 \u{b5}m");
    assert_eq!(inp.wl_text, "53.33");
    assert_eq!(inp.bar_pct, "100.0%");
    assert!(inp.detail.derived.contains("W_finger = 2 \u{b5}m"));

    let tail = &page.parameters.mosfets[1];
    assert_eq!(tail.pol_letter, "P");
    assert_eq!(tail.w_eff_text, "8 \u{b5}m");
    assert_eq!(tail.bar_pct, "50.0%");

    assert_eq!(page.parameters.edge_pins.len(), 1);
    assert_eq!(page.parameters.edge_pins[0].edge_label, "bottom edge");
    assert_eq!(
        page.parameters.edge_pins[0].detail.probe_targets,
        vec![
            ProbeTargetModel {
                kind: "net".into(),
                name: "inp".into(),
                group: "//demo:demo_fast@pdkA".into(),
            },
            ProbeTargetModel {
                kind: "net".into(),
                name: "inn".into(),
                group: "//demo:demo_fast@pdkA".into(),
            },
        ]
    );
    assert_eq!(
        inp.detail.probe_targets,
        vec![
            ProbeTargetModel {
                kind: "part".into(),
                name: "M1".into(),
                group: "//demo:demo_fast@pdkA".into(),
            },
            ProbeTargetModel {
                kind: "part".into(),
                name: "M2".into(),
                group: "//demo:demo_fast@pdkA".into(),
            },
        ]
    );
    assert_eq!(page.parameters.edge_pins[0].rulers.len(), 1);
    assert_eq!(
        page.parameters.edge_pins[0].rulers[0].ticks[0].coord_text,
        "\u{2212}650 nm"
    );
    assert_eq!(
        page.parameters.edge_pins[0].rulers[0].ticks[1].coord_text,
        "+650 nm"
    );

    assert_eq!(page.parameters.unset_optional.len(), 1);
    assert_eq!(page.parameters.unset_optional[0].name, "single_cuts");
    assert!(page.parameters.unset_optional[0].variant_api);

    let reqs = page.requirements.as_ref().expect("requirements present");
    assert_eq!(reqs.heading_hint, "used by the specification");
    let lt = reqs.lifetime.as_ref().expect("lifetime present");
    assert_eq!(lt.temp_text, "90 \u{b0}C");
    assert_eq!(lt.scales.len(), 3);
    assert_eq!(lt.scales[0].voltage_text, "1.62 V");
    assert!(lt.scales[1].is_nominal);
    assert_eq!(lt.scales[1].voltage_text, "1.8 V");
    assert_eq!(lt.scales[2].voltage_text, "1.949 V");

    assert_eq!(reqs.quantities.len(), 2);
    assert_eq!(reqs.quantities[0].value_text, "3 ns");
    assert_eq!(reqs.quantities[0].old_value_text, "5 ns");
    assert_eq!(reqs.quantities[1].value_text, "193.8 \u{b5}m\u{b2}");
    assert_eq!(reqs.quantities[0].cell_style, "order:0;--mord:0");
    assert_eq!(reqs.quantities[0].drawer_style, "order:2;--mord:1");
    assert_eq!(reqs.quantities[1].cell_style, "order:1;--mord:2");
    assert_eq!(reqs.quantities[1].drawer_style, "order:3;--mord:3");
}

#[test]
fn handles_empty_requirements_waivers_and_recursive_children() {
    let mut child_msg = MessageView {
        short_name: "InverterParameters".into(),
        ..Default::default()
    };
    child_msg.fields.push(FieldView {
        name: "wn".into(),
        number: 1,
        type_name: "ledare.Length".into(),
        is_set: true,
        is_active: true,
        diff: Some(FieldDiff {
            old_summary: "0.84 um".into(),
            new_summary: "2.52 um".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::Length(Box::new(LengthValue {
            nm: 2520,
            polarity: Polarity::POLARITY_NMOS.into(),
            parts: vec!["MN".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });

    let mut params = MessageView {
        short_name: "ParentParameters".into(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "second".into(),
        number: 1,
        type_name: "InverterParameters".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::ChildBlock(Box::new(ChildBlockValue {
            target: "//demo:inv_x3".into(),
            name: "inv_x3".into(),
            variant_of: "//demo:inv".into(),
            variant_of_name: "inv".into(),
            changed_count: 1,
            message: Some(child_msg).into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "single_cuts".into(),
        number: 2,
        type_name: "repeated ledare.SingleCuts".into(),
        repeated: true,
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::SingleCuts(Box::new(
            SingleCutsListValue {
                entries: vec![SingleCutsEntry {
                    nets: vec!["top".into()],
                    why: "pitch limited".into(),
                    at: vec!["v1".into(), "v2".into()],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "no_matched_enclosures".into(),
        number: 3,
        type_name: "repeated ledare.NoMatchedEnclosures".into(),
        repeated: true,
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::NoMatchedEnclosures(Box::new(
            NoMatchedEnclosuresListValue {
                entries: vec![NoMatchedEnclosuresEntry {
                    devices: Vec::new(),
                    why: "enclosure breaks threshold".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ))),
        ..Default::default()
    });

    let data = ParametersViewData {
        block: "//demo:parent".into(),
        name: "parent".into(),
        pdk: "pdkA".into(),
        parameters: Some(params).into(),
        requirements: Some(MessageView {
            short_name: "NoRequirements".into(),
            full_name: "ledare.NoRequirements".into(),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    };

    let page = build(&data, None);
    assert_eq!(page.tabs.len(), 1);
    assert_eq!(page.parameters.children.len(), 1);
    assert_eq!(
        page.parameters.children[0].variant_badge,
        "variant of inv \u{b7} 1 changed"
    );
    assert_eq!(page.parameters.children[0].body.options[0].pol_letter, "N");
    assert_eq!(
        page.parameters.children[0].body.options[0]
            .detail
            .probe_targets,
        vec![ProbeTargetModel {
            kind: "part".into(),
            name: "MN".into(),
            group: "//demo:inv_x3@pdkA".into(),
        }],
        "child block parts carry their child module's own probe group"
    );
    assert_eq!(page.parameters.waivers.len(), 2);
    assert_eq!(page.parameters.waivers[0].summary, "2 vias");
    assert_eq!(page.parameters.waivers[1].summary, "all matched");
    assert!(page.requirements.as_ref().unwrap().is_empty_message);
}

#[test]
fn formats_scalar_and_message_map_fields_deterministically() {
    let mut params = MessageView {
        short_name: "MapParams".into(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "weights".into(),
        number: 1,
        type_name: "map<string, int32>".into(),
        is_set: true,
        is_active: true,
        raw_text: r#"weights { key: "a" value: 2 } weights { key: "b" value: 2 }"#.into(),
        diff: Some(FieldDiff {
            old_summary: "a: 1".into(),
            new_summary: "a: 2".into(),
            old_raw: r#"weights { key: "a" value: 1 } weights { key: "b" value: 2 }"#.into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::MapValue(Box::new(MapValue {
            entries: vec![
                MapEntry {
                    key: "a".into(),
                    value_display: "2".into(),
                    ..Default::default()
                },
                MapEntry {
                    key: "b".into(),
                    value_display: "2".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "stages".into(),
        number: 2,
        type_name: "map<string, demo.Stage>".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::MapValue(Box::new(MapValue {
            entries: vec![MapEntry {
                key: "s0".into(),
                value_display: "x: 1".into(),
                message: Some(MessageView::default()).into(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "blob".into(),
        number: 3,
        type_name: "bytes".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::Scalar(Box::new(ScalarValue {
            kind: scalar_value::Kind::SCALAR_BYTES.into(),
            display: r#""a-b\000""#.into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    params.fields.push(FieldView {
        name: "limit".into(),
        number: 4,
        type_name: "ledare.Quantity".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::Quantity(Box::new(QuantityValue {
            value: f64::INFINITY,
            unit: "V".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    let data = ParametersViewData {
        block: "//demo:map_var".into(),
        name: "map_var".into(),
        pdk: "pdkA".into(),
        variant_of: "//demo:map".into(),
        variant_of_name: "map".into(),
        parameters: Some(params).into(),
        ..Default::default()
    };
    let page = build(&data, None);
    assert_eq!(page.parameters.options.len(), 4);
    assert_eq!(page.parameters.options[0].value_text, "a: 2, b: 2");
    assert_eq!(page.parameters.options[0].detail.diff_old, "a: 1");
    assert_eq!(page.parameters.options[0].detail.diff_new, "a: 2");
    assert_eq!(
        page.parameters.options[0].detail.diff_old_raw,
        r#"weights { key: "a" value: 1 } weights { key: "b" value: 2 }"#
    );
    assert_eq!(page.diffs[0].old_text, "a: 1");
    assert_eq!(page.diffs[0].new_text, "a: 2");
    assert_eq!(page.parameters.options[1].value_text, "1 entry");
    assert_eq!(
        page.parameters.options[2].value_text, r#""a-b\000""#,
        "bytes scalars keep ASCII hyphens intact"
    );
    assert_eq!(page.parameters.options[3].value_text, "inf V");
}

#[test]
fn preserves_diff_literals_precision_invalid_lengths_and_nested_extensions_and_maps() {
    let mut params = MessageView {
        short_name: "ComplexParams".into(),
        ..Default::default()
    };

    // 1. Bytes diff containing `-1 uA` must stay verbatim (not `−1 µA`).
    params.fields.push(FieldView {
        name: "blob".into(),
        number: 1,
        type_name: "bytes".into(),
        is_set: true,
        is_active: true,
        raw_text: r#"blob: "payload -2 uA end""#.into(),
        diff: Some(FieldDiff {
            old_summary: r#""payload -1 uA end""#.into(),
            new_summary: r#""payload -2 uA end""#.into(),
            old_raw: r#"blob: "payload -1 uA end""#.into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::Scalar(Box::new(ScalarValue {
            kind: scalar_value::Kind::SCALAR_BYTES.into(),
            display: r#""payload -2 uA end""#.into(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    // 2. High-precision Quantity diff where `engineering` rounds both to `1 V`
    //    must fall back to exact summaries rather than displaying `1 V → 1 V`.
    params.fields.push(FieldView {
        name: "fine_v".into(),
        number: 2,
        type_name: "ledare.Quantity".into(),
        is_set: true,
        is_active: true,
        raw_text: r#"fine_v { value: 1.0000002 unit: "V" }"#.into(),
        diff: Some(FieldDiff {
            old_summary: "1.0000001 V".into(),
            new_summary: "1.0000002 V".into(),
            old_raw: r#"fine_v { value: 1.0000001 unit: "V" }"#.into(),
            old_quantity: Some(QuantityValue {
                value: 1.0000001,
                unit: "V".into(),
                ..Default::default()
            })
            .into(),
            new_quantity: Some(QuantityValue {
                value: 1.0000002,
                unit: "V".into(),
                ..Default::default()
            })
            .into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::Quantity(Box::new(QuantityValue {
            value: 1.0000002,
            unit: "V".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    // 3. Invalid Length shows literal + invalid indication (never `0 µm`).
    params.fields.push(FieldView {
        name: "bad_len".into(),
        number: 3,
        type_name: "ledare.Length".into(),
        is_set: true,
        is_active: true,
        diff: Some(FieldDiff {
            old_summary: "inf µm (invalid length)".into(),
            new_summary: "nan µm (invalid length)".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::Length(Box::new(LengthValue {
            invalid_display: "nan µm (invalid length)".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    // 4. Nested `cfg.item.[review.Declaration.extra]` + nested `cfg.stages` map.
    let nested_ext = FieldView {
        name: "[review.Declaration.extra]".into(),
        number: 100,
        type_name: "int32".into(),
        doc: "Nested extension doc.".into(),
        is_set: true,
        is_active: true,
        origin: Some(FieldOrigin {
            kind: OriginKind::ORIGIN_VARIANT_FILE.into(),
            badge: "variant".into(),
            location: "variant var.txtpb".into(),
            ..Default::default()
        })
        .into(),
        diff: Some(FieldDiff {
            old_summary: "1".into(),
            new_summary: "2".into(),
            old_raw: "[review.Declaration.extra]: 1".into(),
            ..Default::default()
        })
        .into(),
        raw_text: "[review.Declaration.extra]: 2".into(),
        value: Some(field_view::Value::Scalar(Box::new(ScalarValue {
            kind: scalar_value::Kind::SCALAR_INT.into(),
            display: "2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let nested_item = FieldView {
        name: "item".into(),
        number: 1,
        type_name: "review.NestedItem".into(),
        is_set: true,
        is_active: true,
        diff: Some(FieldDiff {
            old_summary: "[review.Declaration.extra]: 1".into(),
            new_summary: "[review.Declaration.extra]: 2".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::NestedMessage(Box::new(
            NestedMessageValue {
                message: Some(MessageView {
                    fields: vec![nested_ext],
                    ..Default::default()
                })
                .into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let nested_map = FieldView {
        name: "stages".into(),
        number: 2,
        type_name: "map<string, review.Stage>".into(),
        doc: "Nested stage map.".into(),
        is_set: true,
        is_active: true,
        diff: Some(FieldDiff {
            old_summary: "s1: wn { um: 0.5 }".into(),
            new_summary: "s1: wn { um: 0.8 }".into(),
            old_raw: r#"stages { key: "s1" value { wn { um: 0.5 } } }"#.into(),
            ..Default::default()
        })
        .into(),
        raw_text: r#"stages { key: "s1" value { wn { um: 0.8 } } }"#.into(),
        value: Some(field_view::Value::MapValue(Box::new(MapValue {
            entries: vec![MapEntry {
                key: "s1".into(),
                value_display: "wn { um: 0.8 }".into(),
                message: Some(MessageView::default()).into(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "cfg".into(),
        number: 4,
        type_name: "review.NestedConfig".into(),
        is_set: true,
        is_active: true,
        diff: Some(FieldDiff {
            old_summary: "whole old cfg".into(),
            new_summary: "whole new cfg".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::NestedMessage(Box::new(
            NestedMessageValue {
                message: Some(MessageView {
                    fields: vec![nested_item, nested_map],
                    ..Default::default()
                })
                .into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });

    let data = ParametersViewData {
        block: "//demo:complex_var".into(),
        name: "complex_var".into(),
        pdk: "pdkA".into(),
        variant_of: "//demo:complex".into(),
        variant_of_name: "complex".into(),
        parameters: Some(params).into(),
        ..Default::default()
    };
    let page = build(&data, None);

    let diff_by_name: std::collections::BTreeMap<_, _> =
        page.diffs.iter().map(|d| (d.name.as_str(), d)).collect();
    let blob_diff = diff_by_name.get("blob").expect("blob diff");
    assert_eq!(blob_diff.old_text, r#""payload -1 uA end""#);
    assert_eq!(blob_diff.new_text, r#""payload -2 uA end""#);

    let fine_diff = diff_by_name.get("fine_v").expect("fine_v diff");
    assert_eq!(fine_diff.old_text, "1.0000001 V");
    assert_eq!(fine_diff.new_text, "1.0000002 V");

    let bad_len_diff = diff_by_name.get("bad_len").expect("bad_len diff");
    assert_eq!(bad_len_diff.old_text, "inf µm (invalid length)");
    assert_eq!(bad_len_diff.new_text, "nan µm (invalid length)");

    assert!(
        !diff_by_name.contains_key("cfg"),
        "parent `cfg` must expand to descendant diff rows instead of dumping whole message"
    );
    let ext_diff = diff_by_name
        .get("cfg.item.[review.Declaration.extra]")
        .expect("nested extension diff row");
    assert_eq!(ext_diff.old_text, "1");
    assert_eq!(ext_diff.new_text, "2");
    assert_eq!(ext_diff.doc, "Nested extension doc.");
    assert_eq!(ext_diff.origin_label, "variant var.txtpb");

    let map_diff = diff_by_name.get("cfg.stages").expect("nested map diff row");
    assert_eq!(map_diff.old_text, "s1: wn { um: 0.5 }");
    assert_eq!(map_diff.new_text, "s1: wn { um: 0.8 }");
    assert_eq!(map_diff.doc, "Nested stage map.");

    let opt_by_name: std::collections::BTreeMap<_, _> = page
        .parameters
        .options
        .iter()
        .map(|o| (o.name.as_str(), o))
        .collect();
    assert_eq!(opt_by_name["fine_v"].old_value_text, "1.0000001 V");
    assert_eq!(
        opt_by_name["fine_v"].value_text, "1.0000002 V",
        "overview inline quantity must use the same precision as its old_value_text"
    );
    assert_eq!(opt_by_name["bad_len"].value_text, "nan µm (invalid length)");
    assert_eq!(
        opt_by_name["bad_len"].detail.derived,
        "invalid ledare.Length"
    );
    assert_eq!(
        opt_by_name["blob"].detail.diff_old,
        r#""payload -1 uA end""#
    );
    assert_eq!(
        opt_by_name["cfg.item.[review.Declaration.extra]"]
            .detail
            .doc,
        "Nested extension doc."
    );
    assert_eq!(
        opt_by_name["cfg.item.[review.Declaration.extra]"]
            .detail
            .location,
        "variant var.txtpb"
    );
    assert_eq!(opt_by_name["cfg.stages"].value_text, "1 entry");
    assert_eq!(
        opt_by_name["cfg.stages"].detail.diff_old_raw,
        r#"stages { key: "s1" value { wn { um: 0.5 } } }"#
    );
}

#[test]
fn handles_extreme_int64_pin_coordinates_and_grid_quantity_diff_precision() {
    let mut params = MessageView {
        short_name: "EdgeParams".into(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "pins".into(),
        number: 1,
        type_name: "repeated ledare.EdgePin".into(),
        repeated: true,
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::EdgePins(Box::new(EdgePinsValue {
            pins: vec![
                EdgePinEntry {
                    port: "min_pin".into(),
                    at_nm: i64::MIN,
                    given_in_nm: true,
                    ..Default::default()
                },
                EdgePinEntry {
                    port: "max_pin".into(),
                    at_nm: i64::MAX,
                    given_in_nm: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    });

    let mut reqs = MessageView {
        short_name: "FineReqs".into(),
        ..Default::default()
    };
    reqs.fields.push(FieldView {
        name: "vref".into(),
        number: 1,
        type_name: "ledare.Quantity".into(),
        is_set: true,
        is_active: true,
        diff: Some(FieldDiff {
            old_summary: "1.0000001 V".into(),
            new_summary: "1.0000002 V".into(),
            old_quantity: Some(QuantityValue {
                value: 1.0000001,
                unit: "V".into(),
                ..Default::default()
            })
            .into(),
            new_quantity: Some(QuantityValue {
                value: 1.0000002,
                unit: "V".into(),
                ..Default::default()
            })
            .into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::Quantity(Box::new(QuantityValue {
            value: 1.0000002,
            unit: "V".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    let data = ParametersViewData {
        block: "//demo:extreme_var".into(),
        name: "extreme_var".into(),
        pdk: "pdkA".into(),
        variant_of: "//demo:extreme".into(),
        variant_of_name: "extreme".into(),
        parameters: Some(params).into(),
        requirements: Some(reqs).into(),
        ..Default::default()
    };
    let page = build(&data, None);
    let ticks = &page.parameters.edge_pins[0].rulers[0].ticks;
    assert_eq!(ticks.len(), 2);
    assert_eq!(ticks[0].port, "min_pin");
    assert_eq!(ticks[0].coord_text, "\u{2212}9223372036854775.808 \u{b5}m");
    assert_eq!(ticks[1].port, "max_pin");
    assert_eq!(ticks[1].coord_text, "+9223372036854775.807 \u{b5}m");

    let req_cell = &page.requirements.as_ref().unwrap().quantities[0];
    assert_eq!(req_cell.old_value_text, "1.0000001 V");
    assert_eq!(
        req_cell.value_text, "1.0000002 V",
        "overview requirement grid quantity must preserve diff direction"
    );
}

#[test]
fn handles_cross_prefix_quantity_diffs_presence_only_nested_and_nested_transistors() {
    let mut params = MessageView {
        short_name: "NestedParams".into(),
        ..Default::default()
    };

    // 1. Presence-only nested addition (`empty_cfg {}`) whose proto defaults
    //    are active but unchanged must keep the presence diff on `empty_cfg`
    //    without marking defaulted descendants as changed.
    let defaulted_enabled = FieldView {
        name: "enabled".into(),
        number: 1,
        type_name: "bool".into(),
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
    };
    let defaulted_count = FieldView {
        name: "count".into(),
        number: 2,
        type_name: "int32".into(),
        default_text: "2".into(),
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
            kind: scalar_value::Kind::SCALAR_INT.into(),
            display: "2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "empty_cfg".into(),
        number: 1,
        type_name: "demo.EmptyCfg".into(),
        doc: "Presence-only config.".into(),
        is_set: true,
        is_active: true,
        raw_text: "empty_cfg {}".into(),
        diff: Some(FieldDiff {
            old_summary: "(unset)".into(),
            new_summary: "{}".into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::NestedMessage(Box::new(
            NestedMessageValue {
                message: Some(MessageView {
                    fields: vec![defaulted_enabled, defaulted_count],
                    ..Default::default()
                })
                .into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });

    // 2. Nested `ledare.Length` and nested `ledare.MosfetSize` must preserve
    //    schematic enrichment (polarity, parts, probe chips) and matrix metrics.
    let nested_wn = FieldView {
        name: "wn".into(),
        number: 1,
        type_name: "ledare.Length".into(),
        doc: "Nested pull-down width.".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::Length(Box::new(LengthValue {
            nm: 1000,
            polarity: Polarity::POLARITY_NMOS.into(),
            parts: vec!["MN".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let nested_mos = FieldView {
        name: "transistor".into(),
        number: 2,
        type_name: "ledare.MosfetSize".into(),
        doc: "Nested PMOS device.".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
            w_nm: 4000,
            l_nm: 200,
            fingers: 2,
            multiplier: 3,
            polarity: Polarity::POLARITY_PMOS.into(),
            parts: vec!["MP".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let nested_match = FieldView {
        name: "matching".into(),
        number: 3,
        type_name: "ledare.MatchGroup.Level".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::MatchLevel(Box::new(MatchLevelValue {
            level: "MINIMAL".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "cfg".into(),
        number: 2,
        type_name: "demo.StageCfg".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::NestedMessage(Box::new(
            NestedMessageValue {
                message: Some(MessageView {
                    fields: vec![nested_wn, nested_mos, nested_match],
                    ..Default::default()
                })
                .into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });

    // 3. Cross-prefix quantity diff (`0.99999999 V -> 1.00000001 V`) must not
    //    collapse to `1000 mV -> 1 V` in Overview, Diff tab, or detail drawer.
    let mut reqs = MessageView {
        short_name: "CrossPrefixReqs".into(),
        ..Default::default()
    };
    reqs.fields.push(FieldView {
        name: "vref".into(),
        number: 1,
        type_name: "ledare.Quantity".into(),
        is_set: true,
        is_active: true,
        diff: Some(FieldDiff {
            old_summary: "0.99999999 V".into(),
            new_summary: "1.00000001 V".into(),
            old_quantity: Some(QuantityValue {
                value: 0.99999999,
                unit: "V".into(),
                ..Default::default()
            })
            .into(),
            new_quantity: Some(QuantityValue {
                value: 1.00000001,
                unit: "V".into(),
                ..Default::default()
            })
            .into(),
            ..Default::default()
        })
        .into(),
        value: Some(field_view::Value::Quantity(Box::new(QuantityValue {
            value: 1.00000001,
            unit: "V".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    let data = ParametersViewData {
        block: "//demo:nested_var".into(),
        name: "nested_var".into(),
        pdk: "pdkA".into(),
        variant_of: "//demo:nested".into(),
        variant_of_name: "nested".into(),
        parameters: Some(params).into(),
        requirements: Some(reqs).into(),
        ..Default::default()
    };
    let page = build(&data, Some("//demo:nested_var@pdkA"));

    let opt_by_name: std::collections::BTreeMap<_, _> = page
        .parameters
        .options
        .iter()
        .map(|o| (o.name.as_str(), o))
        .collect();
    let empty_row = opt_by_name.get("empty_cfg").expect("empty_cfg parent row");
    assert!(empty_row.changed);
    assert_eq!(empty_row.value_text, "{}");
    assert_eq!(empty_row.old_value_text, "(unset)");
    assert!(!opt_by_name["empty_cfg.enabled"].changed);
    assert!(!opt_by_name["empty_cfg.count"].changed);

    let wn_row = opt_by_name.get("cfg.wn").expect("nested cfg.wn row");
    assert_eq!(wn_row.pol_letter, "N");
    assert_eq!(wn_row.pol_class, "n");
    assert_eq!(wn_row.parts_text, "MN");
    assert_eq!(wn_row.detail.probe_targets.len(), 1);
    assert_eq!(wn_row.detail.probe_targets[0].name, "MN");

    let match_row = opt_by_name
        .get("cfg.matching")
        .expect("nested cfg.matching row");
    assert_eq!(match_row.kind, "match");
    assert_eq!(match_row.value_text, "MINIMAL");
    assert_eq!(match_row.value_class, "match-minimal");

    assert!(page.parameters.has_mosfet_polarity);
    assert_eq!(page.parameters.mosfets.len(), 1);
    let mos = &page.parameters.mosfets[0];
    assert_eq!(mos.name, "cfg.transistor");
    assert_eq!(mos.pol_letter, "P");
    assert_eq!(mos.parts_text, "MP");
    assert!(mos.detail.derived.contains("W_finger = 2 \u{b5}m"));
    assert_eq!(mos.detail.probe_targets.len(), 1);
    assert_eq!(mos.detail.probe_targets[0].name, "MP");

    let req_cell = &page.requirements.as_ref().unwrap().quantities[0];
    assert_eq!(req_cell.old_value_text, "0.99999999 V");
    assert_eq!(req_cell.value_text, "1.00000001 V");
    assert_eq!(req_cell.detail.diff_old, "0.99999999 V");
    let vref_diff = page
        .diffs
        .iter()
        .find(|d| d.name == "vref")
        .expect("vref diff row");
    assert_eq!(vref_diff.old_text, "0.99999999 V");
    assert_eq!(vref_diff.new_text, "1.00000001 V");
}

#[test]
fn disambiguated_cross_repo_child_preserves_unqualified_probe_group() {
    let mut child_msg = MessageView {
        short_name: "CellParams".into(),
        ..Default::default()
    };
    child_msg.fields.push(FieldView {
        name: "wn".into(),
        number: 1,
        type_name: "ledare.Length".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::Length(Box::new(LengthValue {
            nm: 1000,
            polarity: Polarity::POLARITY_NMOS.into(),
            parts: vec!["MN".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let mut params = MessageView {
        short_name: "TopParams".into(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "stage".into(),
        number: 1,
        type_name: "cell.CellParams".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::ChildBlock(Box::new(ChildBlockValue {
            target: "@@other+//cell:cell".into(),
            probe_block: "//cell:cell".into(),
            name: "cell".into(),
            message: Some(child_msg).into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let data = ParametersViewData {
        block: "//cell:top".into(),
        name: "top".into(),
        pdk: "sky130A".into(),
        parameters: Some(params).into(),
        ..Default::default()
    };
    let page = build(&data, None);
    let card = &page.parameters.children[0];
    assert_eq!(card.target, "@@other+//cell:cell");
    let wn_probes = &card.body.options[0].detail.probe_targets;
    assert_eq!(wn_probes.len(), 1);
    assert_eq!(wn_probes[0].group, "//cell:cell@sky130A");
    assert_eq!(wn_probes[0].name, "MN");
}

#[test]
fn groups_mixed_edge_pins_into_labeled_per_edge_rulers() {
    let mut params = MessageView {
        short_name: "MixedEdgeParams".into(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "pins".into(),
        number: 1,
        type_name: "repeated ledare.EdgePin".into(),
        repeated: true,
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::EdgePins(Box::new(EdgePinsValue {
            pins: vec![
                EdgePinEntry {
                    port: "inn".into(),
                    at_nm: 2000,
                    given_in_nm: true,
                    edge: "left".into(),
                    ..Default::default()
                },
                EdgePinEntry {
                    port: "inp".into(),
                    at_nm: -650,
                    given_in_nm: true,
                    edge: "bottom".into(),
                    ..Default::default()
                },
                EdgePinEntry {
                    port: "aux".into(),
                    at_nm: 300,
                    given_in_nm: true,
                    edge: String::new(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let data = ParametersViewData {
        block: "//demo:mixed".into(),
        name: "mixed".into(),
        pdk: "pdkA".into(),
        parameters: Some(params).into(),
        ..Default::default()
    };
    let page = build(&data, None);
    let ep = &page.parameters.edge_pins[0];
    assert_eq!(ep.edge_label, "");
    assert_eq!(ep.rulers.len(), 3);
    assert_eq!(ep.rulers[0].edge_label, "bottom edge (x)");
    assert_eq!(ep.rulers[0].ticks.len(), 1);
    assert_eq!(ep.rulers[0].ticks[0].port, "inp");
    // Scaled independently to bottom edge's own max_abs (650), not left edge's 2000.
    assert!((ep.rulers[0].ticks[0].x - (160.0 - 82.0)).abs() < 1e-6);

    assert_eq!(ep.rulers[1].edge_label, "left edge (y)");
    assert_eq!(ep.rulers[1].ticks.len(), 1);
    assert_eq!(ep.rulers[1].ticks[0].port, "inn");
    assert!((ep.rulers[1].ticks[0].x - (160.0 + 82.0)).abs() < 1e-6);

    assert_eq!(ep.rulers[2].edge_label, "unspecified edge");
    assert_eq!(ep.rulers[2].ticks.len(), 1);
    assert_eq!(ep.rulers[2].ticks[0].port, "aux");

    assert!(ep.aria_label.contains("bottom edge (x): inp"));
    assert!(ep.aria_label.contains("left edge (y): inn"));
    assert!(ep.aria_label.contains("unspecified edge: aux"));
}
