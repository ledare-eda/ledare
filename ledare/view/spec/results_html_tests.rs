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
        "Results after layout, extracted (amp_0_extracted): 0 of 1 expectations pass; 4 not checked"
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
    // A cell of `every(...)` (current_dac's `current_budget`), whose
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
        let cells = field_limits(&line, "ns", &found, "step", "delay").expect("limits");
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
        let cells = field_limits(&line, "ns", &found, "step", "delay").expect("limits");
        assert_eq!(
            cells[0],
            [(0, "x", Some(500.0), None), (1, "y", Some(0.5), None)]
        );
    }

    #[test]
    fn each_and_every_over_a_placed_collection_carry_limits_and_member_key() {
        use buffa::Message;
        use measurement_rust_proto::ledare::{Condition, Every, Limit, Measurement, limit};
        use spec_fixtures::protocol::response::Outcome;
        use spec_fixtures::protocol::{Response, Responses};
        use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

        // Spec on the tests' bench judging ProbeResult.linearity (a repeated
        // Quantity) with each(...), every(...), and an expression over Monte Carlo.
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
                at_most(every(gain.linearity), q("0.08 1"), label = "all_codes"),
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
        // every(gain.linearity): bf, placed limit fl, and cell-level judged key ek (no line mk).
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
    fn an_empty_collection_key_is_kept_on_each_and_every_lines() {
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
                        value: "every(g.m)".into(),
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
        super::super::line_json(&view, &each_line, "", &Default::default(), (0, 0), &mut out);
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
            (0, 0),
            &mut out2,
        );
        assert!(out2.contains("\"ek\":\"\""), "{out2}");
    }
}
