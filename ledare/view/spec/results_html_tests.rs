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
        let results = proto::Results {
            figures: vec![call(0, "s"), call(1, "ns")],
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
        // A 10 ns limit of a line in ns: 1e-8 on the first's axis, 10 on the
        // second's, and none of a condition whose call placed no field.
        let cell = |condition: u32| proto::Cell {
            condition,
            measured: true,
            high: Some(10.0),
            ..Default::default()
        };
        let line = proto::Line {
            test: "t".into(),
            unit: "ns".into(),
            cells: vec![cell(0), cell(1), cell(2)],
            ..Default::default()
        };
        let cells = field_limits(&line, "ns", &found, "step", "delay").expect("limits");
        assert_eq!(cells[1], [(0, "x", None, Some(10.0))]);
        let (panel, side, low, high) = cells[0][0];
        assert_eq!((panel, side, low), (0, "x", None));
        assert!((high.unwrap() - 1e-8).abs() < 1e-20);
        assert!(cells[2].is_empty());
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
}
