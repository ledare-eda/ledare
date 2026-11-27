//! The types' figures in the page's data.

use buffa::{EnumValue, Message, MessageField};
use figure_rust_proto::ledare::measurements::{
    Axis, Curve, CurveKind, FieldPlace, Figure, Marker, Panel, Side,
};
use spec_fixtures::protocol::response::Outcome;
use spec_fixtures::protocol::{Response, Responses};

use crate::figures::{along, thinned};
use crate::testing::{Netlist, check, made_with};
use crate::{html, proto};

/// The figure of response/gain's call at condition `i`: its gain in dB
/// against frequency, the gain's field on its y axis.
fn figure(i: u32) -> Figure {
    let axis = |label: &str, unit: &str, log: bool| {
        MessageField::some(Axis {
            label: label.to_string(),
            unit: unit.to_string(),
            log,
            ..Default::default()
        })
    };
    Figure {
        panels: vec![Panel {
            x: axis("frequency", "Hz", true),
            y: axis("gain", "dB", false),
            curves: vec![Curve {
                name: "gain".to_string(),
                x: vec![1.0, 10.0, 100.0],
                y: vec![34.0 - f64::from(i), 20.0, 0.0],
                ..Default::default()
            }],
            markers: vec![Marker {
                x: 1.0,
                y: 34.0 - f64::from(i),
                label: "gain".to_string(),
                field: "gain".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        caption: "gain is the gain at the lowest frequency.".to_string(),
        fields: vec![FieldPlace {
            field: "gain".to_string(),
            panel: 0,
            axis: EnumValue::from(Side::Y),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn checked() -> proto::BenchView {
    let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
    let responses = Responses {
        responses: (0..3)
            .map(|i| Response {
                id: format!("response/{i}/gain/0"),
                outcome: Some(Outcome::Figure(Box::new(figure(i)))),
                ..Default::default()
            })
            .chain([Response {
                id: "response/3/gain/0".to_string(),
                outcome: Some(Outcome::Error("Traceback\nValueError: no gain".to_string())),
                ..Default::default()
            }])
            .collect(),
        ..Default::default()
    };
    found.figures = vec![responses.encode_to_vec()];
    made_with(Some(found), None)
}

#[test]
fn a_calls_figure_is_its_types_by_its_test_condition_and_measure() {
    let view = checked();
    let figures = &view.schematic.as_option().expect("results").figures;
    assert_eq!(figures.len(), 4);
    assert_eq!(
        (
            figures[1].test.as_str(),
            figures[1].condition,
            figures[1].measure.as_str()
        ),
        ("response", 1, "gain")
    );
    assert_eq!(figures[1].figure.as_option(), Some(&figure(1)));
    assert_eq!(figures[3].error, "ValueError: no gain");
    let page = html::render(&view, &html::Options::default(), true, "results");
    assert!(page.contains("\"fg\":{\"ax\":["));
    // Its frame, which the calls of its type share, written once.
    let frame = "{\"sx\":0,\"cap\":\"gain is the gain at the lowest frequency.\",\"f\":[[\"gain\",0,\"y\"]],\"a\":[";
    assert_eq!(page.matches(frame).count(), 1);
    assert!(page.contains("\"response/1/gain\":{\"e\":\"\",\"h\":0,\"p\":["));
    assert!(page.contains("\"m\":[[1,33,\"gain\",\"gain\"]]"));
    assert!(page.contains("\"response/3/gain\":{\"e\":\"ValueError: no gain\"}"));
}

#[test]
fn a_line_that_judges_a_placed_field_bare_has_its_limit_on_the_axis() {
    let view = checked();
    let page = html::render(&view, &html::Options::default(), true, "results");
    // gain.gain at least 30 dB, at each condition but the last, which
    // has no measurement, nor a figure: on its place, the first panel's y
    // axis.
    assert!(
        page.contains(",\"fl\":{\"m\":\"gain\",\"f\":\"gain\",\"at\":[[[0,\"y\",30,null]],[[0,\"y\",30,null]],[[0,\"y\",30,null]],[]]}"),
        "{page}"
    );
    // high reads a field that no figure places; spread is a statistic.
    let high = &page[page.find("\"l\":\"high\"").expect("high")..];
    assert!(!high[..high.find("]}").expect("its end")].contains("\"fl\""));
}

#[test]
fn past_its_size_target_a_page_keeps_saved_curves_only_of_calls_without_a_figure() {
    let mut view = checked();
    let results = view.schematic.as_option_mut().expect("results");
    let call = |condition: u32, measure: &str| proto::CallCurves {
        test: "response".to_string(),
        condition,
        measure: measure.to_string(),
        ..Default::default()
    };
    results.curves = MessageField::some(proto::Curves {
        calls: vec![call(0, "gain"), call(0, "other")],
        ..Default::default()
    });
    let render = |target: usize| {
        let options = html::Options {
            size_target: Some(target),
            ..html::Options::default()
        };
        html::render(&view, &options, true, "results")
    };
    let whole = render(usize::MAX);
    assert!(whole.contains("\"response/0/gain\":{\"e\":\"\",\"a\":[]}"));
    let lean = render(1);
    assert!(!lean.contains("\"response/0/gain\":{\"e\":\"\",\"a\":[]}"));
    assert!(lean.contains("\"response/0/other\":{\"e\":\"\",\"a\":[]}"));
    // The figures stay.
    assert!(lean.contains("\"response/0/gain\":{\"e\":\"\",\"h\":0"));
}

#[test]
fn a_curve_is_thinned_along_its_length() {
    // A gain against an output: most points where the output lingers,
    // a few where it sweeps fast through the peak.
    let mut x = Vec::new();
    let mut y = Vec::new();
    for i in 0..2000 {
        x.push(f64::from(i) * 1e-4);
        y.push(0.0);
    }
    for i in 0..40 {
        x.push(0.2 + f64::from(i) * 0.04);
        y.push(100.0 - (f64::from(i) - 20.0).abs() * 5.0);
    }
    let n = x.len();
    let kept = along(&x, &y, 300);
    assert!(kept.len() <= 302, "{}", kept.len());
    assert_eq!((kept[0], kept[kept.len() - 1]), (0, n - 1));
    // The peak and most of the fast stretch's points survive.
    assert!(kept.contains(&(2000 + 20)));
    assert!(kept.iter().filter(|&&i| i >= 2000).count() >= 30);
    assert_eq!(along(&[1.0, 2.0], &[3.0, 4.0], 300), vec![0, 1]);
}

#[test]
fn an_evenly_spaced_sweep_is_thinned_alike_at_every_condition() {
    // An AC sweep's 201 frequencies, 20 a decade: every condition's
    // curve keeps the same points, so that they share their abscissae.
    let x: Vec<f64> = (0..201).map(|i| 10f64.powf(f64::from(i) / 20.0)).collect();
    let one: Vec<f64> = x.iter().map(|f| -f.log10()).collect();
    let two: Vec<f64> = x.iter().map(|f| (f.log10() * 3.0).sin()).collect();
    let kept = thinned(&x, &one, 120);
    assert_eq!(kept, thinned(&x, &two, 120));
    assert_eq!((kept.len(), kept[0], kept[119]), (120, 0, 200));
    // A transient's uneven steps: along its length, as `along` keeps.
    let t: Vec<f64> = (0..400).map(|i| f64::from(i * i)).collect();
    let y: Vec<f64> = t.iter().map(|v| v.sqrt()).collect();
    assert_eq!(thinned(&t, &y, 120), along(&t, &y, 120));
}

// A figure's curve's values as the page's script decodes them
// (js/data.mjs, `valuesOf`; data_test.mjs decodes this same text).
#[test]
fn a_figures_values_are_uint16_between_their_ends_or_one_number() {
    assert_eq!(super::quantized(&[0.0, 0.5, 1.0]), "\"q\",0,1,\"AAD/f/7/\"");
    // A gap stays one: 65535.
    assert_eq!(
        super::quantized(&[0.0, f64::NAN, 1.0]),
        "\"q\",0,1,\"AAD///7/\""
    );
    assert_eq!(super::quantized(&[2.5, 2.5]), "\"c\",2.5");
    assert_eq!(super::quantized(&[f64::NAN]), "\"c\",null");
    // One value with gaps keeps its gaps: no constant fills them.
    assert_eq!(
        super::quantized(&[2.5, f64::NAN, 2.5]),
        "\"q\",2.5,2.5,\"AAD//wAA\""
    );
}

#[test]
fn a_type_that_shows_nothing_gives_its_calls_no_figure_and_an_errored_show_its_sentence() {
    let view = checked();
    let results = view.schematic.as_option().expect("results");
    // `nominal`'s calls, whose type answered no show, have none.
    assert!(results.figures.iter().all(|f| f.test != "nominal"));
    // The show that raised: its call, its error's last line, no figure.
    let errored = results
        .figures
        .iter()
        .find(|f| f.test == "response" && f.condition == 3)
        .expect("its call");
    assert!(errored.figure.as_option().is_none());
    assert_eq!(errored.error, "ValueError: no gain");
}

#[test]
fn a_discrete_points_curve_is_tagged_p_and_a_line_curve_stays_untagged() {
    let mut shown = figure(0);
    shown.panels[0].curves.push(Curve {
        name: "codes".to_string(),
        x: vec![0.0, 1.0, 2.0],
        y: vec![0.0, 0.5, 1.0],
        kind: EnumValue::from(CurveKind::POINTS),
        ..Default::default()
    });
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "transfer".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    assert!(out.contains("[\"gain\",0,\"q\","), "{out}");
    assert!(
        out.contains("[\"codes\",1,\"p\",\"q\",0,1,\"AAD/f/7/\"]"),
        "{out}"
    );
}

#[test]
fn a_long_discrete_points_series_is_never_thinned() {
    let n = 256usize;
    let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let ys: Vec<f64> = (0..n).map(|i| (i as f64) / 255.0).collect();
    let mut shown = figure(0);
    shown.panels[0].curves = vec![
        Curve {
            name: "continuous".to_string(),
            x: xs.clone(),
            y: ys.clone(),
            ..Default::default()
        },
        Curve {
            name: "codes".to_string(),
            x: xs,
            y: ys,
            kind: EnumValue::from(CurveKind::POINTS),
            ..Default::default()
        },
    ];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "transfer".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    // Extract the two abscissa base64 entries from `"ax":[...]`: first is the
    // thinned continuous curve (MOST_POINTS = 120 floats = 480 bytes = 640 b64),
    // second is the unthinned discrete points series (256 floats = 1024 bytes = 1368 b64).
    let ax_start = out.find("\"ax\":[").expect("ax") + 6;
    let ax_end = ax_start + out[ax_start..].find(']').expect("ax end");
    let ax_items: Vec<&str> = out[ax_start..ax_end]
        .split(',')
        .map(|s| s.trim_matches('"'))
        .collect();
    assert_eq!(ax_items.len(), 2, "{ax_items:?}");
    assert_eq!(ax_items[0].len(), (super::MOST_POINTS * 4).div_ceil(3) * 4);
    assert_eq!(ax_items[1].len(), (n * 4).div_ceil(3) * 4);
}

#[test]
fn a_collection_member_marker_keeps_its_key_as_the_seventh_entry() {
    let mut shown = figure(0);
    shown.panels[0].markers = vec![
        Marker {
            x: 1.0,
            y: 34.0,
            label: "gain".to_string(),
            field: "gain".to_string(),
            ..Default::default()
        },
        Marker {
            x: 3.5,
            y: 0.02,
            label: "dnl_3_4".to_string(),
            field: "linearity".to_string(),
            key: Some("dnl_3_4".to_string()),
            ..Default::default()
        },
        Marker {
            x: 0.0,
            y: 0.0,
            label: "empty".to_string(),
            field: "linearity".to_string(),
            key: Some(String::new()),
            ..Default::default()
        },
        Marker {
            x: 2.0,
            y: 1.0,
            label: "rate".to_string(),
            field: "rates".to_string(),
            value: Some(10.0),
            unit: "V/us".to_string(),
            key: Some("2".to_string()),
            ..Default::default()
        },
    ];
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "transfer".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(shown),
            ..Default::default()
        }],
        &[],
        &mut out,
    );
    assert!(
        out.contains("\"m\":[[1,34,\"gain\",\"gain\"],[3.5,0.02,\"dnl_3_4\",\"linearity\",null,\"\",\"dnl_3_4\"],[0,0,\"empty\",\"linearity\",null,\"\",\"\"],[2,1,\"rate\",\"rates\",10,\"V/µs\",\"2\"]]"),
        "{out}"
    );
}

#[test]
fn dropped_figure_places_are_shared_by_panel_and_axis() {
    let placed = |condition: u32, unit: &str| proto::CallFigurePlaces {
        test: "transfer".to_string(),
        condition,
        measure: "curve".to_string(),
        fields: vec![
            proto::PlacedField {
                field: "linearity".to_string(),
                panel: 1,
                axis: EnumValue::from(Side::Y),
                on: MessageField::some(Axis {
                    label: "linearity".to_string(),
                    unit: "LSB".to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            proto::PlacedField {
                field: "dnl".to_string(),
                panel: 1,
                axis: EnumValue::from(Side::Y),
                on: MessageField::some(Axis {
                    label: "linearity".to_string(),
                    unit: "LSB".to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            proto::PlacedField {
                field: "input_voltage".to_string(),
                panel: 3,
                axis: EnumValue::from(Side::Y),
                on: MessageField::some(Axis {
                    label: "reference input voltage".to_string(),
                    unit: unit.to_string(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut out = String::new();
    super::json(
        &[proto::CallFigure {
            test: "transfer".to_string(),
            condition: 0,
            measure: "curve".to_string(),
            figure: MessageField::some(figure(0)),
            ..Default::default()
        }],
        &[placed(1, "V"), placed(2, "V"), placed(3, "mV")],
        &mut out,
    );
    // Conditions 1 and 2 share place-set 0 (deduplicating linearity & dnl on
    // panel 1 y); condition 3 gets place-set 1 (mV).
    assert!(
        out.contains("\"dp\":{\"p\":[[[1,\"y\",[\"linearity\",\"LSB\",0]],[3,\"y\",[\"reference input voltage\",\"V\",0]]],[[1,\"y\",[\"linearity\",\"LSB\",0]],[3,\"y\",[\"reference input voltage\",\"mV\",0]]]],\"c\":{\"transfer/curve\":[[0,[1,2]],[1,[3]]]}}"),
        "{out}"
    );
}
