// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The results' JSON: a check's lines and cells, their units and limits.

use spec_report_rust_proto::ledare::spec_report::Netlist;

use crate::testing::*;
use crate::{html, summary};

#[test]
fn after_layout_the_page_holds_each_checks_lines_and_cells() {
    let view = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        Some(check(
            Netlist::EXTRACTED,
            "amp_0_extracted",
            [33.5, 29.0, 32.0],
        )),
    );
    let after = view.extracted.as_option().expect("after layout");
    assert_eq!(after.netlist, "extracted");
    let gain = &after.lines[0];
    assert!(!gain.passed);
    assert!(!gain.cells[1].passed);
    assert_eq!(gain.difference_unit, "dB");
    assert_eq!(gain.cells[1].unit_margin, -1.0);
    let page = html::render(&view, &html::Options::default(), true, "results");
    // The pane that the script draws the results in, and its data: each
    // check's lines, their limit in short, each cell's figures and margin
    // in the line's unit.
    assert!(page.contains("<div class=\"results\" tabindex=\"0\""));
    assert!(page.contains("\"s\":{\"lines\":[{\"t\":\"response\",\"l\":\"gain\",\"e\":\"gain\""));
    assert!(page.contains("\"x\":{\"lines\":[{\"t\":\"response\",\"l\":\"gain\""));
    assert!(page.contains("\"lim\":\"≥ 30 dB\""));
    assert!(page.contains(
        "{\"v\":29,\"t\":\"29\",\"lo\":30,\"hi\":null,\"mg\":-1,\"mt\":\"\u{2212}1 dB\",\"rm\":null"
    ));
    // The page's texts are the reader's: a true minus sign in a condition's
    // name as in a margin.
    assert!(page.contains("[\"tt, \u{2212}40 °C\",\"tt\""));
    assert!(page.contains("{\"e\":\"the solver didn't converge\"}"));
    assert!(page.contains("\"err\":[[\"response\","));
    assert!(page.contains(",\"the solver didn't converge\"]]"));
    let text = summary::render(&view);
    assert!(text.contains(
        "Results after layout, extracted (amp_0_extracted): 0 of 2 expectations pass; 3 not checked"
    ));
    assert!(text.contains("      gain [dB]: 33.5 !29 32 -"));
}

#[test]
fn after_layout_a_lines_figures_are_in_the_unit_of_the_line_before_it() {
    // Before layout the largest value is 980 mV, after it 1.2 V: the page
    // writes both in mV, so that they stand on one scale.
    let view = made_with(
        Some(high_check(Netlist::SCHEMATIC, [0.9, 0.95, 0.98], [0.8; 3])),
        Some(high_check(Netlist::EXTRACTED, [1.2, 1.1, 1.05], [0.8; 3])),
    );
    let high = |results: Option<&crate::proto::Results>| {
        results
            .expect("results")
            .lines
            .iter()
            .find(|l| l.label == "high")
            .cloned()
            .expect("response/high")
    };
    assert_eq!(high(view.schematic.as_option()).unit, "mV");
    let after = high(view.extracted.as_option());
    assert_eq!(after.unit, "V");
    assert!((after.cells[0].unit_margin - 0.4).abs() < 1e-12);
    let page = html::render(&view, &html::Options::default(), true, "results");
    let x = &page[page
        .find("\"x\":{\"lines\":")
        .expect("after layout's lines")..];
    assert!(
        x.contains("\"u\":\"mV\",\"du\":\"mV\",\"lim\":\"≥ 800 mV\""),
        "{x}"
    );
    assert!(x.contains("\"t\":\"1200\""), "{x}");
    assert!(x.contains("\"mt\":\"+400 mV\""), "{x}");
}

#[test]
fn a_limit_that_differs_between_conditions_has_no_limit_in_short() {
    let view = made_with(
        Some(high_check(
            Netlist::SCHEMATIC,
            [0.9, 0.95, 0.98],
            [0.8, 0.85, 0.8],
        )),
        None,
    );
    let page = html::render(&view, &html::Options::default(), true, "results");
    assert!(page.contains("\"lim\":\"\""), "the limit varies");
    // Each cell keeps its own bound and its margin.
    assert!(page.contains("\"mt\":\"+100 mV\""));
    assert!(page.contains("\"mt\":\"+180 mV\""));
}

#[test]
fn a_tests_nominal_condition_is_the_runners_default_where_it_has_it() {
    let view = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let page = html::render(&view, &html::Options::default(), true, "results");
    // response runs tt and ss at -40 and 125 degC, none the nominal; nominal
    // runs it alone.
    let response = &page[page.find("\"response\":{\"c\":").expect("response")..];
    assert!(response.contains("],\"nom\":-1,"));
    let nominal = &page[page.find("\"nominal\":{\"c\":").expect("nominal")..];
    assert!(nominal.contains("],\"nom\":0,"));
}

#[test]
fn a_cells_evaluations_and_its_every_are_two_keys_of_its_data() {
    // A cell of `worst(...)` (current_dac's `current_budget`), whose
    // sentence the page writes as `ev`, and of several evaluations, which
    // it writes apart, so that neither reads as the other.
    let line = crate::proto::Line {
        test: "t".into(),
        label: "l".into(),
        checked: true,
        cells: vec![crate::proto::Cell {
            measured: true,
            value: 1.0,
            every: "the one nearest failing of 8, at [2]".into(),
            every_key: Some("2".into()),
            evaluations: vec![
                "1 A against ≤ 2 A, passes".into(),
                "1.5 A against ≤ 2 A, passes".into(),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut out = String::new();
    super::line_json(
        &crate::proto::BenchView::default(),
        &line,
        "",
        &Default::default(),
        &Default::default(),
        (0, 0),
        &mut out,
    );
    assert_eq!(out.matches("\"ev\":").count(), 1, "{out}");
    assert!(
        out.contains("\"ev\":\"the one nearest failing of 8, at [2]\""),
        "{out}"
    );
    assert!(out.contains("\"ek\":\"2\""), "{out}");
    assert!(
        out.contains("\"es\":[\"1 A against ≤ 2 A, passes\",\"1.5 A against ≤ 2 A, passes\"]"),
        "{out}"
    );
}

#[test]
fn a_cells_collection_reduction_is_a_key_of_its_data() {
    // A cell of a reduction across a collection, whose members that set
    // its value the page writes as `cr`, in the report's words; none of a
    // cell of another value.
    let cell = |reduced: &str| crate::proto::Cell {
        measured: true,
        value: 4.0,
        reduced: reduced.into(),
        ..Default::default()
    };
    let line = crate::proto::Line {
        test: "t".into(),
        label: "l".into(),
        checked: true,
        cells: vec![
            cell("the greatest-to-least ratio of 4, [outa] to [outc]"),
            cell(""),
        ],
        ..Default::default()
    };
    let mut out = String::new();
    super::line_json(
        &crate::proto::BenchView::default(),
        &line,
        "",
        &Default::default(),
        &Default::default(),
        (0, 0),
        &mut out,
    );
    assert_eq!(out.matches("\"cr\":").count(), 1, "{out}");
    assert!(
        out.contains("\"cr\":\"the greatest-to-least ratio of 4, [outa] to [outc]\""),
        "{out}"
    );
}

// A figure's field's axis, of each call: one condition's figure may write
// its axis in s, another's in ns, and each limit is drawn on its own.
mod places {
    use buffa::{EnumValue, MessageField};
    use figure_rust_proto::ledare::measurements::{Axis, FieldPlace, Figure, Panel, Side};

    use crate::proto;
    use crate::results_html::{field_limits, places};

    fn call(condition: u32, unit: &str) -> proto::CallFigure {
        proto::CallFigure {
            test: "t".into(),
            condition,
            measure: "step".into(),
            figure: MessageField::some(Figure {
                panels: vec![Panel {
                    x: MessageField::some(Axis {
                        label: "time".into(),
                        unit: unit.into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                fields: vec![FieldPlace {
                    field: "delay".into(),
                    panel: 0,
                    axis: EnumValue::from(Side::X),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn each_calls_limit_is_in_the_unit_of_the_axis_that_it_is_drawn_on() {
        let dropped = proto::CallFigurePlaces {
            test: "t".into(),
            condition: 2,
            measure: "step".into(),
            fields: vec![proto::PlacedField {
                field: "delay".into(),
                panel: 0,
                axis: EnumValue::from(Side::X),
                on: MessageField::some(Axis {
                    label: "time".into(),
                    unit: "us".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let results = proto::Results {
            figures: vec![call(0, "s"), call(1, "ns")],
            dropped_figure_places: vec![dropped],
            ..Default::default()
        };
        let found = places(&results);
        let unit = |condition: u32| {
            found
                .get(&("t".into(), condition, "step".into(), "delay".into()))
                .map(|p| {
                    p.iter()
                        .map(|p| (p.panel, p.side, p.unit.as_str()))
                        .collect::<Vec<_>>()
                })
        };
        assert_eq!(unit(0), Some(vec![(0, "x", "s")]));
        assert_eq!(unit(1), Some(vec![(0, "x", "ns")]));
        assert_eq!(unit(2), Some(vec![(0, "x", "us")]));
        assert_eq!(unit(3), None);
        // A 10 ns limit of a line in ns: 1e-8 on the first's axis (s), 10 on
        // the second's (ns), 0.01 on the dropped figure's axis (us), and none
        // of condition 3 which placed no field at all.
        let cell = |condition: u32| proto::Cell {
            condition,
            measured: true,
            high: Some(10.0),
            ..Default::default()
        };
        let line = proto::Line {
            test: "t".into(),
            unit: "ns".into(),
            cells: vec![cell(0), cell(1), cell(2), cell(3)],
            ..Default::default()
        };
        let cells = field_limits(&line, "ns", &found, "step", "delay", None).expect("limits");
        assert_eq!(cells[1], [(0, "x", None, Some(10.0))]);
        let (panel, side, low, high) = cells[0][0];
        assert_eq!((panel, side, low), (0, "x", None));
        assert!((high.unwrap() - 1e-8).abs() < 1e-20);
        let (panel, side, low, high) = cells[2][0];
        assert_eq!((panel, side, low), (0, "x", None));
        assert!((high.unwrap() - 0.01).abs() < 1e-15);
        assert!(cells[3].is_empty());
    }

    #[test]
    fn a_figure_in_db_of_a_converted_field_stands_where_the_fields_own_would() {
        use crate::results_html::field_figure;
        use quantity::evaluator::Decibels;
        let (amplitude, power) = (Decibels::Amplitude, Decibels::Power);
        // Of a gain in V/V on an axis of its dB, amplitude_db's figure is
        // the field's level, to the bit, and power_db's twice it; of a power
        // ratio, half and the same.
        assert_eq!(field_figure(54.2, amplitude, "V/V", "dB"), Some(54.2));
        assert_eq!(field_figure(30.0, power, "V/V", "dB"), Some(60.0));
        assert_eq!(field_figure(30.0, amplitude, "W/W", "dB"), Some(15.0));
        assert_eq!(field_figure(30.0, power, "W/W", "dB"), Some(30.0));
        assert_eq!(field_figure(30.0, amplitude, "mV/V", "dB"), Some(30.0));
        // On an axis of the field's own unit, the ratio, as its unit has it.
        let near = |found: Option<f64>, wanted: f64| {
            let found = found.expect("a place");
            assert!((found - wanted).abs() <= 1e-12 * wanted, "{found} {wanted}");
        };
        near(field_figure(40.0, amplitude, "V/V", "V/V"), 100.0);
        near(field_figure(20.0, power, "V/V", "V/V"), 100.0);
        near(field_figure(40.0, amplitude, "mV/V", "mV/V"), 100_000.0);
        // On a linear axis in another spelling of the field's dimension, the
        // ratio that the conversion names, in the axis's unit: 40 dB of a
        // gain's amplitude is 100 on an axis in W/W too.
        near(field_figure(40.0, amplitude, "V/V", "W/W"), 100.0);
        near(field_figure(20.0, power, "V/V", "W/W"), 100.0);
        near(field_figure(40.0, amplitude, "W/W", "%"), 10_000.0);
        // Of a field whose unit has no level, the ratio of the conversion.
        near(field_figure(20.0, amplitude, "1", "%"), 1000.0);
        near(field_figure(20.0, power, "F/F", "F/F"), 100.0);
        // None on an axis that the field's figure doesn't convert to, nor of
        // a field of no unit that the line knows.
        assert_eq!(field_figure(20.0, amplitude, "1", "dB"), None);
        assert_eq!(field_figure(20.0, amplitude, "", "dB"), None);
    }

    #[test]
    fn a_bare_limit_of_no_dimension_stands_on_a_db_axis_where_the_fields_figure_would() {
        // A gain in V/V that its type draws on an axis in dB, at 20 log10,
        // held as it is to a least of 100, which a limit may write in V/V,
        // W/W or %, as like units cancel: each stands at 40 dB, as the
        // field's spelling says, and on an axis in the field's own unit at
        // 100.
        let mut gain = call(0, "dB");
        gain.measure = "response".into();
        let figure = gain.figure.as_option_mut().expect("a figure");
        figure.fields[0].field = "gain".into();
        figure.panels.push(Panel {
            x: MessageField::some(Axis {
                label: "gain".into(),
                unit: "V/V".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        figure.fields.push(FieldPlace {
            field: "gain".into(),
            panel: 1,
            axis: EnumValue::from(Side::X),
            ..Default::default()
        });
        let found = places(&proto::Results {
            figures: vec![gain],
            ..Default::default()
        });
        for (limit, unit) in [(100.0, "V/V"), (100.0, "W/W"), (10_000.0, "%")] {
            let line = proto::Line {
                test: "t".into(),
                unit: unit.into(),
                field_unit: "V/V".into(),
                cells: vec![proto::Cell {
                    condition: 0,
                    measured: true,
                    low: Some(limit),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let cells =
                field_limits(&line, unit, &found, "response", "gain", None).expect("limits");
            let low = |place: usize| cells[0][place].2.expect("a bound");
            assert!((low(0) - 40.0).abs() < 1e-12, "{unit}: {}", low(0));
            assert!((low(1) - 100.0).abs() < 1e-12, "{unit}: {}", low(1));
        }
    }

    #[test]
    fn a_bare_limit_of_a_ratios_density_stands_on_a_density_axis_where_the_fields_figure_would() {
        // A power gain per hertz in (W/W)/Hz that its type draws on an axis
        // in dB/Hz, at 10 log10, held as it is to a least of 100 per hertz,
        // which a limit may write in (W/W)/Hz, (V/V)/Hz or 1/Hz, as like
        // units cancel: each stands at 20 dB/Hz, as the field's spelling
        // says, and on an axis in the field's own unit at 100.
        let mut density = call(0, "dB/Hz");
        density.measure = "noise".into();
        let figure = density.figure.as_option_mut().expect("a figure");
        figure.fields[0].field = "gain_density".into();
        figure.panels.push(Panel {
            x: MessageField::some(Axis {
                label: "gain density".into(),
                unit: "(W/W)/Hz".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        figure.fields.push(FieldPlace {
            field: "gain_density".into(),
            panel: 1,
            axis: EnumValue::from(Side::X),
            ..Default::default()
        });
        let found = places(&proto::Results {
            figures: vec![density],
            ..Default::default()
        });
        for unit in ["(W/W)/Hz", "(V/V)/Hz", "1/Hz"] {
            let line = proto::Line {
                test: "t".into(),
                unit: unit.into(),
                field_unit: "(W/W)/Hz".into(),
                cells: vec![proto::Cell {
                    condition: 0,
                    measured: true,
                    low: Some(100.0),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let cells =
                field_limits(&line, unit, &found, "noise", "gain_density", None).expect("limits");
            let low = |place: usize| cells[0][place].2.expect("a bound");
            assert!((low(0) - 20.0).abs() < 1e-12, "{unit}: {}", low(0));
            assert!((low(1) - 100.0).abs() < 1e-12, "{unit}: {}", low(1));
        }
    }

    #[test]
    fn a_field_placed_on_two_panels_has_its_limit_in_each_ones_unit() {
        // One call's figure places `delay` across in ns on its first panel
        // and up in us on its second.
        let mut two = call(0, "ns");
        let figure = two.figure.as_option_mut().expect("a figure");
        figure.panels.push(Panel {
            y: MessageField::some(Axis {
                label: "delay".into(),
                unit: "us".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        figure.fields.push(FieldPlace {
            field: "delay".into(),
            panel: 1,
            axis: EnumValue::from(Side::Y),
            ..Default::default()
        });
        let found = places(&proto::Results {
            figures: vec![two],
            ..Default::default()
        });
        let line = proto::Line {
            test: "t".into(),
            unit: "ns".into(),
            cells: vec![proto::Cell {
                condition: 0,
                measured: true,
                low: Some(500.0),
                ..Default::default()
            }],
            ..Default::default()
        };
        let cells = field_limits(&line, "ns", &found, "step", "delay", None).expect("limits");
        assert_eq!(
            cells[0],
            [(0, "x", Some(500.0), None), (1, "y", Some(0.5), None)]
        );
    }

    #[test]
    fn each_and_worst_over_a_placed_collection_carry_limits_and_member_key() {
        use buffa::Message;
        use measurement_rust_proto::ledare::{Condition, Every, Limit, Measurement, limit};
        use spec_fixtures::protocol::response::Outcome;
        use spec_fixtures::protocol::{Response, Responses};
        use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

        // Spec on the tests' bench judging ProbeResult.linearity (a repeated
        // Quantity) with each(...), worst(...), and an expression over Monte Carlo.
        let spec: &'static str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "codes": test(
            measures = [gain := bench().gain],
            expect = [
                at_most(each(gain.linearity), q("0.05 1"), label = "code_{}"),
                at_most(worst(gain.linearity), q("0.08 1"), label = "all_codes"),
            ],
        ),
        "mismatch": test(
            measures = [gains := monte_carlo(bench().gain, samples = 2)],
            expect = [
                at_most(each(3 * sigma(gains.linearity)), q("0.2 1"), label = "{}_3sigma"),
            ],
        ),
    },
)
"#;
        let measurement = |test: &str, label: &str, value: f64, at_most: f64| Measurement {
            test: format!("test_{test}"),
            label: label.into(),
            condition: MessageField::some(Condition {
                corner: "tt".into(),
                temperature: MessageField::some(crate::testing::q(27.0, "degC")),
                vdd: MessageField::some(crate::testing::q(1.8, "V")),
                ..Default::default()
            }),
            value,
            unit: "1".into(),
            limit: MessageField::some(Limit {
                kind: Some(limit::Kind::AtMost(at_most)),
                ..Default::default()
            }),
            passed: value <= at_most,
            margin: at_most - value,
            no_relative_margin: true,
            quantity: true,
            ..Default::default()
        };
        let mut all_codes = measurement("codes", "all_codes", 0.02, 0.08);
        all_codes.every = MessageField::some(Every {
            count: 2,
            key: "1".into(),
            ..Default::default()
        });
        let rows = [
            measurement("codes", "code_0", 0.01, 0.05),
            measurement("codes", "code_1", 0.02, 0.05),
            all_codes,
            measurement("mismatch", "0_3sigma", 0.03, 0.2),
        ];
        let summaries = rows
            .iter()
            .map(|m| ExpectationSummary {
                test: m.test.clone(),
                label: m.label.clone(),
                passed: true,
                evaluations: 1,
                worst: MessageField::some(m.clone()),
                ..Default::default()
            })
            .collect();
        let report = SpecReport {
            block: "//test:amp".into(),
            pdk: "test".into(),
            module: "amp_0".into(),
            netlist: EnumValue::from(crate::testing::Netlist::SCHEMATIC),
            expectations: summaries,
            measurements: rows.to_vec(),
            ..Default::default()
        };
        let shown = Figure {
            panels: vec![Panel {
                x: MessageField::some(Axis {
                    label: "code".into(),
                    unit: "1".into(),
                    ..Default::default()
                }),
                y: MessageField::some(Axis {
                    label: "linearity".into(),
                    unit: "1".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            fields: vec![FieldPlace {
                field: "linearity".into(),
                panel: 0,
                axis: EnumValue::from(Side::Y),
                ..Default::default()
            }],
            ..Default::default()
        };
        let figures = Responses {
            responses: vec![Response {
                id: "codes/0/gain/0".into(),
                outcome: Some(Outcome::Figure(Box::new(shown))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let check = crate::results::Check {
            reports: vec![report],
            extracted: crate::testing::extracted(vec![
                (
                    "codes/0/gain/0",
                    crate::testing::probe_result(30.0, 1.0, &[0.01, 0.02]),
                ),
                (
                    "mismatch/0/gains/0",
                    crate::testing::probe_result(30.0, 1.0, &[0.01, 0.02]),
                ),
                (
                    "mismatch/0/gains/1",
                    crate::testing::probe_result(30.0, 1.0, &[0.02, 0.03]),
                ),
            ]),
            pool: None,
            figures: vec![figures.encode_to_vec()],
            block_under_test: None,
        };
        let view = crate::testing::made_of(spec, Some(check), None).expect("view");
        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        // each(gain.linearity): bf, member key mk, and placed limit fl.
        let slice = |label: &str| {
            let start = page.find(&format!("\"l\":\"{label}\"")).expect(label);
            let rest = &page[start..];
            let end = rest
                .find("},{\"t\":")
                .or_else(|| rest.find("],\"smp\":"))
                .unwrap();
            &rest[..end]
        };
        let code0 = slice("code_0");
        assert!(code0.contains("\"bf\":[\"gain\",\"linearity\"]"), "{code0}");
        assert!(code0.contains("\"mk\":\"0\""), "{code0}");
        assert!(
            code0.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"linearity\",\"at\":[[[0,\"y\",null,0.05]]]}"
            ),
            "{code0}"
        );
        let code1 = slice("code_1");
        assert!(code1.contains("\"mk\":\"1\""), "{code1}");
        // worst(gain.linearity): bf, placed limit fl, and cell-level judged key ek (no line mk).
        let all = slice("all_codes");
        assert!(all.contains("\"bf\":[\"gain\",\"linearity\"]"), "{all}");
        assert!(!all.contains("\"mk\":"), "{all}");
        assert!(all.contains("\"ek\":\"1\""), "{all}");
        assert!(
            all.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"linearity\",\"at\":[[[0,\"y\",null,0.08]]]}"
            ),
            "{all}"
        );
        // Expression over collection (each(3 * sigma(...))): neither bf, mk nor fl.
        let spread = slice("0_3sigma");
        assert!(!spread.contains("\"bf\":"), "{spread}");
        assert!(!spread.contains("\"mk\":"), "{spread}");
        assert!(!spread.contains("\"fl\":"), "{spread}");
    }

    #[test]
    fn an_empty_collection_key_is_kept_on_each_and_worst_lines() {
        let view = crate::proto::BenchView {
            tests: vec![crate::proto::Test {
                name: "t".into(),
                expectations: vec![
                    crate::proto::Expectation {
                        label: "code_{}".into(),
                        value: "each(g.m)".into(),
                        measures: vec!["g".into()],
                        ..Default::default()
                    },
                    crate::proto::Expectation {
                        label: "all".into(),
                        value: "worst(g.m)".into(),
                        measures: vec!["g".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let each_line = crate::proto::Line {
            test: "t".into(),
            label: "code_".into(),
            expectation: "code_{}".into(),
            key: Some(String::new()),
            checked: true,
            cells: vec![crate::proto::Cell {
                measured: true,
                value: 1.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut out = String::new();
        super::super::line_json(
            &view,
            &each_line,
            "",
            &Default::default(),
            &Default::default(),
            (0, 0),
            &mut out,
        );
        assert!(out.contains("\"mk\":\"\""), "{out}");

        let every_line = crate::proto::Line {
            test: "t".into(),
            label: "all".into(),
            expectation: "all".into(),
            checked: true,
            cells: vec![crate::proto::Cell {
                measured: true,
                value: 1.0,
                every: "the one nearest failing of 1, at []".into(),
                every_key: Some(String::new()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut out2 = String::new();
        super::super::line_json(
            &view,
            &every_line,
            "",
            &Default::default(),
            &Default::default(),
            (0, 0),
            &mut out2,
        );
        assert!(out2.contains("\"ek\":\"\""), "{out2}");
    }

    #[test]
    fn dotted_map_of_messages_and_sliced_list_carry_limits_keys_and_dropped_places() {
        use buffa::Message;
        use measurement_rust_proto::ledare::{Condition, Every, Limit, Measurement, limit};
        use spec_fixtures::protocol::response::Outcome;
        use spec_fixtures::protocol::{Response, Responses};
        use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

        // Spec judging a map of messages (`each(gain.outputs.low)`,
        // `each(gain.outputs.high)`) and a sliced list (`worst(gain.linearity[1:])`),
        // across two conditions so condition 1 can test dropped_figure_places (`fg.dp`).
        let spec: &'static str = r#"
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
                at_least(each(gain.outputs.high), q("2.4 V"), label = "highest_{}"),
                at_most(worst(gain.linearity[1:]), q("0.05 1"), label = "dnl"),
            ],
        ),
    },
)
"#;
        let measurement =
            |corner: &str, label: &str, value: f64, unit: &str, kind: limit::Kind, margin: f64| {
                Measurement {
                    test: "test_range".into(),
                    label: label.into(),
                    condition: MessageField::some(Condition {
                        corner: corner.into(),
                        temperature: MessageField::some(crate::testing::q(27.0, "degC")),
                        vdd: MessageField::some(crate::testing::q(1.8, "V")),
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
                    ..Default::default()
                }
            };
        let mut dnl_tt = measurement("tt", "dnl", 0.02, "1", limit::Kind::AtMost(0.05), 0.03);
        dnl_tt.every = MessageField::some(Every {
            count: 2,
            key: "2".into(),
            ..Default::default()
        });
        let mut dnl_ss = measurement("ss", "dnl", 0.01, "1", limit::Kind::AtMost(0.05), 0.04);
        dnl_ss.every = MessageField::some(Every {
            count: 2,
            key: "1".into(),
            ..Default::default()
        });
        let rows = vec![
            measurement(
                "tt",
                "compliance_outa",
                0.25,
                "V",
                limit::Kind::AtMost(0.6),
                0.35,
            ),
            measurement(
                "ss",
                "compliance_outa",
                0.28,
                "V",
                limit::Kind::AtMost(0.6),
                0.32,
            ),
            measurement(
                "tt",
                "compliance_outb",
                0.24,
                "V",
                limit::Kind::AtMost(0.6),
                0.36,
            ),
            measurement(
                "ss",
                "compliance_outb",
                0.27,
                "V",
                limit::Kind::AtMost(0.6),
                0.33,
            ),
            measurement(
                "tt",
                "highest_outa",
                3.1,
                "V",
                limit::Kind::AtLeast(2.4),
                0.7,
            ),
            measurement(
                "ss",
                "highest_outa",
                3.0,
                "V",
                limit::Kind::AtLeast(2.4),
                0.6,
            ),
            measurement(
                "tt",
                "highest_outb",
                3.05,
                "V",
                limit::Kind::AtLeast(2.4),
                0.65,
            ),
            measurement(
                "ss",
                "highest_outb",
                2.95,
                "V",
                limit::Kind::AtLeast(2.4),
                0.55,
            ),
            dnl_tt,
            dnl_ss,
        ];
        let mut summaries = Vec::new();
        for label in [
            "compliance_outa",
            "compliance_outb",
            "highest_outa",
            "highest_outb",
            "dnl",
        ] {
            let worst = rows
                .iter()
                .filter(|m| m.label == label)
                .min_by(|a, b| a.margin.total_cmp(&b.margin))
                .cloned()
                .unwrap();
            summaries.push(ExpectationSummary {
                test: "test_range".into(),
                label: label.into(),
                passed: true,
                evaluations: 2,
                worst: MessageField::some(worst),
                ..Default::default()
            });
        }
        let report = SpecReport {
            block: "//test:amp".into(),
            pdk: "test".into(),
            module: "amp_0".into(),
            netlist: EnumValue::from(crate::testing::Netlist::SCHEMATIC),
            expectations: summaries,
            measurements: rows,
            ..Default::default()
        };
        let shown = Figure {
            panels: vec![
                Panel {
                    x: MessageField::some(Axis {
                        label: "output voltage".into(),
                        unit: "V".into(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "current / nominal".into(),
                        unit: "A/A".into(),
                        ..Default::default()
                    }),
                    curves: vec![
                        figure_rust_proto::ledare::measurements::Curve {
                            name: "outa".into(),
                            x: vec![0.0, 1.0],
                            y: vec![0.9, 1.0],
                            collection: "outputs".into(),
                            key: Some("outa".into()),
                            ..Default::default()
                        },
                        figure_rust_proto::ledare::measurements::Curve {
                            name: "outb".into(),
                            x: vec![0.0, 1.0],
                            y: vec![0.85, 1.0],
                            collection: "outputs".into(),
                            key: Some("outb".into()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                Panel {
                    x: MessageField::some(Axis {
                        label: "code".into(),
                        unit: "1".into(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "linearity".into(),
                        unit: "1".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ],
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
        let figures = Responses {
            responses: vec![
                Response {
                    id: "range/0/gain/0".into(),
                    outcome: Some(Outcome::Figure(Box::new(shown.clone()))),
                    ..Default::default()
                },
                Response {
                    id: "range/1/gain/0".into(),
                    outcome: Some(Outcome::Figure(Box::new(shown))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let check = crate::results::Check {
            reports: vec![report],
            extracted: crate::testing::extracted(vec![
                (
                    "range/0/gain/0",
                    crate::testing::probe_result_with_outputs(
                        30.0,
                        1.0,
                        &[0.0, 0.01, 0.02],
                        &[("outa", 0.25, 3.1), ("outb", 0.24, 3.05)],
                    ),
                ),
                (
                    "range/1/gain/0",
                    crate::testing::probe_result_with_outputs(
                        30.0,
                        1.0,
                        &[0.0, 0.01, 0.005],
                        &[("outa", 0.28, 3.0), ("outb", 0.27, 2.95)],
                    ),
                ),
            ]),
            pool: None,
            figures: vec![figures.encode_to_vec()],
            block_under_test: None,
        };
        let mut view = crate::testing::made_of(spec, Some(check), None).expect("view");
        // Simulate budget drop on condition 1: remove its figure and keep its
        // placed axes in dropped_figure_places (as fill.rs does).
        let results = view.schematic.as_option_mut().expect("schematic");
        assert_eq!(results.figures.len(), 2);
        let dropped = results.figures.pop().unwrap();
        let fig = dropped.figure.as_option().unwrap();
        let dropped_fields = fig
            .fields
            .iter()
            .map(|p| {
                let panel = &fig.panels[p.panel as usize];
                let axis = if p.axis.as_known() == Some(Side::X) {
                    panel.x.as_option().unwrap()
                } else {
                    panel.y.as_option().unwrap()
                };
                crate::proto::PlacedField {
                    field: p.field.clone(),
                    panel: p.panel,
                    axis: p.axis,
                    on: MessageField::some(axis.clone()),
                    ..Default::default()
                }
            })
            .collect();
        results
            .dropped_figure_places
            .push(crate::proto::CallFigurePlaces {
                test: dropped.test,
                condition: dropped.condition,
                measure: dropped.measure,
                fields: dropped_fields,
                ..Default::default()
            });

        // Verify judged_dimension resolved the dotted map-of-messages path (`outputs.low`: "V",
        // scaled to "mV" for 0.25..0.28 V; `outputs.high`: "V" for 2.95..3.1 V)
        // and the sliced list (`linearity[1:]`: "1").
        let line_of = |label: &str| {
            results
                .lines
                .iter()
                .find(|l| l.label == label)
                .expect(label)
        };
        assert_eq!(line_of("compliance_outa").unit, "mV");
        assert_eq!(line_of("highest_outb").unit, "V");
        assert_eq!(line_of("dnl").unit, "1");

        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        let slice = |label: &str| {
            let start = page.find(&format!("\"l\":\"{label}\"")).expect(label);
            let rest = &page[start..];
            let end = rest
                .find("},{\"t\":")
                .or_else(|| rest.find("],\"smp\":"))
                .unwrap();
            &rest[..end]
        };
        let comp_a = slice("compliance_outa");
        assert!(
            comp_a.contains("\"bf\":[\"gain\",\"outputs.low\"]"),
            "{comp_a}"
        );
        assert!(comp_a.contains("\"mk\":\"outa\""), "{comp_a}");
        assert!(comp_a.contains("\"mc\":\"outputs\""), "{comp_a}");
        // Both kept condition 0 and dropped condition 1 keep their x-axis limit.
        assert!(
            comp_a.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"outputs.low\",\"at\":[[[0,\"x\",null,0.6]],[[0,\"x\",null,0.6]]]}"
            ),
            "{comp_a}"
        );
        let high_b = slice("highest_outb");
        assert!(
            high_b.contains("\"bf\":[\"gain\",\"outputs.high\"]"),
            "{high_b}"
        );
        assert!(high_b.contains("\"mk\":\"outb\""), "{high_b}");
        assert!(high_b.contains("\"mc\":\"outputs\""), "{high_b}");
        assert!(
            high_b.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"outputs.high\",\"at\":[[[0,\"x\",2.4,null]],[[0,\"x\",2.4,null]]]}"
            ),
            "{high_b}"
        );
        let dnl = slice("dnl");
        assert!(dnl.contains("\"bf\":[\"gain\",\"linearity\"]"), "{dnl}");
        assert!(!dnl.contains("\"mk\":"), "{dnl}");
        assert!(!dnl.contains("\"mc\":"), "{dnl}");
        assert!(dnl.contains("\"ek\":\"2\""), "{dnl}");
        assert!(dnl.contains("\"ek\":\"1\""), "{dnl}");
        assert!(
            dnl.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"linearity\",\"at\":[[[1,\"y\",null,0.05]],[[1,\"y\",null,0.05]]]}"
            ),
            "{dnl}"
        );
        // Keyed curves carry both collection and key; dropped places table
        // carries condition 1's axes for both panels.
        assert!(page.contains(",\"outputs\",\"outa\"]"), "{page}");
        assert!(page.contains(",\"outputs\",\"outb\"]"), "{page}");
        assert!(page.contains("\"dp\":{"), "{page}");
        assert!(page.contains("\"range/gain\":[[0,[1]]]"), "{page}");
    }

    #[test]
    fn path_crosses_collection_matches_exact_and_dot_prefix_only() {
        use super::super::path_crosses_collection;
        assert!(path_crosses_collection("dnl_magnitude", "dnl_magnitude"));
        assert!(path_crosses_collection("outputs.low", "outputs"));
        assert!(path_crosses_collection("outputs.high", "outputs"));
        assert!(path_crosses_collection("outputs.settling[1]", "outputs"));
        assert!(path_crosses_collection(
            "nested.outputs.low",
            "nested.outputs"
        ));
        assert!(path_crosses_collection(
            "nested.outputs.settling[0]",
            "nested.outputs"
        ));
        assert!(!path_crosses_collection("outputs_alt.low", "outputs"));
        assert!(!path_crosses_collection(
            "outputs_alt.settling[1]",
            "outputs"
        ));
        assert!(!path_crosses_collection("nested.outputs.low", "outputs"));
        assert!(!path_crosses_collection("outputs.low", "alt_outputs"));
        assert!(!path_crosses_collection("outputs.low", ""));
    }

    #[test]
    fn indexed_member_lines_resolve_limits_markers_collections_and_dimensions() {
        use buffa::Message;
        use figure_rust_proto::ledare::measurements::Curve;
        use measurement_rust_proto::ledare::{Condition, Limit, Measurement, limit};
        use spec_fixtures::protocol::response::Outcome;
        use spec_fixtures::protocol::{Response, Responses};
        use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

        let spec: &'static str = r#"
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
                at_most(gain.linearity[0], q("0.05 1"), label = "code0_error"),
                at_most(gain.outputs["outa"].low, q("0.6 V"), label = "outa_low"),
                at_most(
                    each({
                        "first": gain.outputs["outa"].settling[1],
                        "second": gain.outputs["outb"].settling[1],
                    }),
                    q("80 ns"),
                    label = "settling_fine_{}",
                ),
                at_most(
                    each({
                        "a": gain.outputs["outa"].settling[0],
                        "b": abs(gain.outputs["outb"].settling[0]),
                    }),
                    q("40 ns"),
                    label = "mixed_{}",
                ),
                at_most(abs(gain.linearity[0]), q("0.05 1"), label = "abs_code0"),
                at_most(gain.linearity[-1], q("0.05 1"), label = "last_code"),
                at_least(
                    power_db(gain.outputs["outa"].power_gain[1]),
                    q("10 dB"),
                    label = "power_gain_second",
                ),
            ],
        ),
    },
)
"#;
        let row = |label: &str, value: f64, unit: &str, hi: f64| Measurement {
            test: "test_range".into(),
            label: label.into(),
            condition: MessageField::some(Condition {
                corner: "tt".into(),
                temperature: MessageField::some(crate::testing::q(27.0, "degC")),
                vdd: MessageField::some(crate::testing::q(1.8, "V")),
                ..Default::default()
            }),
            value,
            unit: unit.into(),
            limit: MessageField::some(Limit {
                kind: Some(limit::Kind::AtMost(hi)),
                ..Default::default()
            }),
            passed: value <= hi,
            margin: hi - value,
            no_relative_margin: true,
            quantity: true,
            ..Default::default()
        };
        let power_gain_row = Measurement {
            test: "test_range".into(),
            label: "power_gain_second".into(),
            condition: MessageField::some(Condition {
                corner: "tt".into(),
                temperature: MessageField::some(crate::testing::q(27.0, "degC")),
                vdd: MessageField::some(crate::testing::q(1.8, "V")),
                ..Default::default()
            }),
            value: 13.0,
            unit: "dB".into(),
            limit: MessageField::some(Limit {
                kind: Some(limit::Kind::AtLeast(10.0)),
                ..Default::default()
            }),
            passed: true,
            margin: 3.0,
            no_relative_margin: true,
            quantity: true,
            // As the run records `power_db(...)`'s value.
            decibels: EnumValue::from(measurement_rust_proto::ledare::DecibelRatio::POWER_RATIO),
            ..Default::default()
        };
        let measurements = vec![
            row("code0_error", 0.012, "1", 0.05),
            row("outa_low", 0.25, "V", 0.6),
            row("settling_fine_first", 32e-9, "s", 80e-9),
            row("settling_fine_second", 45e-9, "s", 80e-9),
            row("mixed_a", 15e-9, "s", 40e-9),
            row("mixed_b", 18e-9, "s", 40e-9),
            row("abs_code0", 0.012, "1", 0.05),
            row("last_code", 0.008, "1", 0.05),
            power_gain_row,
        ];
        let summaries: Vec<_> = measurements
            .iter()
            .map(|m| ExpectationSummary {
                test: "test_range".into(),
                label: m.label.clone(),
                passed: true,
                evaluations: 1,
                worst: MessageField::some(m.clone()),
                ..Default::default()
            })
            .collect();
        let report = SpecReport {
            block: "//test:amp".into(),
            pdk: "test".into(),
            module: "amp_0".into(),
            netlist: EnumValue::from(crate::testing::Netlist::SCHEMATIC),
            expectations: summaries,
            measurements,
            ..Default::default()
        };
        let shown = Figure {
            panels: vec![
                Panel {
                    x: MessageField::some(Axis {
                        label: "time".into(),
                        unit: "ns".into(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "output voltage".into(),
                        unit: "V".into(),
                        ..Default::default()
                    }),
                    curves: vec![
                        Curve {
                            name: "outa".into(),
                            x: vec![0.0, 15.0, 32.0, 100.0],
                            y: vec![0.25, 0.25, 0.25, 0.25],
                            collection: "outputs".into(),
                            key: Some("outa".into()),
                            ..Default::default()
                        },
                        Curve {
                            name: "outb".into(),
                            x: vec![0.0, 18.0, 45.0, 100.0],
                            y: vec![0.30, 0.30, 0.30, 0.30],
                            collection: "outputs".into(),
                            key: Some("outb".into()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                Panel {
                    x: MessageField::some(Axis {
                        label: "code".into(),
                        unit: "1".into(),
                        ..Default::default()
                    }),
                    y: MessageField::some(Axis {
                        label: "error".into(),
                        unit: "1".into(),
                        ..Default::default()
                    }),
                    curves: vec![Curve {
                        name: "error".into(),
                        x: vec![0.0, 1.0],
                        y: vec![0.012, 0.008],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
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
        let figures = Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(Outcome::Figure(Box::new(shown))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let check = crate::results::Check {
            reports: vec![report],
            extracted: crate::testing::extracted(vec![(
                "range/0/gain/0",
                crate::testing::probe_result_with_span_fields(
                    30.0,
                    1.0,
                    &[0.012, 0.008],
                    &[
                        ("outa", 0.25, 3.1, &[15e-9, 32e-9], &[10.0, 20.0]),
                        ("outb", 0.30, 3.0, &[18e-9, 45e-9], &[10.0, 15.0]),
                    ],
                    &[],
                ),
            )]),
            pool: None,
            figures: vec![figures.encode_to_vec()],
            block_under_test: None,
        };
        let view = crate::testing::made_of(spec, Some(check), None).expect("view");
        let lines = &view.schematic.as_option().expect("schematic").lines;
        // A line that converts an indexed field through power_db
        // (`outputs.power_gain[1]`, W/W) is of a power's ratio, as its
        // conversion names it: 3 dB gives tightness 10^(3/10) - 1 ≈ 0.9953,
        // where an amplitude's would give 10^(3/20) - 1 ≈ 0.4125.
        let power_gain = lines
            .iter()
            .find(|l| l.label == "power_gain_second")
            .expect("power_gain_second");
        assert!(power_gain.by_margin);
        assert_eq!(power_gain.unit, "dB");
        let power_cell = &power_gain.cells[0];
        assert!(power_cell.ranked && power_cell.from_decibels);
        let expected_power_tightness = 10f64.powf(3.0 / 10.0) - 1.0;
        assert!(
            (power_cell.tightness - expected_power_tightness).abs() < 1e-12,
            "expected W/W tightness {expected_power_tightness}, got {}",
            power_cell.tightness
        );

        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        let slice = |label: &str| {
            let start = page.find(&format!("\"l\":\"{label}\"")).expect(label);
            let rest = &page[start..];
            let end = rest
                .find("},{\"t\":")
                .or_else(|| rest.find("],\"smp\":"))
                .unwrap();
            &rest[..end]
        };
        // Bare indexed member: bf, mk="0", fl on panel 1 y.
        let code0 = slice("code0_error");
        assert!(code0.contains("\"bf\":[\"gain\",\"linearity\"]"), "{code0}");
        assert!(code0.contains("\"mk\":\"0\""), "{code0}");
        assert!(
            code0.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"linearity\",\"at\":[[[1,\"y\",null,0.05]]]}"
            ),
            "{code0}"
        );
        // Bare map-keyed member: bf, mk="outa", mc="outputs", fl on panel 0 y.
        let outa_low = slice("outa_low");
        assert!(
            outa_low.contains("\"bf\":[\"gain\",\"outputs.low\"]"),
            "{outa_low}"
        );
        assert!(outa_low.contains("\"mk\":\"outa\""), "{outa_low}");
        assert!(outa_low.contains("\"mc\":\"outputs\""), "{outa_low}");
        assert!(
            outa_low.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"outputs.low\",\"at\":[[[0,\"y\",null,0.6]]]}"
            ),
            "{outa_low}"
        );
        // each({...}) dict where dict keys ("first", "second") differ from the
        // map keys ("outa", "outb"): mk carries the result's map key, not the
        // dict key, and fl converts 80 ns into panel 0's ns unit.
        let fine_a = slice("settling_fine_first");
        assert!(
            fine_a.contains("\"bf\":[\"gain\",\"outputs.settling[1]\"]"),
            "{fine_a}"
        );
        assert!(fine_a.contains("\"mk\":\"outa\""), "{fine_a}");
        assert!(fine_a.contains("\"mc\":\"outputs\""), "{fine_a}");
        assert!(
            fine_a.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"outputs.settling[1]\",\"at\":[[[0,\"x\",null,80]]]}"
            ),
            "{fine_a}"
        );
        let fine_b = slice("settling_fine_second");
        assert!(
            fine_b.contains("\"bf\":[\"gain\",\"outputs.settling[1]\"]"),
            "{fine_b}"
        );
        assert!(fine_b.contains("\"mk\":\"outb\""), "{fine_b}");
        assert!(fine_b.contains("\"mc\":\"outputs\""), "{fine_b}");
        // Mixed each({...}) dict: the resolving entry gets its limit, while the
        // abs(...) entry gets neither bf nor fl.
        let mixed_a = slice("mixed_a");
        assert!(
            mixed_a.contains("\"bf\":[\"gain\",\"outputs.settling[0]\"]"),
            "{mixed_a}"
        );
        assert!(mixed_a.contains("\"mk\":\"outa\""), "{mixed_a}");
        assert!(
            mixed_a.contains(
                "\"fl\":{\"m\":\"gain\",\"f\":\"outputs.settling[0]\",\"at\":[[[0,\"x\",null,40]]]}"
            ),
            "{mixed_a}"
        );
        let mixed_b = slice("mixed_b");
        assert!(!mixed_b.contains("\"bf\":"), "{mixed_b}");
        assert!(!mixed_b.contains("\"fl\":"), "{mixed_b}");
        // abs(...) and negative index stay without limit.
        for no_limit in ["abs_code0", "last_code"] {
            let line = slice(no_limit);
            assert!(!line.contains("\"bf\":"), "{no_limit}: {line}");
            assert!(!line.contains("\"fl\":"), "{no_limit}: {line}");
        }
    }

    #[test]
    fn two_collections_sharing_a_key_bind_each_line_to_its_own_collection() {
        use buffa::Message;
        use figure_rust_proto::ledare::measurements::Curve;
        use measurement_rust_proto::ledare::{Condition, Limit, Measurement, limit};
        use spec_fixtures::protocol::response::Outcome;
        use spec_fixtures::protocol::{Response, Responses};
        use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

        let spec: &'static str = r#"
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
        let row = |label: &str, value: f64| Measurement {
            test: "test_range".into(),
            label: label.into(),
            condition: MessageField::some(Condition {
                corner: "tt".into(),
                temperature: MessageField::some(crate::testing::q(27.0, "degC")),
                vdd: MessageField::some(crate::testing::q(1.8, "V")),
                ..Default::default()
            }),
            value,
            unit: "V".into(),
            limit: MessageField::some(Limit {
                kind: Some(limit::Kind::AtMost(0.6)),
                ..Default::default()
            }),
            passed: value <= 0.6,
            margin: 0.6 - value,
            no_relative_margin: true,
            quantity: true,
            ..Default::default()
        };
        let measurements = vec![row("compliance_outa", 0.25), row("alt_outa", 0.40)];
        let summaries: Vec<_> = measurements
            .iter()
            .map(|m| ExpectationSummary {
                test: "test_range".into(),
                label: m.label.clone(),
                passed: true,
                evaluations: 1,
                worst: MessageField::some(m.clone()),
                ..Default::default()
            })
            .collect();
        let report = SpecReport {
            block: "//test:amp".into(),
            pdk: "test".into(),
            module: "amp_0".into(),
            netlist: EnumValue::from(crate::testing::Netlist::SCHEMATIC),
            expectations: summaries,
            measurements,
            ..Default::default()
        };
        let shown = Figure {
            panels: vec![Panel {
                x: MessageField::some(Axis {
                    label: "output voltage".into(),
                    unit: "V".into(),
                    ..Default::default()
                }),
                y: MessageField::some(Axis {
                    label: "current / nominal".into(),
                    unit: "A/A".into(),
                    ..Default::default()
                }),
                curves: vec![
                    Curve {
                        name: "outputs outa".into(),
                        x: vec![0.0, 1.0],
                        y: vec![0.9, 1.0],
                        collection: "outputs".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                    Curve {
                        name: "alt outa".into(),
                        x: vec![0.0, 1.0],
                        y: vec![0.5, 0.6],
                        collection: "alt_outputs".into(),
                        key: Some("outa".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            fields: vec![
                FieldPlace {
                    field: "outputs.low".into(),
                    panel: 0,
                    axis: EnumValue::from(Side::X),
                    ..Default::default()
                },
                FieldPlace {
                    field: "alt_outputs.low".into(),
                    panel: 0,
                    axis: EnumValue::from(Side::X),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let figures = Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(Outcome::Figure(Box::new(shown))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let check = crate::results::Check {
            reports: vec![report],
            extracted: crate::testing::extracted(vec![(
                "range/0/gain/0",
                crate::testing::probe_result_with_collections(
                    30.0,
                    1.0,
                    &[],
                    &[("outa", 0.25, 3.1)],
                    &[("outa", 0.40, 2.9)],
                ),
            )]),
            pool: None,
            figures: vec![figures.encode_to_vec()],
            block_under_test: None,
        };
        let view = crate::testing::made_of(spec, Some(check), None).expect("view");
        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        let slice = |label: &str| {
            let start = page.find(&format!("\"l\":\"{label}\"")).expect(label);
            let rest = &page[start..];
            let end = rest
                .find("},{\"t\":")
                .or_else(|| rest.find("],\"smp\":"))
                .unwrap();
            &rest[..end]
        };
        assert!(slice("compliance_outa").contains("\"mc\":\"outputs\""));
        assert!(slice("alt_outa").contains("\"mc\":\"alt_outputs\""));
    }

    #[test]
    fn every_members_and_member_samples_encode_compactly_and_plain_every_omits_em() {
        let mut view = proto::BenchView {
            block: "cdac".into(),
            pdk: "test".into(),
            tests: vec![proto::Test {
                name: "mc".into(),
                conditions: MessageField::some(proto::Conditions {
                    conditions: vec![proto::Condition {
                        corner: "tt".into(),
                        temperature_c: 27.0,
                        supply_scale: 1.0,
                        vdd: 1.8,
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            schematic: MessageField::some(proto::Results {
                netlist: "schematic".into(),
                lines: vec![
                    // Statistic worst(...) line: emits `em` with exact f64 base64.
                    proto::Line {
                        test: "mc".into(),
                        label: "inl_3sigma".into(),
                        unit: "LSB".into(),
                        difference_unit: "LSB".into(),
                        checked: true,
                        passed: true,
                        worst: 0,
                        cells: vec![proto::Cell {
                            condition: 0,
                            measured: true,
                            value: 0.21,
                            text: "0.21".into(),
                            estimate: Some(0.17),
                            samples: 4,
                            confidence: 0.95,
                            every: "the one nearest failing of 3, at [1]".into(),
                            every_key: Some("1".into()),
                            every_members: vec![
                                proto::EveryMember {
                                    key: "0".into(),
                                    value: 0.0,
                                    estimate: Some(0.0),
                                    ..Default::default()
                                },
                                proto::EveryMember {
                                    key: "1".into(),
                                    value: 0.21,
                                    estimate: Some(0.17),
                                    ..Default::default()
                                },
                                proto::EveryMember {
                                    key: "2".into(),
                                    value: 0.14,
                                    estimate: Some(0.11),
                                    ..Default::default()
                                },
                            ],
                            high: Some(0.5),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    // Plain worst(...) line (no estimate): omits `em`.
                    proto::Line {
                        test: "mc".into(),
                        label: "dnl_plain".into(),
                        unit: "LSB".into(),
                        difference_unit: "LSB".into(),
                        checked: true,
                        passed: true,
                        worst: 0,
                        cells: vec![proto::Cell {
                            condition: 0,
                            measured: true,
                            value: 0.12,
                            text: "0.12".into(),
                            every: "the one nearest failing of 2, at [1]".into(),
                            every_key: Some("1".into()),
                            every_members: vec![
                                proto::EveryMember {
                                    key: "0".into(),
                                    value: 0.05,
                                    estimate: None,
                                    ..Default::default()
                                },
                                proto::EveryMember {
                                    key: "1".into(),
                                    value: 0.12,
                                    estimate: None,
                                    ..Default::default()
                                },
                            ],
                            high: Some(0.5),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                samples: vec![proto::Samples {
                    test: "mc".into(),
                    label: "inl_3sigma".into(),
                    condition: 0,
                    statistic: "3 * sigma(w.inl)".into(),
                    values: vec![-0.05, 0.02, 0.04, -0.01],
                    mean: 0.0,
                    sigma: 0.04,
                    unit: "LSB".into(),
                    axis: "spread".into(),
                    members: vec![
                        proto::MemberSamples {
                            key: "0".into(),
                            values: vec![0.0, 0.0, 0.0, 0.0],
                            ..Default::default()
                        },
                        proto::MemberSamples {
                            key: "1".into(),
                            values: vec![-0.05, 0.02, 0.04, -0.01],
                            ..Default::default()
                        },
                        proto::MemberSamples {
                            key: "2".into(),
                            values: vec![-0.03, 0.01, 0.02, 0.0],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut out = String::new();
        crate::results_html::json(&view, &mut out, false);
        // Statistic line carries compact `em` with exact f64 base64 values & estimates.
        let expected_vals = crate::results_html::f64_base64(&[0.0, 0.21, 0.14]);
        let expected_ests = crate::results_html::f64_base64(&[0.0, 0.17, 0.11]);
        assert!(
            out.contains(&format!(
                "\"em\":[[\"0\",\"1\",\"2\"],\"{expected_vals}\",\"{expected_ests}\"]"
            )),
            "{out}"
        );
        // Plain worst(...) line omits `em`.
        let plain_at = out.find("\"l\":\"dnl_plain\"").expect("plain line");
        let smp_at = out.find("\"smp\":").expect("smp");
        assert!(!out[plain_at..smp_at].contains("\"em\":"), "{out}");
        // `ms` packs constant [0] as ["c",0,4], skips judged [1], packs [2] as ["d", b64].
        let smp_json = &out[smp_at..];
        assert!(smp_json.contains("\"0\":[\"c\",0,4]"), "{smp_json}");
        assert!(!smp_json.contains("\"1\":["), "{smp_json}");
        let m2_b64 = crate::results_html::f64_base64(&[-0.03, 0.01, 0.02, 0.0]);
        assert!(
            smp_json.contains(&format!("\"2\":[\"d\",\"{m2_b64}\"]")),
            "{smp_json}"
        );
        assert!(!smp_json.contains("\"mb\":1"), "{smp_json}");

        // Budgeted condition emits `"mb":1` and omits `"ms"`.
        let s = &mut view.schematic.as_option_mut().unwrap().samples[0];
        s.members.clear();
        s.members_budgeted = true;
        let mut budgeted_out = String::new();
        crate::results_html::json(&view, &mut budgeted_out, false);
        let smp_b = &budgeted_out[budgeted_out.find("\"smp\":").unwrap()..];
        assert!(smp_b.contains("\"mb\":1"), "{smp_b}");
        assert!(!smp_b.contains("\"ms\":"), "{smp_b}");

        // Judged-member failure on a converted-unit (dBV -> V) line still emits
        // `mk`, `mm`, `ms` (including `["e", ...]` for extraction errors and
        // `["n", ...]` for view notes), and preserves non-finite f64 in `em`.
        let mut dbv_view = view;
        let res = dbv_view.schematic.as_option_mut().unwrap();
        let line = &mut res.lines[0];
        line.unit = "dBV".into();
        line.difference_unit = "dB".into();
        let cell = &mut line.cells[0];
        cell.value = f64::INFINITY;
        cell.estimate = Some(f64::NAN);
        cell.high = Some(10.0);
        cell.every_members[0].value = 0.0;
        cell.every_members[0].estimate = Some(0.0);
        cell.every_members[1].value = f64::INFINITY;
        cell.every_members[1].estimate = Some(f64::NAN);
        cell.every_members[2].value = 6.0;
        cell.every_members[2].estimate = Some(4.0);
        let smp = &mut res.samples[0];
        smp.values.clear();
        smp.note = "judged [1] missing".into();
        smp.unit = "V".into();
        smp.axis = "mean".into();
        smp.members_budgeted = false;
        smp.members = vec![
            proto::MemberSamples {
                key: "0".into(),
                values: vec![0.9, 1.0, 1.1],
                ..Default::default()
            },
            proto::MemberSamples {
                key: "1".into(),
                note: "judged [1] missing".into(),
                ..Default::default()
            },
            proto::MemberSamples {
                key: "2".into(),
                error: "sample 0: solver diverged".into(),
                ..Default::default()
            },
        ];
        let mut dbv_out = String::new();
        crate::results_html::json(&dbv_view, &mut dbv_out, false);
        let nf_vals = crate::results_html::f64_base64(&[0.0, f64::INFINITY, 6.0]);
        let nf_ests = crate::results_html::f64_base64(&[0.0, f64::NAN, 4.0]);
        assert!(
            dbv_out.contains(&format!(
                "\"em\":[[\"0\",\"1\",\"2\"],\"{nf_vals}\",\"{nf_ests}\"]"
            )),
            "{dbv_out}"
        );
        let smp_dbv = &dbv_out[dbv_out.find("\"smp\":").unwrap()..];
        assert!(smp_dbv.contains("\"mk\":[null,null,null,"), "{smp_dbv}");
        assert!(smp_dbv.contains("\"mm\":{\"0\":[1,1],\"2\":["), "{smp_dbv}");
        assert!(
            smp_dbv.contains("\"2\":[\"e\",\"sample 0: solver diverged\"]"),
            "{smp_dbv}"
        );
    }

    #[test]
    fn a_curve_of_several_collections_matches_lines_of_each_collection() {
        use buffa::Message;
        use figure_rust_proto::ledare::measurements::Curve;
        use measurement_rust_proto::ledare::{Condition, Limit, Measurement, limit};
        use spec_fixtures::protocol::response::Outcome;
        use spec_fixtures::protocol::{Response, Responses};
        use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

        let spec: &'static str = r#"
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
                at_most(each(gain.outputs.low), q("0.6 V"), label = "low_{}"),
                at_least(each(gain.alt_outputs.high), q("2.4 V"), label = "alt_high_{}"),
            ],
        ),
    },
)
"#;
        let meas = |label: &str, value: f64, kind: limit::Kind, margin: f64| Measurement {
            test: "test_range".into(),
            label: label.into(),
            condition: MessageField::some(Condition {
                corner: "tt".into(),
                temperature: MessageField::some(crate::testing::q(27.0, "degC")),
                vdd: MessageField::some(crate::testing::q(1.8, "V")),
                ..Default::default()
            }),
            value,
            unit: "V".into(),
            limit: MessageField::some(Limit {
                kind: Some(kind),
                ..Default::default()
            }),
            passed: true,
            margin,
            no_relative_margin: true,
            quantity: true,
            ..Default::default()
        };
        let rows = vec![
            meas("low_outa", 0.25, limit::Kind::AtMost(0.6), 0.35),
            meas("alt_high_outa", 3.0, limit::Kind::AtLeast(2.4), 0.6),
        ];
        let summaries = rows
            .iter()
            .map(|m| ExpectationSummary {
                test: m.test.clone(),
                label: m.label.clone(),
                passed: true,
                evaluations: 1,
                worst: MessageField::some(m.clone()),
                ..Default::default()
            })
            .collect();
        let report = SpecReport {
            block: "//test:amp".into(),
            pdk: "test".into(),
            module: "amp_0".into(),
            netlist: EnumValue::from(crate::testing::Netlist::SCHEMATIC),
            expectations: summaries,
            measurements: rows,
            ..Default::default()
        };
        let shown = Figure {
            panels: vec![Panel {
                x: MessageField::some(Axis {
                    label: "time".into(),
                    unit: "ns".into(),
                    ..Default::default()
                }),
                y: MessageField::some(Axis {
                    label: "voltage".into(),
                    unit: "V".into(),
                    ..Default::default()
                }),
                curves: vec![Curve {
                    name: "outa".into(),
                    x: vec![0.0, 10.0],
                    y: vec![0.25, 3.0],
                    collection: "outputs".into(),
                    more_collections: vec!["alt_outputs".into()],
                    key: Some("outa".into()),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            fields: vec![
                FieldPlace {
                    field: "outputs.low".into(),
                    panel: 0,
                    axis: EnumValue::from(Side::Y),
                    ..Default::default()
                },
                FieldPlace {
                    field: "alt_outputs.high".into(),
                    panel: 0,
                    axis: EnumValue::from(Side::Y),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let figures = Responses {
            responses: vec![Response {
                id: "range/0/gain/0".into(),
                outcome: Some(Outcome::Figure(Box::new(shown))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let check = crate::results::Check {
            reports: vec![report],
            extracted: crate::testing::extracted(vec![(
                "range/0/gain/0",
                crate::testing::probe_result_with_collections(
                    30.0,
                    1.0,
                    &[],
                    &[("outa", 0.25, 3.0)],
                    &[("outa", 0.25, 3.0)],
                ),
            )]),
            pool: None,
            figures: vec![figures.encode_to_vec()],
            block_under_test: None,
        };
        let view = crate::testing::made_of(spec, Some(check), None).expect("view");
        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        let slice = |label: &str| {
            let start = page.find(&format!("\"l\":\"{label}\"")).expect(label);
            let rest = &page[start..];
            let end = rest
                .find("},{\"t\":")
                .or_else(|| rest.find("],\"smp\":"))
                .unwrap();
            &rest[..end]
        };
        assert!(slice("low_outa").contains("\"mc\":\"outputs\""), "{page}");
        assert!(
            slice("alt_high_outa").contains("\"mc\":\"alt_outputs\""),
            "{page}"
        );
    }

    #[test]
    fn curves_json_emits_budget_size_only_when_budgeted() {
        let mut view = crate::testing::made_with(
            Some(crate::testing::check(
                crate::testing::Netlist::SCHEMATIC,
                "amp_0",
                [34.0, 31.0, 33.0],
            )),
            None,
        );
        let unbudgeted =
            crate::html::render(&view, &crate::html::Options::default(), true, "results");
        assert!(!unbudgeted.contains("\"bg\":\""), "{unbudgeted}");
        assert!(!unbudgeted.contains("\"dr\":"), "{unbudgeted}");

        let results = view.schematic.as_option_mut().expect("schematic");
        results.curves = buffa::MessageField::some(crate::proto::Curves {
            budgeted: true,
            note: crate::curves::budget_note(),
            dropped: vec![
                crate::proto::DroppedCall {
                    test: "response".into(),
                    condition: 3,
                    measure: "gain".into(),
                    ..Default::default()
                },
                crate::proto::DroppedCall {
                    test: "response".into(),
                    condition: 0,
                    measure: "gain".into(),
                    ..Default::default()
                },
                crate::proto::DroppedCall {
                    test: "response".into(),
                    condition: 0,
                    measure: "gain".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let budgeted =
            crate::html::render(&view, &crate::html::Options::default(), true, "results");
        assert!(
            budgeted.contains(&format!("\"bg\":\"{}\"", crate::curves::budget_text())),
            "{budgeted}"
        );
        assert!(
            budgeted.contains("\"dr\":{\"response/gain\":[0,3]}"),
            "{budgeted}"
        );
        assert!(
            budgeted.contains(&crate::curves::budget_note()),
            "{budgeted}"
        );
    }
}

/// A test that the check before layout leaves out, as it needs the drawn
/// layout (`SpecReport.left_to_layout`): the results name it and say why in
/// their notes; the page's data lists it by its name (`lt`); and the static
/// page's Worst cell says "needs layout" where the view holds no check
/// after layout, promising none, as the script does, but "after layout"
/// beside one, which judges it.
#[test]
fn a_test_left_out_before_layout() {
    let view = made_with(Some(check_leaving_nominal()), None);
    let before = view.schematic.as_option().expect("before layout");
    assert_eq!(before.left_to_layout, ["test_nominal"]);
    assert!(
        before.notes.iter().any(|note| note
            == "test_nominal needs the drawn layout, which a check before layout doesn't read: \
                it reads the drawn cell's size, layout().area or layout().width"),
        "{:?}",
        before.notes
    );
    let level = before
        .lines
        .iter()
        .find(|line| line.test == "nominal" && line.label == "level")
        .expect("nominal/level");
    assert!(!level.checked);
    let page = html::render(&view, &html::Options::default(), true, "results");
    assert!(page.contains(",\"lt\":[\"nominal\"]"), "{page}");
    // Its limit is the spec's, which the table's Limit column shows, its
    // unit once, as a measured line's is written (results.rs,
    // `stated_limit`; results_html.rs, `limit_words`).
    assert!(
        page.contains(
            "{\"t\":\"nominal\",\"l\":\"level\",\"e\":\"level\",\"u\":\"mV\",\"du\":\"mV\",\
             \"lim\":\"890 to 910 mV\",\"w\":-1,"
        ),
        "{page}"
    );
    let alone = crate::live::fallback(&view).into_string();
    assert!(
        alone.contains(
            "<td class=\"line\">level</td><td>890 to 910</td><td class=\"n judged\" \
             title=\"Needs the drawn layout, which a check before layout doesn't read\">needs \
             layout</td><td class=\"n\"></td><td class=\"unit\">mV</td>"
        ),
        "{alone}"
    );
    // A check without it lists none.
    let plain = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let plain_page = html::render(&plain, &html::Options::default(), true, "results");
    assert!(!plain_page.contains("\"lt\":"));
    assert!(
        !crate::live::fallback(&plain)
            .into_string()
            .contains("needs layout")
    );
}

/// The unit in which the page writes a line after layout that holds no
/// measurement and states its limit: its line's before layout where each of
/// its stated bounds converts to it, finite, as `align_stated` holds it
/// (results.rs), and else its own, with its limit. 2 mW converts to dBm, but
/// a bound of 0 mW or of -1 mW doesn't to a finite one, so that such a line
/// keeps mW and its limit, where a probe of 1 would write it in dBm with none.
#[test]
fn a_stated_line_after_layout_takes_the_unit_before_only_where_its_bounds_convert() {
    use crate::proto;
    use crate::results_html::shown_unit;
    let before = proto::Line {
        unit: "dBm".to_string(),
        ..Default::default()
    };
    let stated = |low: Option<f64>, high: Option<f64>| proto::Line {
        unit: "mW".to_string(),
        stated_low: low,
        stated_high: high,
        ..Default::default()
    };
    for bound in [0.0, -1.0] {
        assert_eq!(shown_unit(&stated(Some(bound), None), Some(&before)), "mW");
        assert_eq!(shown_unit(&stated(None, Some(bound)), Some(&before)), "mW");
        assert_eq!(
            shown_unit(&stated(Some(bound), Some(2.0)), Some(&before)),
            "mW"
        );
    }
    assert_eq!(shown_unit(&stated(Some(2.0), None), Some(&before)), "dBm");
    assert_eq!(
        shown_unit(&stated(Some(2.0), Some(4.0)), Some(&before)),
        "dBm"
    );
    // A line that states none is as it was: by whether its figures convert.
    assert_eq!(shown_unit(&stated(None, None), Some(&before)), "dBm");
    assert_eq!(shown_unit(&stated(Some(0.0), None), None), "mW");
}

#[test]
fn child_forms_are_omitted_for_plain_targets_and_emitted_recursively_when_present() {
    use spec_report_rust_proto::ledare::{ChildForm, child_form};

    // Plain target: no `"cf":`, no `"bcf":`, no static children-panel.
    let plain = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let plain_page = html::render(&plain, &html::Options::default(), true, "results");
    assert!(!plain_page.contains("\"cf\":"), "{plain_page}");
    assert!(!plain_page.contains("\"bcf\":"), "{plain_page}");
    let plain_fb = crate::live::fallback(&plain).into_string();
    assert!(!plain_fb.contains("children-panel"), "{plain_fb}");

    // Spliced target with nested schematic child + extracted child + unplaced child.
    let mut spliced = check(Netlist::SCHEMATIC, "top_0123456789ab", [34.0, 31.0, 33.0]);
    spliced.reports[0].child_forms = vec![
        ChildForm {
            field: "sub".into(),
            target: "//pkg:buffer_stages_extracted".into(),
            form: child_form::Form::SCHEMATIC.into(),
            module: "buffer_112233445566".into(),
            resting: vec![
                "with first as extracted from its layout; the wiring between buffer's children isn't drawn"
                    .into(),
            ],
            children: vec![ChildForm {
                field: "first".into(),
                target: "//blocks/inverter:inverter".into(),
                form: child_form::Form::EXTRACTED.into(),
                module: "inverter_aaaabbbbcccc_extracted".into(),
                lvs_cell: "inverter".into(),
                lvs_gds_sha256: "abcdef0123456789abcdef".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ChildForm {
            field: "dac".into(),
            target: "//blocks/cdac:cdac".into(),
            form: child_form::Form::EXTRACTED.into(),
            module: "cdac_ddddeeeeffff_extracted".into(),
            lvs_cell: "cdac".into(),
            lvs_gds_sha256: "0123456789abcdef".into(),
            ..Default::default()
        },
        ChildForm {
            field: "spare".into(),
            target: "//blocks/spare:spare".into(),
            form: child_form::Form::EXTRACTED.into(),
            unplaced: true,
            ..Default::default()
        },
    ];
    spliced.reports[0].resting = vec![
        "with dac as extracted from its layout (spare not placed); the wiring between top's children isn't drawn"
            .into(),
        "dac: extracted with resistance and capacitance".into(),
    ];
    let mut view = made_with(Some(spliced), None);
    // Simulate block_child_fields as fill::view populates it for drawn blocks.
    view.block_child_fields = vec![
        crate::proto::LevelChildFields {
            level: 0,
            instances: vec![
                crate::proto::InstanceField {
                    instance: "XSUB".into(),
                    field: "sub".into(),
                    ..Default::default()
                },
                crate::proto::InstanceField {
                    instance: "XDAC".into(),
                    field: "dac".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        crate::proto::LevelChildFields {
            level: 1,
            instances: vec![crate::proto::InstanceField {
                instance: "X1".into(),
                field: "first".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    ];

    let page = html::render(&view, &html::Options::default(), true, "results");
    assert!(
        page.contains(
            "\"bcf\":{\"0\":{\"XSUB\":\"sub\",\"XDAC\":\"dac\"},\"1\":{\"X1\":\"first\"}}"
        ),
        "{page}"
    );
    assert!(
        page.contains("\"cf\":{\"tally\":\"1 schematic, 1 extracted, 1 unplaced\",\"unwired\":\"the wiring between top's children isn't drawn\",\"list\":["),
        "{page}"
    );
    assert!(
        page.contains(
            "\"uw\":\"the wiring between buffer's children isn't drawn\",\"ch\":[{\"f\":\"first\""
        ),
        "{page}"
    );
    assert!(page.contains("\"up\":1"), "{page}");
    assert!(
        page.contains("dac: extracted with resistance and capacitance"),
        "{page}"
    );

    let fb = crate::live::fallback(&view).into_string();
    assert!(
        fb.contains("<details class=\"children-panel inspector\">"),
        "{fb}"
    );
    assert!(
        fb.contains("<span class=\"count\">1 schematic, 1 extracted, 1 unplaced</span>"),
        "{fb}"
    );
    assert!(fb.contains("<ul class=\"clist nested\">"), "{fb}");
    assert!(
        fb.contains("LVS passes (cell inverter, GDS abcdef012345)"),
        "{fb}"
    );
    assert!(
        fb.contains("LVS passes (cell cdac, GDS 0123456789ab)"),
        "{fb}"
    );
    assert!(fb.contains("not placed on test"), "{fb}");
    assert!(
        fb.contains("the wiring between buffer&#39;s children isn&#39;t drawn")
            || fb.contains("the wiring between buffer's children isn't drawn"),
        "{fb}"
    );
    assert!(
        fb.contains("the wiring between top&#39;s children isn&#39;t drawn")
            || fb.contains("the wiring between top's children isn't drawn"),
        "{fb}"
    );
}
