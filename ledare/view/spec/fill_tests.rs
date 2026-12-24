// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
    assert_eq!(gain.value, "amplitude_db(gain.gain)");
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

/// The argument `loads` of the tests' bench's instance `unread`, given as
/// `given`.
fn unread_loads(given: &str) -> crate::proto::Valued {
    unread_argument("loads", given)
}

/// The argument `argument` of the tests' bench's instance `unread`, given
/// as `given`.
fn unread_argument(argument: &str, given: &str) -> crate::proto::Valued {
    let unread = "\"unread\": probe(follower, output = net(\"out\"), source = source(\"VIN\"), start = q(\"10 Hz\"))";
    assert!(BENCH.contains(unread));
    let bench = BENCH.replace(
        unread,
        &unread.replace(
            "q(\"10 Hz\")",
            &format!("q(\"10 Hz\"), {argument} = {given}"),
        ),
    );
    let view = made_of_bench(
        Box::leak(bench.into_boxed_str()),
        SPEC,
        None,
        None,
        Vec::new(),
        false,
        false,
    )
    .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")));
    let unread = view
        .measurements
        .iter()
        .find(|m| m.name == "unread")
        .expect("unread");
    unread
        .arguments
        .iter()
        .find(|a| a.name == argument)
        .expect("the argument")
        .clone()
}

/// The paths of the names that `valued` reads.
fn read_names(valued: &crate::proto::Valued) -> Vec<String> {
    valued
        .evaluated
        .as_option()
        .expect("evaluated")
        .names
        .iter()
        .map(|n| n.path.clone())
        .collect()
}

#[test]
fn a_list_of_the_blocks_read_whole_shows_each_element() {
    // As it is written, with every element's value, each a name that it
    // reads.
    let loads = unread_loads("r().loads");
    assert_eq!(loads.written, "r().loads");
    assert_eq!(shown(loads.evaluated.as_option()), "[1 pF, 2 pF]");
    assert_eq!(read_names(&loads), ["r().loads[0]", "r().loads[1]"]);
    // Through a map's key that the file escapes, read by its path's parts,
    // never by a text written again.
    let grouped = unread_loads("r().load_groups[\"\\x07\"].loads");
    assert_eq!(shown(grouped.evaluated.as_option()), "[3 pF]");
    let names = read_names(&grouped);
    assert_eq!(names.len(), 1);
    assert!(names[0].ends_with(".loads[0]"), "{names:?}");
    let value = grouped.evaluated.as_option().expect("evaluated").names[0]
        .value
        .as_option()
        .map(|v| v.text.clone());
    assert_eq!(value.as_deref(), Some("3 pF"));
    // An element that no plan takes is no value of the list's, but the
    // planner's reason, by its position, the list's names still read.
    for (given, why) in [
        (
            "r().unbounded_loads",
            "r().unbounded_loads[1]: the value is inf F, which isn't finite",
        ),
        (
            "r().unvalued_loads",
            "r().unvalued_loads[1] is a quantity without its value or its unit",
        ),
    ] {
        let loads = unread_loads(given);
        // Every element's name, whatever it holds.
        assert_eq!(
            read_names(&loads),
            [format!("{given}[0]"), format!("{given}[1]")]
        );
        let Some(crate::proto::evaluated::Value::Unavailable(found)) =
            &loads.evaluated.as_option().expect("evaluated").value
        else {
            panic!("{given}: {loads:?}");
        };
        assert!(found.ends_with(why), "{given}: {found}");
    }
}

#[test]
fn a_list_of_numbers_read_whole_is_held_to_its_field() {
    // Each element as the planner binds it to the type's field, a uint32:
    // whole, or the planner's reason, by its position.
    let codes = unread_argument("codes", "r().counts");
    assert_eq!(codes.written, "r().counts");
    assert_eq!(shown(codes.evaluated.as_option()), "[3, 2]");
    let fractions = unread_argument("codes", "r().fractions");
    let Some(crate::proto::evaluated::Value::Unavailable(why)) =
        &fractions.evaluated.as_option().expect("evaluated").value
    else {
        panic!("{fractions:?}");
    };
    assert!(
        why.ends_with("r().fractions[0]: each of codes is a uint32, a whole number, not 0.5"),
        "{why}"
    );
    assert_eq!(
        read_names(&fractions),
        ["r().fractions[0]", "r().fractions[1]"]
    );
    // Written out, a list's elements and a singular number alike: the
    // first that the planner refuses, at its place, else the values.
    let unavailable = |valued: &crate::proto::Valued| match &valued
        .evaluated
        .as_option()
        .expect("evaluated")
        .value
    {
        Some(crate::proto::evaluated::Value::Unavailable(why)) => why.clone(),
        other => panic!("{other:?}"),
    };
    let written = unread_argument("codes", "[r().counts[0], 2]");
    assert_eq!(shown(written.evaluated.as_option()), "[3, 2]");
    for (argument, given, why) in [
        (
            "codes",
            "[r().fractions[1], r().fractions[0]]",
            "each of codes is a uint32, a whole number, not 0.5",
        ),
        (
            "weights",
            "[1e40]",
            "each of weights is a float, and 1e+40 overflows it, rounding to infinity",
        ),
        (
            "count",
            "r().fractions[0]",
            "count is a uint32, a whole number, not 0.5",
        ),
        // The first that the planner refuses, an element that it can't
        // read before one that it can't bind.
        (
            "codes",
            "[r().counts[2], r().fractions[0]]",
            "r().counts has no element [2]: it has 2",
        ),
        // One before an element that reads the condition, refused at every
        // condition, is refused still.
        (
            "codes",
            "[r().fractions[0], condition().supply_scale]",
            "each of codes is a uint32, a whole number, not 0.5",
        ),
    ] {
        let found = unavailable(&unread_argument(argument, given));
        assert!(found.ends_with(why), "{given}: {found}");
        assert!(found.starts_with("test.bench:"), "{given}: {found}");
    }
    // One that reads the condition, which the planner binds at each
    // instance's own, isn't held at the nominal one: the view says that it
    // varies.
    for (argument, given) in [
        ("count", "condition().supply_scale - 0.5"),
        ("codes", "[condition().supply_scale, r().fractions[0]]"),
    ] {
        let found = unavailable(&unread_argument(argument, given));
        assert!(
            found.starts_with("varies with the condition"),
            "{given}: {found}"
        );
    }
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

/// The tests' bench with a fixture of a switch, a vcvs and a vccs: the
/// switch samples `in` onto `held`, the vcvs buffers it onto `buffered`,
/// which the block follows, and the vccs drives `summed` from its output.
const SAMPLED: &str = r#"
sampled = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (60, 12)),
        "VDD": vsource(condition().vdd, at = (4, 30)),
        "SW": switch(
            on = q("1 kohm"),
            off = q("1e12 ohm"),
            threshold = condition().vdd / 2,
            width = q("0.1 V"),
            at = (10, 12),
        ),
        "EBUF": vcvs(q("1 V/V"), at = (26, 12)),
        "GSUM": vccs(q("1 mS"), at = (42, 12)),
    },
    labels = [
        label(net("in"), at = term("SW.a")),
        label(net("held"), at = term("SW.b")),
        label(net("clock"), at = term("SW.cp")),
        label(net("vss"), at = term("SW.cn")),
        label(net("buffered"), at = term("EBUF.p")),
        label(net("vss"), at = term("EBUF.n")),
        label(net("held"), at = term("EBUF.cp")),
        label(net("vss"), at = term("EBUF.cn")),
        label(net("summed"), at = term("GSUM.p")),
        label(net("vss"), at = term("GSUM.n")),
        label(net("out"), at = term("GSUM.cp")),
        label(net("vss"), at = term("GSUM.cn")),
        label(net("buffered"), at = port("DUT.inp")),
        label(net("out"), at = port("DUT.out")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vss"), at = term("VDD.n")),
    ],
)
"#;

#[test]
fn a_fixtures_switch_and_controlled_sources_show_their_values_and_symbols() {
    let bench: &'static str = Box::leak(
        BENCH
            .replacen("\nbench(\n", &format!("{SAMPLED}\nbench(\n"), 1)
            .into_boxed_str(),
    );
    let view = made_of_bench(bench, SPEC, None, None, Vec::new(), false, false)
        .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")));
    let sampled = view
        .fixtures
        .iter()
        .find(|fixture| fixture.name == "sampled")
        .expect("the sampled fixture");
    let element = |name: &str| {
        sampled
            .elements
            .iter()
            .find(|e| e.name == name)
            .expect(name)
    };
    let values = |name: &str| -> Vec<(String, String, String)> {
        element(name)
            .values
            .iter()
            .map(|value| {
                (
                    value.name.clone(),
                    value.written.clone(),
                    shown(value.evaluated.as_option()),
                )
            })
            .collect()
    };
    assert_eq!(element("SW").kind, "switch");
    assert_eq!(
        values("SW"),
        [
            (
                "on".to_string(),
                "q(\"1 kohm\")".to_string(),
                "1 kohm".to_string()
            ),
            (
                "off".to_string(),
                "q(\"1e12 ohm\")".to_string(),
                "1 Tohm".to_string()
            ),
            (
                "threshold".to_string(),
                "condition().vdd / 2".to_string(),
                "(varies with the condition: 900 mV at the nominal one)".to_string()
            ),
            (
                "width".to_string(),
                "q(\"0.1 V\")".to_string(),
                "100 mV".to_string()
            ),
        ]
    );
    assert_eq!(element("EBUF").kind, "vcvs");
    assert_eq!(values("EBUF")[0].0, "value");
    assert_eq!(element("GSUM").kind, "vccs");
    assert_eq!(values("GSUM")[0].0, "value");
    let connections: Vec<(String, String)> = element("SW")
        .connections
        .iter()
        .map(|on| (on.port.clone(), on.net.clone()))
        .collect();
    assert_eq!(
        connections,
        [
            ("a".to_string(), "in".to_string()),
            ("b".to_string(), "held".to_string()),
            ("cp".to_string(), "clock".to_string()),
            ("cn".to_string(), "vss".to_string()),
        ]
    );
    // Its picture draws each with its symbol.
    for kind in ["switch", "vcvs", "vccs"] {
        assert!(
            sampled.picture.contains(&format!("class=\"part {kind}\"")),
            "{kind}: {}",
            sampled.picture
        );
    }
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
    use pdk_rust_proto::ledare::voltage_figures::Kind;
    use spec_fixtures::conditions::SupplyCap;
    use spec_format::model::{ConditionOverride, Reference};
    let make =
        |corner: Option<&str>, temperature: Option<f64>, supply: Option<f64>| ConditionOverride {
            corner: corner.map_or(buffa::MessageField::none(), |name| {
                buffa::MessageField::some(Reference {
                    name: name.into(),
                    ..Default::default()
                })
            }),
            temperature,
            supply,
            ..Default::default()
        };
    let words = |corner: Option<&str>, temperature: Option<f64>, supply: Option<f64>| {
        crate::fill::at_words(&make(corner, temperature, supply), None)
    };
    assert_eq!(
        words(Some("tt"), Some(27.0), Some(1.0)),
        "tt, 27 °C, 1x supply"
    );
    assert_eq!(words(None, Some(-40.0), None), "−40 °C");
    assert_eq!(words(Some("ss"), None, Some(1.1)), "ss, 1.1x supply");
    let cap = SupplyCap {
        nominal: 1.8,
        highest: 1.95,
        kind: buffa::EnumValue::from(Kind::MODEL_VALIDITY),
        source: "the models".to_string(),
    };
    let above = make(Some("ss"), Some(125.0), Some(1.2));
    assert_eq!(
        crate::fill::at_words(&above, Some(&cap)),
        "ss, 125 °C, 1.083x supply"
    );
    assert_eq!(
        crate::fill::at_cap_note(&above, Some(&cap)),
        Some("supply capped from 1.2 to 1.083 of nominal, 1.95 V".to_string())
    );
    let below = make(Some("tt"), Some(27.0), Some(1.0));
    assert_eq!(
        crate::fill::at_words(&below, Some(&cap)),
        "tt, 27 °C, 1x supply"
    );
    assert_eq!(crate::fill::at_cap_note(&below, Some(&cap)), None);
    let at_cap = make(None, None, Some(cap.scale()));
    assert_eq!(crate::fill::at_cap_note(&at_cap, Some(&cap)), None);
    // A view made on a capped PDK, of a bench whose instance states a supply
    // above the cap, words its condition at the cap and notes both; the HTML
    // and the plain-text summary render the note.
    let bench: &'static str = BENCH
        .replace(
            "at = pvt(corner = \"ss\", temperature = 27, supply = 1.0)",
            "at = pvt(corner = \"ss\", temperature = 27, supply = 1.2)",
        )
        .leak();
    assert_ne!(bench, BENCH);
    let view = made_of_bench_on(
        bench,
        SPEC,
        capped_pdk(),
        None,
        None,
        Vec::new(),
        false,
        false,
    )
    .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")));
    let pinned = view
        .measurements
        .iter()
        .find(|m| m.name == "open_gain")
        .expect("open_gain");
    assert_eq!(pinned.at_words, "ss, 27 °C, 1.083x supply");
    assert_eq!(
        pinned.at_cap_note,
        "supply capped from 1.2 to 1.083 of nominal, 1.95 V"
    );
    let uncapped = made();
    let stated = uncapped
        .measurements
        .iter()
        .find(|m| m.name == "open_gain")
        .expect("open_gain");
    assert_eq!(stated.at_cap_note, "");
    let page = html::render(&view, &html::Options::default(), false, "");
    assert!(
        page.contains(
            "its own condition, whatever its test's; supply capped from 1.2 to 1.083 of nominal, 1.95 V"
        ),
        "{page}"
    );
    let text = crate::summary::render(&view);
    assert!(
        text.contains("(supply capped from 1.2 to 1.083 of nominal, 1.95 V)"),
        "{text}"
    );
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

#[test]
fn omitted_saved_curves_do_not_exhaust_budget_unless_saved_curves_requested() {
    use buffa::{Message, MessageField};
    use figure_rust_proto::ledare::measurements::{Axis, Curve, FieldPlace, Figure, Panel, Side};
    use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
    use spec_fixtures::protocol::{Response, Responses, response::Outcome};
    use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};
    use std::path::PathBuf;

    // 3 corners x 3 temperatures = 9 conditions; 5 favoured (worst, nominal,
    // and worst per distinct axis value) leaving 4 non-favoured conditions.
    const NINE_SPEC: &str = r#"
grid = corners("tt", "ff", "ss") * temperatures(-40, 27, 125)

spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True, doc = "Balanced."),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "response": test(
            conditions = grid,
            measures = [gain := bench().gain],
            expect = [
                at_least(amplitude_db(gain.gain), r().min_gain, label = "gain"),
            ],
        ),
    },
)
"#;

    // Build a synthetic transient with 500 voltage vectors x 300 points:
    // ~308 kB per call in quantized saved-curve bytes, so 9 calls (~2.77 MB)
    // exceed the 2 MB `curves::BUDGET` when saved curves are charged, while
    // 9 small figures + omission records are well under 10 kB.
    let n_vars = 500usize;
    let n_pts = 300usize;
    let mut vectors: Vec<(String, Vec<f64>)> = vec![(
        "time".to_string(),
        (0..n_pts).map(|p| p as f64 * 1e-9).collect(),
    )];
    for v in 1..=n_vars {
        vectors.push((
            format!("v(n{v})"),
            (0..n_pts)
                .map(|p| p as f64 / n_pts as f64 + (v as f64) * 1e-3)
                .collect(),
        ));
    }
    let named: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    let plot = stages_testing::Plot::real("tran", &named);

    let dir = std::env::var("TEST_TMPDIR")
        .map_or_else(|_| std::env::temp_dir(), PathBuf::from)
        .join("fill_omitted_budget");
    let _ = std::fs::remove_dir_all(&dir);
    let ids: Vec<String> = (0..9u32).map(|i| format!("response/{i}/gain/0")).collect();
    let planned: Vec<_> = ids
        .iter()
        .map(|id| {
            (
                id.as_str(),
                spec_runner::compile::Fixture::default(),
                stages_testing::simulation(&[stages_testing::tran()], &[]),
            )
        })
        .collect();
    let mut stages = stages_testing::Pool::new(&dir);
    stages.stage(
        stages_testing::simulations(&planned),
        (0..9)
            .map(|_| stages_testing::Session::of(vec![plot.clone()]))
            .collect(),
    );
    let (compiled, simulations, results) = stages.files();
    let plan_bytes = Preparation {
        invocations: ids
            .iter()
            .enumerate()
            .map(|(at, id)| PreparedInvocation {
                id: id.clone(),
                stages: 1,
                history: vec![Simulated {
                    stage: 0,
                    simulations: vec![u32::try_from(at).expect("nine")],
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec();

    // Measurements ordered so only a subset of the 9 conditions are favoured:
    // tt/27 (cond 1, nominal), ss/125 (cond 8, worst overall and worst ss/125),
    // ff/-40 (cond 3, worst ff and -40), tt/27 (worst tt and 27).
    let grid = [
        ("tt", -40.0, 38.0),
        ("tt", 27.0, 35.0),
        ("tt", 125.0, 39.0),
        ("ff", -40.0, 32.0),
        ("ff", 27.0, 40.0),
        ("ff", 125.0, 41.0),
        ("ss", -40.0, 36.0),
        ("ss", 27.0, 37.0),
        ("ss", 125.0, 31.0),
    ];
    let measurements: Vec<_> = grid
        .iter()
        .map(|&(c, t, v)| measured("response", "gain", c, t, v, 30.0))
        .collect();
    let worst = measurements[8].clone();
    let report = SpecReport {
        block: "//test:amp".to_string(),
        pdk: "test".to_string(),
        module: "amp_0".to_string(),
        netlist: buffa::EnumValue::from(Netlist::SCHEMATIC),
        expectations: vec![ExpectationSummary {
            test: "test_response".to_string(),
            label: "gain".to_string(),
            passed: true,
            evaluations: 9,
            failures: 0,
            worst: MessageField::some(worst),
            ..Default::default()
        }],
        measurements,
        ..Default::default()
    };

    let make_figures = |with_panel: bool| {
        Responses {
            responses: (0..9u32)
                .map(|i| Response {
                    id: format!("response/{i}/gain/0"),
                    outcome: Some(Outcome::Figure(Box::new(Figure {
                        panels: if with_panel {
                            vec![Panel {
                                x: MessageField::some(Axis {
                                    label: "time".into(),
                                    unit: "s".into(),
                                    ..Default::default()
                                }),
                                y: MessageField::some(Axis {
                                    label: "vout".into(),
                                    unit: "V".into(),
                                    ..Default::default()
                                }),
                                curves: vec![Curve {
                                    name: "out".into(),
                                    x: vec![0.0, 1e-9, 2e-9],
                                    y: vec![0.0, 0.5, 1.0],
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }]
                        } else {
                            Vec::new()
                        },
                        fields: if with_panel {
                            vec![FieldPlace {
                                field: "gain".into(),
                                panel: 0,
                                axis: buffa::EnumValue::from(Side::Y),
                                ..Default::default()
                            }]
                        } else {
                            Vec::new()
                        },
                        caption: "Test figure.".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
        .encode_to_vec()
    };

    let extracted_bytes = Responses {
        responses: (0..9u32)
            .map(|i| Response {
                id: format!("response/{i}/gain/0"),
                outcome: Some(crate::testing::probe_result(2.5, 1.2, &[])),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec();

    let make_check = |with_panel: bool| crate::results::Check {
        reports: vec![report.clone()],
        extracted: extracted_bytes.clone(),
        pool: Some(crate::curves::Pool {
            plan: plan_bytes.clone(),
            compiled: compiled.clone(),
            simulations: simulations.clone(),
            results: results.clone(),
            compile_inputs: Vec::new(),
        }),
        figures: vec![make_figures(with_panel)],
        block_under_test: None,
    };

    // 1. Default (without `--saved-curves`): every call has a figure with panels,
    // so saved vectors are omitted and NOT charged -> stays within 2 MB budget,
    // nothing trimmed, and `cv.dr` stays empty.
    let default_view = made_of_options(
        NINE_SPEC,
        Some(make_check(true)),
        None,
        Vec::new(),
        false,
        false,
    )
    .expect("default view");
    let default_res = default_view.schematic.as_option().expect("results");
    let default_curves = default_res.curves.as_option().expect("curves");
    assert!(
        !default_curves.budgeted,
        "omitted saved curves must not budget a page whose figures fit: {:?}",
        default_curves.note
    );
    assert_eq!(default_curves.note, "");
    assert!(default_curves.dropped.is_empty());
    assert_eq!(default_res.figures.len(), 9);
    assert!(default_res.dropped_figure_places.is_empty());
    assert!(default_curves.axes.is_empty());
    assert_eq!(default_curves.calls.len(), 9);
    assert!(
        default_curves
            .calls
            .iter()
            .all(|c| c.analyses.is_empty() && c.omitted_analyses)
    );
    let default_html = html::render(
        &default_view,
        &html::Options {
            saved_curves: false,
            ..html::Options::default()
        },
        true,
        "results",
    );
    assert!(
        default_html.contains("\"om\":{\"response/gain\":[0,1,2,3,4,5,6,7,8]}"),
        "default page should flag all 9 omitted calls in cv.om"
    );
    assert!(!default_html.contains("\"dr\":"));
    assert!(!default_html.contains("\"response/0/gain\":{\"e\":\"\",\"a\":["));

    // 2. With `--saved-curves`: saved vectors ARE embedded and charged ->
    // exceeds 2 MB budget, keeps only the favoured conditions, and records
    // the exact trimmed non-favoured calls in `cv.dr`.
    let saved_view = made_of_options(
        NINE_SPEC,
        Some(make_check(true)),
        None,
        Vec::new(),
        false,
        true,
    )
    .expect("saved_curves view");
    let saved_res = saved_view.schematic.as_option().expect("results");
    let saved_curves = saved_res.curves.as_option().expect("curves");
    assert!(
        saved_curves.budgeted,
        "--saved-curves must charge embedded saved vectors against BUDGET"
    );
    assert!(!saved_curves.note.is_empty());
    assert!(saved_res.figures.len() < 9);
    assert_eq!(
        saved_res.figures.len() + saved_curves.dropped.len(),
        9,
        "every non-favoured call with saved vectors and figure must be in dropped"
    );
    assert!(!saved_res.dropped_figure_places.is_empty());
    assert!(!saved_curves.axes.is_empty());
    assert!(
        saved_curves
            .calls
            .iter()
            .all(|c| !c.analyses.is_empty() && !c.omitted_analyses)
    );
    let saved_html = html::render(
        &saved_view,
        &html::Options {
            saved_curves: true,
            ..html::Options::default()
        },
        true,
        "results",
    );
    assert!(!saved_html.contains("\"om\":"));
    assert!(saved_html.contains("\"dr\":{\"response/gain\":["));
    assert!(saved_html.contains("\"response/8/gain\":{\"e\":\"\",\"a\":["));

    // 3. With `--all-curves --saved-curves`: threshold is lifted even when
    // saved vectors are embedded, so all 9 figures and all 9 decoded calls stay.
    let all_saved_view = made_of_options(
        NINE_SPEC,
        Some(make_check(true)),
        None,
        Vec::new(),
        true,
        true,
    )
    .expect("all_curves + saved_curves view");
    let all_saved_res = all_saved_view.schematic.as_option().expect("results");
    let all_saved_curves = all_saved_res.curves.as_option().expect("curves");
    assert!(!all_saved_curves.budgeted);
    assert!(all_saved_curves.dropped.is_empty());
    assert_eq!(all_saved_res.figures.len(), 9);
    assert_eq!(all_saved_curves.calls.len(), 9);
    assert!(
        all_saved_curves
            .calls
            .iter()
            .all(|c| !c.analyses.is_empty() && !c.omitted_analyses)
    );

    // 4. Panel-less figures keep their saved vectors even without `--saved-curves`,
    // so they ARE charged and still trigger the budget unless `--all-curves` is set.
    let panelless_view = made_of_options(
        NINE_SPEC,
        Some(make_check(false)),
        None,
        Vec::new(),
        false,
        false,
    )
    .expect("panelless view");
    let panelless_curves = panelless_view
        .schematic
        .as_option()
        .and_then(|r| r.curves.as_option())
        .expect("curves");
    assert!(
        panelless_curves.budgeted,
        "panel-less figures keep saved vectors and must charge them"
    );
    assert!(!panelless_curves.dropped.is_empty());

    let panelless_all = made_of_options(
        NINE_SPEC,
        Some(make_check(false)),
        None,
        Vec::new(),
        true,
        false,
    )
    .expect("panelless all_curves view");
    let panelless_all_curves = panelless_all
        .schematic
        .as_option()
        .and_then(|r| r.curves.as_option())
        .expect("curves");
    assert!(!panelless_all_curves.budgeted);
    assert!(panelless_all_curves.dropped.is_empty());
    assert_eq!(panelless_all_curves.calls.len(), 9);
}

#[test]
fn points_axis_writes_text_and_resolves_columns_in_conditions() {
    let spec = r#"
spec(
    dc_states = {"follower": dc_state(bench().follower, typical = True)},
    no_activity = "biased at DC",
    tests = {
        "transitions": test(
            conditions = corners("tt") * points(
                "transition",
                columns = ["before", "after"],
                rows = [
                    [q("0 1"), q("7 1")],
                    [q("3 1"), q("4 1")],
                ],
            ),
            measures = [gain := bench().gain],
            expect = [at_least(amplitude_db(gain.gain), r().min_gain, label = "gain")],
        ),
    },
)
"#;
    let view = made_of(spec, None, None).expect("view fills");
    let conditions = view.tests[0].conditions.as_option().expect("conditions");
    assert_eq!(
        conditions.written,
        "corners(\"tt\") * points(\"transition\", columns = [\"before\", \"after\"], rows = [[q(\"0 1\"), q(\"7 1\")], [q(\"3 1\"), q(\"4 1\")]])"
    );
    assert_eq!(conditions.conditions.len(), 2);
    let swept_of = |index: usize| -> Vec<(&str, &str)> {
        conditions.conditions[index]
            .swept
            .iter()
            .map(|s| {
                (
                    s.name.as_str(),
                    s.value.as_option().map_or("", |v| v.text.as_str()),
                )
            })
            .collect()
    };
    assert_eq!(swept_of(0), vec![("after", "7"), ("before", "0")]);
    assert_eq!(swept_of(1), vec![("after", "4"), ("before", "3")]);
}

#[test]
fn collection_reductions_render_their_expectation_values_and_measures() {
    const REDUCED_SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "spread": test(
            measures = [gain := bench().gain],
            expect = [
                at_most(greatest(gain.outputs.low), q("1 V"), label = "max_low"),
                at_least(least(gain.outputs.low), q("0 V"), label = "min_low"),
                at_most(peak_to_peak(gain.linearity[1:]), q("0.5 1"), label = "lin_pp"),
                at_most(greatest_to_least_ratio(gain.linearity[1:]), q("2 1"), label = "lin_ratio"),
            ],
        ),
    },
)
"#;
    let view = made_of(REDUCED_SPEC, None, None).expect("view builds");
    let got: Vec<(&str, &str, &[String])> = view.tests[0]
        .expectations
        .iter()
        .map(|e| (e.label.as_str(), e.value.as_str(), e.measures.as_slice()))
        .collect();
    let gain = vec!["gain".to_string()];
    assert_eq!(
        got,
        vec![
            ("max_low", "greatest(gain.outputs.low)", gain.as_slice()),
            ("min_low", "least(gain.outputs.low)", gain.as_slice()),
            (
                "lin_pp",
                "peak_to_peak(gain.linearity[1:])",
                gain.as_slice()
            ),
            (
                "lin_ratio",
                "greatest_to_least_ratio(gain.linearity[1:])",
                gain.as_slice()
            ),
        ]
    );
}

#[test]
fn derived_values_link_expectations_and_each_members_to_measures_and_layout() {
    const DERIVED_SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "response": test(
            measures = [
                gain := bench().gain,
                open := bench().open_gain,
            ],
            derived = [
                base := gain.gain,
                shifted := base + q("1 V/V"),
                max_low := greatest(gain.outputs.low),
                open_v := open.gain,
                bound := base - q("2 V/V"),
            ],
            expect = [
                at_least(shifted, bound, label = "shifted"),
                at_most(max_low, q("1 V"), label = "max_low"),
                at_least(
                    each({"closed": amplitude_db(shifted), "open": amplitude_db(open_v)}),
                    r().min_gain,
                    label = "{}_gain",
                ),
            ],
        ),
        "area": test(
            derived = [a := layout().area, padded := a * 1.1],
            expect = [at_most(padded, q("1000 um^2"), label = "area")],
        ),
    },
)
"#;
    let view = made_of(DERIVED_SPEC, None, None).expect("view builds");
    let response = &view.tests[0];
    assert_eq!(response.expectations[0].measures, vec!["gain".to_string()]);
    assert_eq!(response.expectations[1].measures, vec!["gain".to_string()]);
    assert_eq!(
        response.expectations[2].measures,
        vec!["gain".to_string(), "open".to_string()]
    );
    assert_eq!(
        response.expectations[2].members[0].measures,
        vec!["gain".to_string()]
    );
    assert_eq!(
        response.expectations[2].members[1].measures,
        vec!["open".to_string()]
    );
    // Limit reading a derived value reports a clean Unavailable message.
    assert_eq!(
        response.expectations[0].limits[0]
            .evaluated
            .as_option()
            .and_then(|e| e.value.as_ref()),
        Some(&evaluated::Value::Unavailable(
            "derived by the test, as bound".to_string()
        ))
    );
    // `readers` on the measurement instances link back through derived values.
    let gain_inst = view
        .measurements
        .iter()
        .find(|m| m.name == "gain")
        .expect("gain");
    assert_eq!(
        gain_inst.readers[0].expectations,
        vec![
            "shifted".to_string(),
            "max_low".to_string(),
            "{}_gain".to_string(),
        ]
    );
    let open_inst = view
        .measurements
        .iter()
        .find(|m| m.name == "open_gain")
        .expect("open_gain");
    assert_eq!(
        open_inst.readers[0].expectations,
        vec!["{}_gain".to_string()]
    );
    // `reads_layout` propagates through derived values.
    let area = &view.tests[1].expectations[0];
    assert!(area.reads_layout);
    assert!(area.measures.is_empty());
}

/// The net that a probe of a device's terminal or an instance's port is on
/// before layout, as the block's own views name it (`fill::reading_net`;
/// proposals/done/names_and_terminals.md, step 5): a port's, through every port
/// that the terminal's net is of; a net inside the block's instances by
/// them and its name joined by a dot; and none of a net's probe, of a body,
/// which no reading takes, and of what the block hasn't.
#[test]
fn a_probe_of_a_terminal_or_a_pin_is_on_the_net_that_the_views_name() {
    use circuit_rust_proto::ledare::{
        Connection, Device, Instance, Module, Mosfet, Netlist, Package, Port, device, module,
    };
    let mosfet = |name: &str, d: &str, g: &str, s: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: s.to_string(),
            cell: "nfet".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let module_of = |name: &str, ports: &[&str], nets: &[&str], devices, instances| Module {
        name: name.to_string(),
        ports: ports
            .iter()
            .map(|port| Port {
                name: port.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|net| net.to_string()).collect(),
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let circuit = Package {
        top: "amp".to_string(),
        modules: vec![
            module_of(
                "amp",
                &["a", "y", "vss"],
                &["a", "mid", "vss", "y"],
                vec![
                    mosfet("M1", "mid", "a", "vss"),
                    mosfet("M2", "y", "mid", "vss"),
                ],
                vec![Instance {
                    name: "XBUF".to_string(),
                    module: "buf".to_string(),
                    connections: [("i", "mid"), ("o", "y")]
                        .iter()
                        .map(|(port, net)| Connection {
                            port: port.to_string(),
                            net: net.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }],
            ),
            module_of(
                "buf",
                &["i", "o"],
                &["i", "n", "o"],
                vec![mosfet("MB", "n", "i", "o")],
                Vec::new(),
            ),
        ],
        ..Default::default()
    };
    let on = |path: &str| crate::fill::reading_net(Some(&circuit), path);
    assert_eq!(on("DUT/M1.g"), "a");
    assert_eq!(on("DUT/M1.d"), "mid");
    assert_eq!(on("DUT/XBUF.i"), "mid");
    assert_eq!(on("DUT/XBUF/MB.d"), "XBUF.n");
    assert_eq!(on("DUT/XBUF/MB.s"), "y");
    for none in ["DUT/mid", "DUT/XBUF/n", "DUT/M1.b", "DUT/M9.g", "M1.g"] {
        assert_eq!(on(none), "", "{none}");
    }
    assert_eq!(crate::fill::reading_net(None, "DUT/M1.g"), "");
}

const GROUPED_BENCH: &str = r#"
driver = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (18, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN0": vsource(q("0 V"), at = (6, 14)),
        "VIN1": vsource(q("0 V"), at = (6, 22)),
    },
    labels = [
        label(net("drive0"), at = term("VIN0.p")),
        label(net("drive0"), at = port("DUT.inp0")),
        label(net("drive1"), at = term("VIN1.p")),
        label(net("drive1"), at = port("DUT.inp1")),
        label(net("out"), at = port("DUT.out")),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN0.n")),
        label(net("vss"), at = term("VIN1.n")),
        label(net("vss"), at = port("DUT.vss")),
    ],
)

bench(
    measurements = {
        "drive": probe(
            driver,
            output = net("out"),
            source = source("VIN0"),
            bit_sources = sources_for(dut_port_group("inputs"), [source("VIN0"), source("VIN1")], terminal = "p"),
            start = q("1 kHz"),
        ),
    },
)
"#;

#[test]
fn sources_for_populates_ordered_port_group_binding_with_and_without_scenes() {
    for with_scenes in [true, false] {
        let view = made_grouped_port_binding(GROUPED_BENCH, with_scenes)
            .unwrap_or_else(|errs| panic!("with_scenes={with_scenes}: {}", errs.join("\n")));
        let drive = view
            .measurements
            .iter()
            .find(|m| m.name == "drive")
            .expect("drive");
        let role = drive
            .roles
            .iter()
            .find(|r| r.field == "bit_sources")
            .expect("bit_sources role");
        assert_eq!(role.binds, "source");
        assert_eq!(role.names, vec!["VIN0", "VIN1"]);
        let pg = role.port_group.as_option().expect("port_group populated");
        assert_eq!(pg.group, "inputs");
        assert_eq!(pg.terminal, "p");
        let rows: Vec<(&str, &str, &str, &str, &str)> = pg
            .members
            .iter()
            .map(|m| {
                (
                    m.port.as_str(),
                    m.dut_port.as_str(),
                    m.source.as_str(),
                    m.source_terminal.as_str(),
                    m.net.as_str(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("inp0", "DUT.inp0", "VIN0", "VIN0.p", "drive0"),
                ("inp1", "DUT.inp1", "VIN1", "VIN1.p", "drive1"),
            ]
        );
    }

    // Invalid binding (swapped sources) fails before bench_view builds.
    let swapped = GROUPED_BENCH.replace(
        r#"[source("VIN0"), source("VIN1")]"#,
        r#"[source("VIN1"), source("VIN0")]"#,
    );
    let errs = made_grouped_port_binding(Box::leak(swapped.into_boxed_str()), true)
        .expect_err("swapped sources must fail before view construction");
    let joined = errs.join("\n");
    assert!(
        joined.contains("VIN1.p") && joined.contains("DUT.inp0"),
        "expected swapped port diagnostic, got: {joined}"
    );
}
