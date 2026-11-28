//! The view as `fill` makes it of a bench and a spec: limits and the names
//! that they read, conditions, a measurement's roles, a fixture's elements.

use crate::html;
use crate::proto::evaluated;
use crate::testing::*;

#[test]
fn a_limit_of_requirements_alone_is_its_value_and_the_names_that_it_reads() {
    let view = made();
    let gain = &view.tests[0].expectations[0];
    assert_eq!(gain.kind, "at_least");
    assert_eq!(gain.value, "gain.gain");
    assert_eq!(gain.measures, vec!["gain".to_string()]);
    let limit = gain.limits[0].evaluated.as_option();
    assert_eq!(shown(limit), "30 dB");
    let names = &limit.expect("evaluated").names;
    assert_eq!(names.len(), 1);
    assert_eq!(names[0].path, "r().min_gain");
    assert_eq!(
        names[0].value.as_option().map(|v| v.text.as_str()),
        Some("30 dB")
    );
}

#[test]
fn a_limits_names_go_down_through_its_formulas_to_requirements() {
    let view = made();
    let level = &view.tests[1].expectations[0];
    let limit = level.limits[0].evaluated.as_option().expect("evaluated");
    assert_eq!(shown(Some(limit)), "900 mV");
    let [target] = limit.names.as_slice() else {
        panic!("{:?}", limit.names)
    };
    assert_eq!(target.path, "target_level");
    assert_eq!(target.formula, "r().high_per_supply * reference");
    let read: Vec<(&str, &str, &str, usize)> = target
        .names
        .iter()
        .map(|n| {
            let value = n.value.as_option().map_or("", |v| v.text.as_str());
            (n.path.as_str(), n.formula.as_str(), value, n.names.len())
        })
        .collect();
    assert_eq!(
        read,
        vec![
            ("r().high_per_supply", "", "0.9", 0),
            ("reference", "q(\"1 V\")", "1 V", 0),
        ]
    );
    // The page shows the formula within the formula, beneath its line's
    // limit, in the template of the limits.
    let page = html::render(&view, &html::Options::default(), true, "results");
    let account = &page[page
        .find("data-limit=\"nominal/level\"")
        .expect("its account")..];
    let account = &account[..account.find("</dl>").expect("its end")];
    for found in [
        "<code>target_level</code>",
        "<code>r().high_per_supply</code>",
        "<code>reference</code>",
    ] {
        assert!(account.contains(found), "no {found} in {account}");
    }
}

#[test]
fn a_limit_that_reads_the_condition_ranges_over_the_tests_conditions() {
    let view = made();
    let high = &view.tests[0].expectations[1];
    let limit = high.limits[0].evaluated.as_option().expect("evaluated");
    match &limit.value {
        Some(evaluated::Value::Range(range)) => {
            // 0.9 of 1.8 V at every one of the four conditions: tt and ss
            // at -40 and 125 degC, all at the nominal supply.
            assert_eq!(range.conditions, 4);
        }
        Some(evaluated::Value::Fixed(fixed)) => {
            // Every condition is at the nominal supply, so one value.
            assert_eq!(fixed.text, "1.62 V");
        }
        other => panic!("{other:?}"),
    }
    let vdd = limit
        .names
        .iter()
        .find(|name| name.path == "condition().vdd")
        .expect("condition().vdd");
    assert!(vdd.varies);
}

#[test]
fn a_tests_conditions_resolve_as_a_check_resolves_them() {
    let view = made();
    let conditions = view.tests[0].conditions.as_option().expect("conditions");
    assert_eq!(conditions.written, "pvt");
    assert_eq!(conditions.conditions.len(), 4);
    assert_eq!(conditions.summary, "4 conditions: tt, ss × -40 °C, 125 °C");
    let nominal = view.tests[1].conditions.as_option().expect("conditions");
    assert_eq!(nominal.conditions.len(), 1);
    assert!(nominal.summary.starts_with("the nominal condition"));
}

#[test]
fn a_limit_of_the_layout_says_that_the_view_doesnt_draw_it() {
    let view = made();
    let area = &view.tests[3].expectations[0];
    assert!(area.reads_layout);
    assert_eq!(shown(area.limits[0].evaluated.as_option()), "1000 um^2");
    // Its value reads the layout, its limit is a quantity.
    assert!(area.measures.is_empty());
}

#[test]
fn a_measurement_binds_its_roles_and_names_its_readers() {
    let view = made();
    let gain = view
        .measurements
        .iter()
        .find(|m| m.name == "gain")
        .expect("gain");
    assert_eq!(gain.r#type, "probe");
    let roles: Vec<(&str, &str, &str)> = gain
        .roles
        .iter()
        .map(|r| (r.field.as_str(), r.binds.as_str(), r.names[0].as_str()))
        .collect();
    assert_eq!(
        roles,
        vec![("output", "net", "out"), ("source", "source", "VIN")]
    );
    assert_eq!(gain.arguments[0].name, "start");
    assert_eq!(shown(gain.arguments[0].evaluated.as_option()), "1 kHz");
    let readers: Vec<(&str, &str, Vec<&str>)> = gain
        .readers
        .iter()
        .map(|r| {
            (
                r.test.as_str(),
                r.population.as_str(),
                r.expectations.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        readers,
        vec![
            ("response", "", vec!["gain", "high"]),
            ("mismatch", "monte_carlo", vec!["spread"]),
        ]
    );
    let unread = view
        .measurements
        .iter()
        .find(|m| m.name == "unread")
        .expect("unread");
    assert!(unread.readers.is_empty());
    let open = view
        .measurements
        .iter()
        .find(|m| m.name == "open_gain")
        .expect("open_gain");
    assert_eq!(
        open.at,
        "pvt(corner = \"ss\", temperature = 27, supply = 1.0)"
    );
    let used = open.fixture.as_option().expect("its fixture");
    assert_eq!(used.written, "testbench(open, level = half_supply)");
}

#[test]
fn a_fixtures_elements_give_their_values_where_the_files_fix_them() {
    let view = made();
    let follower = &view.fixtures[0];
    let value = |name: &str| {
        let element = follower
            .elements
            .iter()
            .find(|e| e.name == name)
            .expect(name);
        shown(element.values[0].evaluated.as_option())
    };
    assert_eq!(value("CL"), "1 pF");
    assert_eq!(
        value("VDD"),
        "(varies with the condition: 1.8 V at the nominal one)"
    );
    let open = &view.fixtures[1];
    let vin = open.elements.iter().find(|e| e.name == "VIN").expect("VIN");
    assert_eq!(
        shown(vin.values[0].evaluated.as_option()),
        "(given by each use of the fixture, as level)"
    );
    assert_eq!(
        follower.measurements,
        vec!["gain".to_string(), "unread".to_string()]
    );
    assert_eq!(follower.hooks, vec!["follower".to_string()]);
}

#[test]
fn a_figure_takes_an_engineering_prefix_and_four_digits() {
    let figure = |value: f64, unit: &str| {
        crate::fill::figure(&quantity::evaluator::Value::new(value, unit)).text
    };
    assert_eq!(figure(1e-12, "F"), "1 pF");
    assert_eq!(figure(30.0, "dB"), "30 dB");
    assert_eq!(figure(1.62, "V"), "1.62 V");
    assert_eq!(figure(0.123456, "1"), "0.1235");
    assert_eq!(figure(-40.0, "degC"), "-40 °C");
}

#[test]
fn a_measurements_own_condition_is_in_the_readers_words() {
    use spec_format::model::{ConditionOverride, Reference};
    let words = |corner: Option<&str>, temperature: Option<f64>, supply: Option<f64>| {
        crate::fill::at_words(&ConditionOverride {
            corner: corner.map_or(buffa::MessageField::none(), |name| {
                buffa::MessageField::some(Reference {
                    name: name.into(),
                    ..Default::default()
                })
            }),
            temperature,
            supply,
            ..Default::default()
        })
    };
    assert_eq!(
        words(Some("tt"), Some(27.0), Some(1.0)),
        "tt, 27 °C, 1x supply"
    );
    assert_eq!(words(None, Some(-40.0), None), "−40 °C");
    assert_eq!(words(Some("ss"), None, Some(1.1)), "ss, 1.1x supply");
}

#[test]
fn a_devices_card_is_the_netlisters_by_its_kind_and_the_pdks_forms() {
    use circuit_rust_proto::ledare::{Device, IdealResistor, PdkDiode, device};
    use pdk_rust_proto::ledare::{DiodeClass, DiodeSpice, Pdk, Simulation, simulation::MosfetForm};
    let pdk = |form: MosfetForm, subcircuit: bool| Pdk {
        simulation: buffa::MessageField::some(Simulation {
            mosfet_form: buffa::EnumValue::from(form),
            ..Default::default()
        }),
        diode_classes: vec![DiodeClass {
            cell: "nd".into(),
            spice: buffa::MessageField::some(DiodeSpice {
                subcircuit,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let named = |name: &str, kind: device::Kind| Device {
        name: name.into(),
        kind: Some(kind),
        ..Default::default()
    };
    let mos = named("M1", device::Kind::Mosfet(Box::default()));
    let diode = named(
        "D1",
        device::Kind::PdkDiode(Box::new(PdkDiode {
            cell: "nd".into(),
            ..Default::default()
        })),
    );
    let resistor = named(
        "R2",
        device::Kind::IdealResistor(Box::<IdealResistor>::default()),
    );
    let unknown = named(
        "D2",
        device::Kind::PdkDiode(Box::new(PdkDiode {
            cell: "other".into(),
            ..Default::default()
        })),
    );
    // SKY130: subcircuits.
    let sky = pdk(MosfetForm::SUBCIRCUIT, true);
    assert_eq!(crate::fill::card(&mos, &sky).as_deref(), Some("XM1"));
    assert_eq!(crate::fill::card(&diode, &sky).as_deref(), Some("XD1"));
    // GF180MCU: models.
    let gf = pdk(MosfetForm::MODEL, false);
    assert_eq!(crate::fill::card(&mos, &gf).as_deref(), Some("MM1"));
    assert_eq!(crate::fill::card(&diode, &gf).as_deref(), Some("DD1"));
    assert_eq!(crate::fill::card(&resistor, &gf).as_deref(), Some("RR2"));
    assert_eq!(crate::fill::card(&unknown, &gf), None);
}

#[test]
fn unsimulated_flag_parsing_splits_once_and_rejects_malformed_values() {
    assert_eq!(
        crate::fill::parse_unsimulated("monte_carlo|slow"),
        Ok(("monte_carlo".to_string(), "slow".to_string()))
    );
    assert_eq!(
        crate::fill::parse_unsimulated("gradients|why, with | in it"),
        Ok(("gradients".to_string(), "why, with | in it".to_string()))
    );
    for bad in ["monte_carlo", "|why", "monte_carlo|", "monte_carlo|   "] {
        assert!(
            crate::fill::parse_unsimulated(bad).is_err(),
            "{bad:?} should be rejected"
        );
    }
}

#[test]
fn unsimulated_validation_sorts_by_kind_and_rejects_bad_entries() {
    let view = made_of_unsimulated(
        SPEC,
        None,
        None,
        vec![
            ("monte_carlo".to_string(), "too slow".to_string()),
            ("gradients".to_string(), "kept as example".to_string()),
        ],
    )
    .expect("valid unsimulated entries");
    let entries: Vec<(&str, &str)> = view
        .unsimulated
        .iter()
        .map(|r| (r.name.as_str(), r.why.as_str()))
        .collect();
    assert_eq!(
        entries,
        vec![
            ("gradients", "kept as example"),
            ("monte_carlo", "too slow"),
        ]
    );

    let unknown = made_of_unsimulated(
        SPEC,
        None,
        None,
        vec![("noise".to_string(), "why".to_string())],
    )
    .unwrap_err();
    assert!(
        unknown[0].contains("gradients") && unknown[0].contains("monte_carlo"),
        "{unknown:?}"
    );

    let duplicate = made_of_unsimulated(
        SPEC,
        None,
        None,
        vec![
            ("monte_carlo".to_string(), "first".to_string()),
            ("monte_carlo".to_string(), "second".to_string()),
        ],
    )
    .unwrap_err();
    assert!(duplicate[0].contains("more than once"), "{duplicate:?}");

    let blank = made_of_unsimulated(
        SPEC,
        None,
        None,
        vec![("monte_carlo".to_string(), " \t ".to_string())],
    )
    .unwrap_err();
    assert!(blank[0].contains("blank"), "{blank:?}");

    for newline in [
        "line1\nline2",
        "line1\rline2",
        "line1\x0bline2",
        "line1\x0cline2",
        "line1\u{0085}line2",
        "line1\u{2028}line2",
        "line1\u{2029}line2",
    ] {
        let broken = made_of_unsimulated(
            SPEC,
            None,
            None,
            vec![("gradients".to_string(), newline.to_string())],
        )
        .unwrap_err();
        assert!(broken[0].contains("line break"), "{broken:?}");
    }
}

#[test]
fn test_unsimulated_joins_distinct_reasons_without_doubling_trailing_punctuation() {
    let mut view = made_of_unsimulated(
        SPEC,
        None,
        None,
        vec![
            ("monte_carlo".to_string(), "too slow.".to_string()),
            ("gradients".to_string(), "no gradient model".to_string()),
        ],
    )
    .expect("valid unsimulated entries");
    let test = view
        .tests
        .iter_mut()
        .find(|t| t.name == "mismatch")
        .expect("mismatch test");
    test.measures.push(crate::proto::Measure {
        name: "grad".into(),
        population: "gradients".into(),
        ..Default::default()
    });
    assert_eq!(
        crate::fill::test_unsimulated(&view, "mismatch").as_deref(),
        Some(
            "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: too slow. \
             Its tests under the gradients across the die aren't simulated, as its BUILD.bazel lists: no gradient model"
        )
    );
}
