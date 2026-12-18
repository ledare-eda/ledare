// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A line's expectation, an `each` member's, and the tightness rule's order.

use measurement_rust_proto::ledare::Measurement;

use crate::curves::kept_conditions;
use crate::proto;
use crate::results::{MarginRatio, decibel_percent, ratio_of, tightest, tightest_first, tightness};
use crate::statistic::level_decibels;

fn measured(unit: &str, margin: f64, relative: Option<f64>) -> Measurement {
    Measurement {
        unit: unit.into(),
        margin,
        relative_margin: relative.unwrap_or(0.0),
        no_relative_margin: relative.is_none(),
        ..Default::default()
    }
}

#[test]
fn a_decibel_margin_ranks_by_the_ratio_that_it_stands_for() {
    let amplitude = MarginRatio {
        multiplier: 20.0,
        stated: true,
    };
    // The report's relative margin where it has one.
    assert_eq!(
        tightness(&measured("Hz", 5.0, Some(0.25)), amplitude),
        Some((0.25, false))
    );
    // Of an amplitude's ratio, 20 log10; of a power's, 10 log10.
    let (found, written) = tightness(&measured("dB", 0.5656, None), amplitude).unwrap();
    assert!(written && (found - (10f64.powf(0.5656 / 20.0) - 1.0)).abs() < 1e-12);
    // A margin against a level is of its linear unit's power degree, a
    // level's density's too: 3 dB of a power is 99.5 %.
    for unit in ["dBm", "dBW", "dBm/Hz", "dBm/kHz"] {
        let ratio = ratio_of(level_decibels(unit));
        assert_eq!(
            ratio,
            MarginRatio {
                multiplier: 10.0,
                stated: true
            },
            "{unit}"
        );
        let (power, written) = tightness(&measured(unit, 3.0, None), ratio).unwrap();
        assert!(written && (power - 0.995_262_315).abs() < 1e-9, "{power}");
    }
    for unit in ["dBV", "dBV/Hz^(1/2)"] {
        assert_eq!(ratio_of(level_decibels(unit)), amplitude, "{unit}");
    }
    // A margin in plain dB, which says no ratio whatever made it, is ranked
    // as an amplitude's and written without a percentage; a density of dB
    // alike.
    for unit in ["dB", "dB/Hz"] {
        assert_eq!(level_decibels(unit), None, "{unit}");
        let ratio = ratio_of(level_decibels(unit));
        assert_eq!(
            ratio,
            MarginRatio {
                multiplier: 20.0,
                stated: false
            }
        );
        let (found, written) = tightness(&measured(unit, 0.5656, None), ratio).unwrap();
        assert!(!written && (found - (10f64.powf(0.5656 / 20.0) - 1.0)).abs() < 1e-12);
    }
    // Neither: no tightness, which ranks after those that have one.
    assert_eq!(tightness(&measured("V", 0.1, None), amplitude), None);
    assert_eq!(decibel_percent(0.0673), "≈ +6.7%");
}

fn line(label: &str, passed: bool, checked: bool, worst: Option<(f64, bool)>) -> proto::Line {
    let cell = match worst {
        Some((tightness, ranked)) => proto::Cell {
            measured: true,
            tightness,
            ranked,
            ..Default::default()
        },
        None => proto::Cell {
            error: "the solver didn't converge".into(),
            ..Default::default()
        },
    };
    proto::Line {
        label: label.into(),
        passed,
        checked,
        worst: if worst.is_some() { 0 } else { -1 },
        cells: vec![cell],
        ..Default::default()
    }
}

#[test]
fn the_tightest_first_a_failed_measurement_then_by_tightness() {
    let results = proto::Results {
        lines: vec![
            line("a", true, true, Some((0.2, true))),
            line("b", false, true, Some((-0.1, true))),
            line("c", true, true, Some((0.05, true))),
            line("d", true, false, Some((0.0, false))),
            line("e", false, true, None),
            line("f", true, true, Some((0.0, false))),
            line("g", false, true, Some((0.0, false))),
        ],
        ..Default::default()
    };
    let ranks = tightest_first(&results);
    let mut order: Vec<(usize, &str)> = results
        .lines
        .iter()
        .zip(&ranks)
        .map(|(l, (rank, _))| (*rank, l.label.as_str()))
        .collect();
    order.sort();
    let order: Vec<&str> = order.into_iter().map(|(_, l)| l).collect();
    assert_eq!(order, ["e", "g", "b", "c", "a", "f", "d"]);
    let groups: Vec<u8> = ranks.iter().map(|(_, g)| *g).collect();
    assert_eq!(groups, [2, 2, 2, 4, 0, 3, 1]);
    // The page's header and the summary name the same line.
    // The page's header and the summary name the same line: the first
    // that has a tightness, a failure's first.
    assert_eq!(tightest(&results).map(|l| l.label.as_str()), Some("b"));
}

#[test]
fn past_the_budget_each_axis_value_is_kept_at_its_worst() {
    // Three corners by two temperatures by three supplies, of margins
    // that the corner, the temperature and the supply each lower.
    let mut conditions = Vec::new();
    for corner in ["tt", "ss", "ff"] {
        for temperature_c in [-40.0, 125.0] {
            for supply_scale in [0.9, 1.0, 1.1] {
                conditions.push(proto::Condition {
                    corner: corner.into(),
                    temperature_c,
                    supply_scale,
                    ..Default::default()
                });
            }
        }
    }
    let margin = |c: &proto::Condition| {
        let corner = match c.corner.as_str() {
            "tt" => 3.0,
            "ss" => 1.0,
            _ => 2.0,
        };
        let hot = if c.temperature_c > 0.0 { -0.5 } else { 0.0 };
        let supply = match c.supply_scale {
            s if s < 0.95 => -0.2,
            s if s > 1.05 => -0.1,
            _ => 0.0,
        };
        corner + hot + supply
    };
    let mut cells: Vec<proto::Cell> = conditions
        .iter()
        .enumerate()
        .map(|(i, c)| proto::Cell {
            condition: u32::try_from(i).unwrap(),
            measured: true,
            margin: margin(c),
            ..Default::default()
        })
        .collect();
    // Ranked as the report ranks margins of no relative margin.
    let read: Vec<Measurement> = cells
        .iter()
        .map(|c| Measurement {
            margin: c.margin,
            no_relative_margin: true,
            passed: true,
            ..Default::default()
        })
        .collect();
    for (rank, at) in crate::results::worst_first(&read).into_iter().enumerate() {
        cells[at].rank = u32::try_from(rank + 1).unwrap();
    }
    let ours = proto::Line {
        worst: 9,
        cells,
        ..Default::default()
    };
    let theirs = proto::Line {
        worst: 5,
        ..Default::default()
    };
    let kept = kept_conditions(&conditions, &ours, Some(&theirs));
    let mut expected = std::collections::BTreeSet::from([3, 5, 6, 9, 10, 11, 15]);
    if let Ok(nominal) = u32::try_from(crate::results_html::nominal(&conditions)) {
        expected.insert(nominal);
    }
    assert_eq!(kept, expected);
    assert!(kept.len() <= 12, "a dozen of 18 at most");
}

#[test]
fn a_line_of_each_is_its_members_expectation() {
    let test = crate::proto::Test {
        name: "swing".into(),
        expectations: vec![crate::proto::Expectation {
            label: "gain_at_{}".into(),
            value: r#"each({"low": low.gain, "high": high.gain})"#.into(),
            measures: vec!["low".into(), "high".into()],
            members: ["low", "high"]
                .iter()
                .map(|key| crate::proto::EachMember {
                    key: (*key).into(),
                    label: format!("gain_at_{key}"),
                    value: format!("{key}.gain"),
                    measures: vec![(*key).into()],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let of = |label: &str| crate::results::owner(&test, &|_| None, label);
    let low = crate::results::expectation_of(&test, &of("gain_at_low")).unwrap();
    assert_eq!(
        (low.value.as_str(), low.measures.as_slice()),
        ("low.gain", &["low".to_string()][..])
    );
    assert_eq!(
        crate::results_html::judged_field(&low),
        Some(crate::results_html::JudgedField::Bare("low", "gain".into()))
    );
    assert!(low.members.is_empty());
    // A label that no declared member has is of no line of it, never the
    // whole expectation's by its pattern.
    assert!(crate::results::expectation_of(&test, &of("gain_at_mid")).is_none());
    // A line is of the expectation and key that the reader found it of.
    let line = |expectation: &str, key: Option<&str>| crate::proto::Line {
        expectation: expectation.into(),
        key: key.map(str::to_string),
        ..Default::default()
    };
    let high = crate::results::line_expectation(&test, &line("gain_at_{}", Some("high"))).unwrap();
    assert_eq!(high.value, "high.gain");
    assert!(crate::results::line_expectation(&test, &line("", None)).is_none());
}

// The report's own order of nearest failing (expectations::order), which
// the page ships and every part of it reads.
mod report_order {
    use measurement_rust_proto::ledare::Measurement;

    use crate::proto;
    use crate::results::worst_first;

    fn read(margin: f64, relative: Option<f64>, passed: bool) -> Measurement {
        Measurement {
            margin,
            relative_margin: relative.unwrap_or(0.0),
            no_relative_margin: relative.is_none(),
            passed,
            ..Default::default()
        }
    }

    #[test]
    fn the_report_ranks_by_relative_margin_where_every_measurement_has_one() {
        // Lower limits of 1 V and 100 V, readings of 1.1 V and 101 V: +10 %
        // and +1 %; the second is the worse, though its margin is larger.
        let both = [read(0.1, Some(0.1), true), read(1.0, Some(0.01), true)];
        assert_eq!(worst_first(&both), [1, 0]);
        // Where one has no relative margin, all go by margin.
        let one = [read(0.1, None, true), read(1.0, Some(0.01), true)];
        assert_eq!(worst_first(&one), [0, 1]);
    }

    #[test]
    fn a_failure_before_a_pass_at_one_figure_and_a_figure_that_isnt_a_number_first() {
        let tied = [read(0.0, None, true), read(-0.0, None, false)];
        assert_eq!(worst_first(&tied), [1, 0]);
        let nan = [
            read(-1.0, None, false),
            read(f64::NAN, None, true),
            read(2.0, None, true),
        ];
        assert_eq!(worst_first(&nan), [1, 0, 2]);
        // Ties keep their order.
        let even = [read(1.0, None, true), read(1.0, None, true)];
        assert_eq!(worst_first(&even), [0, 1]);
    }

    fn condition(corner: &str, temperature: f64) -> proto::Condition {
        proto::Condition {
            corner: corner.into(),
            temperature_c: temperature,
            supply_scale: 1.0,
            ..Default::default()
        }
    }

    #[test]
    fn the_kept_conditions_are_each_axis_values_worst_by_the_reports_order() {
        // Corner by temperature: by the report's order (rank, 1 the worst)
        // the worst of tt and of 80 °C is the second, of ss and of 60 °C the
        // third; by margin alone they would be the first and the fourth.
        let conditions = [
            condition("tt", 60.0),
            condition("tt", 80.0),
            condition("ss", 60.0),
            condition("ss", 80.0),
        ];
        let cell = |i: u32, margin: f64, rank: u32| proto::Cell {
            condition: i,
            measured: true,
            margin,
            rank,
            ..Default::default()
        };
        let line = proto::Line {
            worst: 1,
            cells: vec![
                cell(0, 0.05, 3),
                cell(1, 1.0, 1),
                cell(2, 2.0, 2),
                cell(3, 0.01, 4),
            ],
            ..Default::default()
        };
        let kept = crate::curves::kept_conditions(&conditions, &line, None);
        assert_eq!(kept.into_iter().collect::<Vec<_>>(), [1, 2]);
    }
}

// A Monte Carlo line's samples: the samples of a member of a collection.
mod samples {
    use std::sync::Arc;

    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::reflect::{DynamicMessage, Value as Field};
    use spec_format::model::Expression;

    use crate::results::{key_path, member_path};
    use crate::testing::{descriptors, message, probe_result_with_outputs, quantity};

    #[test]
    fn a_results_key_is_shown_as_the_spec_reads_it_back() {
        // A key with an invisible character, which Rust's Debug would
        // write `\u{200b}`, a form that the spec's reader refuses.
        let pool = Arc::new(DescriptorPool::new(descriptors()).expect("a pool"));
        let key = "out\u{200b}";
        let mut span =
            DynamicMessage::new_by_name(pool.clone(), "ledare.bench_view_test.ProbeSpan")
                .expect("a span");
        span.merge(&message(
            &pool,
            "ledare.bench_view_test.ProbeSpan",
            vec![("low", quantity(&pool, 0.1, "V"))],
        ))
        .expect("the span");
        let mut result =
            DynamicMessage::new_by_name(pool.clone(), "ledare.bench_view_test.ProbeResult")
                .expect("a result");
        let outputs = pool
            .message(result.message_index())
            .field_by_name("outputs")
            .expect("outputs");
        buffa_descriptor::reflect::ReflectMessageMut::try_set(
            &mut result,
            outputs,
            Field::Map(buffa_descriptor::reflect::MapValue::from_entries(vec![(
                buffa_descriptor::reflect::MapKey::String(key.to_string()),
                Field::Message(span),
            )])),
        )
        .expect("the outputs");
        let mut fields = Vec::new();
        crate::results::flatten(&pool, &result, "gain", &mut fields);
        let shown = fields
            .iter()
            .find(|f| f.path.ends_with(".low"))
            .map(|f| f.path.clone())
            .unwrap_or_else(|| panic!("the low figure: {fields:?}"));
        let read = spec_format::tree(
            &Expression {
                text: shown.clone(),
                ..Default::default()
            },
            true,
        )
        .unwrap_or_else(|errors| panic!("{shown} reads: {errors:?}"));
        let quantity::evaluator::Node::Name(path) = &read.tree.node else {
            panic!("{shown} is a name");
        };
        assert!(
            path.contains(&spec_format::key_part(key)),
            "{shown}: {path:?}"
        );
    }

    #[test]
    fn a_members_line_reads_its_own_element_of_the_collection_by_its_exact_label() {
        // A result of three codes' linearity, as current_dac's
        // `each(3 * sigma(curves.linearity))` reads, labelled "{}_3sigma".
        let pool = Arc::new(DescriptorPool::new(descriptors()).expect("a pool"));
        let codes = Field::List(vec![
            quantity(&pool, 0.1, "1"),
            quantity(&pool, 0.2, "1"),
            quantity(&pool, 0.3, "1"),
        ]);
        let bytes = message(
            &pool,
            "ledare.bench_view_test.ProbeResult",
            vec![("linearity", codes)],
        );
        let mut result =
            DynamicMessage::new_by_name(pool.clone(), "ledare.bench_view_test.ProbeResult")
                .expect("the message");
        result.merge(&bytes).expect("the result");
        let path = ["linearity".to_string()];
        let crossing = spec_fixtures::scope::crossing(&pool, &result, "curves", &path)
            .expect("a walk")
            .expect("a crossing");
        let element = member_path(&crossing, &path, "{}_3sigma", "1_3sigma").expect("its element");
        let (value, _) =
            spec_fixtures::scope::read(&pool, &result, "curves", &element).expect("a figure");
        assert_eq!(value.value, 0.2);
        // A label that no key gives, or a pattern of no key, is refused.
        assert!(member_path(&crossing, &path, "{}_3sigma", "7_3sigma").is_err());
        assert!(member_path(&crossing, &path, "{}_3sigma", "1_3sigma_x").is_err());
        assert!(member_path(&crossing, &path, "linearity", "linearity").is_err());
    }

    #[test]
    fn key_path_resolves_unsliced_sliced_and_map_crossings() {
        let pool = Arc::new(DescriptorPool::new(descriptors()).expect("a pool"));
        let spec_fixtures::protocol::response::Outcome::Result(packed) = probe_result_with_outputs(
            2.0,
            1.0,
            &[0.1, 0.2, 0.3, 0.4],
            &[("", 0.15, 1.5), ("outa", 0.25, 3.1), ("outb", 0.24, 3.05)],
        ) else {
            panic!("a result");
        };
        let mut result =
            DynamicMessage::new_by_name(pool.clone(), &packed.type_name).expect("the message");
        result.merge(&packed.payload).expect("the result");

        // Unsliced list: keyed by 0-based index.
        let whole = ["linearity".to_string()];
        let crossing = spec_fixtures::scope::crossing(&pool, &result, "weights", &whole)
            .expect("a walk")
            .expect("a crossing");
        let element = key_path(&crossing, &whole, "2").expect("code 2");
        assert_eq!(
            spec_fixtures::scope::read(&pool, &result, "weights", &element)
                .expect("a figure")
                .0
                .value,
            0.3
        );
        assert!(key_path(&crossing, &whole, "9").is_err());

        // Sliced list [1:3]: keyed by whole-list index (1 and 2, not 0 or 3).
        let parsed = spec_format::tree(
            &Expression {
                text: "weights.linearity[1:3]".into(),
                ..Default::default()
            },
            true,
        )
        .expect("a slice");
        let sliced = parsed.names()[0].0[1..].to_vec();
        let crossing = spec_fixtures::scope::crossing(&pool, &result, "weights", &sliced)
            .expect("a walk")
            .expect("a crossing");
        let element = key_path(&crossing, &sliced, "2").expect("code 2");
        assert_eq!(
            spec_fixtures::scope::read(&pool, &result, "weights", &element)
                .expect("a figure")
                .0
                .value,
            0.3
        );
        assert!(key_path(&crossing, &sliced, "0").is_err());
        assert!(key_path(&crossing, &sliced, "3").is_err());

        // Map of messages (outputs.low): keyed by map key, empty key too.
        let mapped = ["outputs".to_string(), "low".to_string()];
        let crossing = spec_fixtures::scope::crossing(&pool, &result, "weights", &mapped)
            .expect("a walk")
            .expect("a crossing");
        let outb = key_path(&crossing, &mapped, "outb").expect("outb");
        assert_eq!(
            spec_fixtures::scope::read(&pool, &result, "weights", &outb)
                .expect("a figure")
                .0
                .value,
            0.24
        );
        let empty = key_path(&crossing, &mapped, "").expect("empty key");
        assert_eq!(
            spec_fixtures::scope::read(&pool, &result, "weights", &empty)
                .expect("a figure")
                .0
                .value,
            0.15
        );
        assert!(key_path(&crossing, &mapped, "outc").is_err());
    }
}

// Which of the spec's expectations a report's line is of.
mod owners {
    use crate::proto;
    use crate::results::{Owner, expectation_of, owner};

    /// The keys of no collection: of a test of no collection's expectation.
    fn none(_: usize) -> Option<Vec<String>> {
        None
    }

    /// The keys of the collection that the expectation `index` reads.
    fn keyed(index: usize, keys: &'static [&'static str]) -> impl Fn(usize) -> Option<Vec<String>> {
        move |i| (i == index).then(|| keys.iter().map(|k| (*k).to_string()).collect())
    }

    fn expectation(label: &str, members: &[&str]) -> proto::Expectation {
        proto::Expectation {
            label: label.into(),
            value: format!("{label}.value"),
            members: members
                .iter()
                .map(|key| proto::EachMember {
                    key: (*key).into(),
                    label: label.replacen("{}", key, 1),
                    value: format!("{key}.gain"),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn test(expectations: Vec<proto::Expectation>) -> proto::Test {
        proto::Test {
            name: "t".into(),
            expectations,
            ..Default::default()
        }
    }

    #[test]
    fn a_literal_label_is_its_own_expectations_never_a_patterns() {
        // `gain_{}` declares only `low`; `gain_high` is another expectation.
        let t = test(vec![
            expectation("gain_{}", &["low"]),
            expectation("gain_high", &[]),
        ]);
        assert_eq!(owner(&t, &none, "gain_high"), Owner::Of(1, None));
        assert_eq!(
            expectation_of(&t, &owner(&t, &none, "gain_high"))
                .unwrap()
                .value,
            "gain_high.value"
        );
        assert_eq!(
            owner(&t, &none, "gain_low"),
            Owner::Of(0, Some("low".into()))
        );
        assert_eq!(
            expectation_of(&t, &owner(&t, &none, "gain_low"))
                .unwrap()
                .value,
            "low.gain"
        );
        // A key that `gain_{}` doesn't declare is no line of it.
        assert!(matches!(owner(&t, &none, "gain_mid"), Owner::Unowned(_)));
        assert!(expectation_of(&t, &owner(&t, &none, "gain_mid")).is_none());
    }

    #[test]
    fn a_collections_line_is_of_the_one_pattern_that_gives_it_with_a_key_of_the_collection() {
        let t = test(vec![
            expectation("{}_3sigma", &[]),
            expectation("area", &[]),
        ]);
        let codes = keyed(0, &["0", "1", "7"]);
        assert_eq!(
            owner(&t, &codes, "7_3sigma"),
            Owner::Of(0, Some("7".into()))
        );
        assert_eq!(owner(&t, &codes, "area"), Owner::Of(1, None));
        // No key at all is no member.
        assert!(matches!(owner(&t, &codes, "_3sigma"), Owner::Unowned(_)));
        // A key that the measured collection doesn't have is no member.
        assert_eq!(
            owner(&t, &keyed(0, &["0", "1"]), "7_3sigma"),
            Owner::Unowned(
                "the report's line 7_3sigma is of no expectation of the spec: {}_3sigma gives it with the key 7, which the collection that it reads doesn't have (0, 1)".into()
            )
        );
        // Nor where no extracted result gives the collection's keys.
        assert_eq!(
            owner(&t, &none, "7_3sigma"),
            Owner::Unowned(
                "the report's line 7_3sigma is of no expectation of the spec: {}_3sigma gives it with the key 7, but no extracted result gives the keys of the collection that it reads".into()
            )
        );
    }

    #[test]
    fn an_empty_key_of_the_collection_gives_its_label_as_the_runners_does() {
        // A map's empty key, which the runner takes as any other, and
        // labels `gain_` (several.rs, `Expectations::new`).
        let t = test(vec![expectation("gain_{}", &[])]);
        assert_eq!(
            owner(&t, &keyed(0, &["", "low"]), "gain_"),
            Owner::Of(0, Some(String::new()))
        );
        assert!(matches!(
            owner(&t, &keyed(0, &["low"]), "gain_"),
            Owner::Unowned(_)
        ));
    }

    #[test]
    fn a_literal_label_that_a_collections_pattern_also_gives_is_ambiguous() {
        // `gain_high` stated, and `gain_{}` across a collection of keys
        // `low` and `high`: both give `gain_high`, which no guess settles.
        let t = test(vec![
            expectation("gain_high", &[]),
            expectation("gain_{}", &[]),
        ]);
        assert_eq!(
            owner(&t, &keyed(1, &["low", "high"]), "gain_high"),
            Owner::Unowned(
                "the report's line gain_high is of several of the spec's expectations: gain_high, gain_{}".into()
            )
        );
        // Where the collection has no such key, the literal's alone.
        assert_eq!(
            owner(&t, &keyed(1, &["low"]), "gain_high"),
            Owner::Of(0, None)
        );
        assert_eq!(
            owner(&t, &keyed(1, &["low"]), "gain_low"),
            Owner::Of(1, Some("low".into()))
        );
    }

    #[test]
    fn an_ambiguous_or_unmatched_line_says_so() {
        // Two collections' patterns, each of whose collections has the key
        // that gives the label.
        let t = test(vec![expectation("a_{}", &[]), expectation("{}_b", &[])]);
        let both = |i: usize| Some(vec![if i == 0 { "x_b" } else { "a_x" }.to_string()]);
        let Owner::Unowned(why) = owner(&t, &both, "a_x_b") else {
            panic!("owned");
        };
        assert_eq!(
            why,
            "the report's line a_x_b is of several of the spec's expectations: a_{}, {}_b"
        );
        let Owner::Unowned(why) = owner(&t, &none, "zzz") else {
            panic!("owned");
        };
        assert_eq!(
            why,
            "the report's line zzz is of no expectation of the spec"
        );
        // Two expectations of one literal label.
        let twice = test(vec![expectation("x", &[]), expectation("x", &[])]);
        assert!(matches!(owner(&twice, &none, "x"), Owner::Unowned(_)));
    }
}

// The join from a report's recorded conditions to the test's, by identity:
// one cell of each distinct condition, in any order, from any shard.
mod join {
    use measurement_rust_proto::ledare::{
        Condition as Recorded, Every, EveryMember, NamedQuantity,
    };
    use quantity_rust_proto::ledare::Quantity;
    use spec_report_rust_proto::ledare::{SpecReport, TestError};

    use crate::proto;
    use crate::results::{condition_identity, recorded_identity};
    use crate::testing::{Netlist, check, made_of, measured};

    fn q(value: f64, unit: &str) -> Quantity {
        Quantity {
            value: Some(value),
            unit: Some(unit.into()),
            ..Default::default()
        }
    }

    fn axis(name: &str, value: f64, unit: &str) -> proto::Swept {
        proto::Swept {
            name: name.into(),
            value: buffa::MessageField::some(proto::Figure {
                value,
                unit: unit.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// A test's condition: tt, 27 °C, 1.8 V, iin 1 A.
    fn base() -> proto::Condition {
        proto::Condition {
            corner: "tt".into(),
            temperature_c: 27.0,
            supply_scale: 1.0,
            vdd: 1.8,
            swept: vec![axis("iin", 1.0, "A")],
            ..Default::default()
        }
    }

    /// `condition` as a report records it.
    fn recorded(condition: &proto::Condition) -> Recorded {
        Recorded {
            corner: condition.corner.clone(),
            passive_corner: condition.passive_corner.clone(),
            temperature: buffa::MessageField::some(q(condition.temperature_c, "degC")),
            vdd: buffa::MessageField::some(q(condition.vdd, "V")),
            swept: condition
                .swept
                .iter()
                .map(|s| {
                    let figure = s.value.as_option().expect("a value");
                    NamedQuantity {
                        name: s.name.clone(),
                        quantity: buffa::MessageField::some(q(figure.value, &figure.unit)),
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_conditions_identity_holds_every_field_that_can_change_a_result() {
        // What the runner's `resolve` sets of a test's condition: its
        // corner, its passive corner, its temperature, its supply and each
        // axis of the block's own, by its name, value and unit; and of a
        // recorded condition its sample, which no test's condition has.
        let same = condition_identity(&base());
        assert_eq!(recorded_identity(&recorded(&base())), Some(same.clone()));
        let change = |f: &dyn Fn(&mut proto::Condition)| {
            let mut c = base();
            f(&mut c);
            c
        };
        let others = [
            ("corner", change(&|c| c.corner = "ss".into())),
            (
                "passive corner",
                change(&|c| c.passive_corner = "ff".into()),
            ),
            (
                "temperature",
                change(&|c| c.temperature_c = 27.000_000_000_000_004),
            ),
            ("supply", change(&|c| c.vdd = 1.800_000_000_000_000_2)),
            (
                "an axis's last digit",
                change(&|c| c.swept = vec![axis("iin", 1.000_000_000_000_000_2, "A")]),
            ),
            (
                "an axis's unit",
                change(&|c| c.swept = vec![axis("iin", 1.0, "mA")]),
            ),
            (
                "an axis's name",
                change(&|c| c.swept = vec![axis("ibias", 1.0, "A")]),
            ),
            (
                "another axis",
                change(&|c| c.swept.push(axis("vcm", 0.9, "V"))),
            ),
        ];
        for (what, other) in &others {
            let found = condition_identity(other);
            assert_ne!(found, same, "{what}");
            assert_eq!(recorded_identity(&recorded(other)), Some(found), "{what}");
        }
        // The typical passive corner, written or not, is one corner.
        assert_eq!(
            condition_identity(&change(&|c| c.passive_corner = "tt".into())),
            same
        );
        // A Monte Carlo sample's recorded condition is none of a test's.
        let mut sampled = recorded(&base());
        sampled.sample = 3;
        assert_ne!(recorded_identity(&sampled), Some(same));
    }

    /// The tests' spec, `response`'s conditions overlapping products: tt,
    /// -40 °C stated twice, which the runner's `resolve` keeps both of, at
    /// its indices 0 and 4.
    const OVERLAPPING: &str = "pvt + corners(\"tt\") * temperatures(-40)";

    fn overlapping() -> &'static str {
        Box::leak(
            crate::testing::SPEC
                .replace("conditions = pvt,", &format!("conditions = {OVERLAPPING},"))
                .into_boxed_str(),
        )
    }

    /// A shard's report of `response/gain`, of `values` at their corners
    /// and temperatures, each at least 30 dB, in this order, and its
    /// summary.
    fn shard(values: &[(&str, f64, f64)]) -> SpecReport {
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])
            .reports
            .remove(0);
        found.measurements = values
            .iter()
            .map(|(corner, t, v)| measured("response", "gain", corner, *t, *v, 30.0))
            .collect();
        found.errors.clear();
        let summary = &mut found.expectations[0];
        summary.worst = buffa::MessageField::some(
            found
                .measurements
                .iter()
                .min_by(|a, b| a.margin.total_cmp(&b.margin))
                .cloned()
                .expect("a worst"),
        );
        summary.evaluations = i32::try_from(values.len()).unwrap();
        summary.failures = 0;
        summary.passed = true;
        found
    }

    fn view_of(reports: Vec<SpecReport>) -> Result<proto::BenchView, Vec<String>> {
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        found.reports = reports;
        made_of(overlapping(), Some(found), None)
    }

    /// Of `view`, `response`'s conditions, each its name and its runner's
    /// indices, and `gain`'s cells, each its value and its evaluations.
    #[allow(clippy::type_complexity)]
    fn gain(view: &proto::BenchView) -> (Vec<(String, Vec<u32>)>, Vec<(Option<f64>, Vec<String>)>) {
        let response = view
            .tests
            .iter()
            .find(|t| t.name == "response")
            .expect("response");
        let conditions = response
            .conditions
            .as_option()
            .expect("conditions")
            .conditions
            .iter()
            .map(|c| (crate::summary::short_condition(c), c.indices.clone()))
            .collect();
        let line = view
            .schematic
            .as_option()
            .expect("results")
            .lines
            .iter()
            .find(|l| l.label == "gain")
            .expect("gain");
        let cells = line
            .cells
            .iter()
            .map(|c| (c.measured.then_some(c.value), c.evaluations.clone()))
            .collect();
        (conditions, cells)
    }

    #[test]
    fn a_condition_stated_twice_is_one_cell_whatever_order_its_shards_come_in() {
        // Three shards, the runner's cases dealt round-robin by index:
        // tt -40 °C at 0 and 4 is in the first and the second, which the
        // merge joins in the order that it is given them.
        let shards = [
            shard(&[("tt", -40.0, 34.0), ("ss", 125.0, 32.0)]),
            shard(&[("tt", 125.0, 31.0), ("tt", -40.0, 34.0)]),
            shard(&[("ss", -40.0, 33.0)]),
        ];
        for order in [[0, 1, 2], [1, 0, 2], [2, 1, 0]] {
            let given: Vec<SpecReport> = order.iter().map(|i| shards[*i].clone()).collect();
            let merged = reading::merges::merge(&given).expect("merged");
            let view = view_of(merged).expect("a view");
            let (conditions, cells) = gain(&view);
            assert_eq!(
                conditions,
                [
                    ("tt, -40 °C".to_string(), vec![0, 4]),
                    ("tt, 125 °C".to_string(), vec![1]),
                    ("ss, -40 °C".to_string(), vec![2]),
                    ("ss, 125 °C".to_string(), vec![3]),
                ],
                "{order:?}"
            );
            assert_eq!(
                cells,
                [
                    (Some(34.0), vec![]),
                    (Some(31.0), vec![]),
                    (Some(33.0), vec![]),
                    (Some(32.0), vec![]),
                ],
                "{order:?}"
            );
            let results = view.schematic.as_option().expect("results");
            assert_eq!(
                results
                    .lines
                    .iter()
                    .find(|l| l.label == "gain")
                    .unwrap()
                    .worst,
                1
            );
            assert!(
                results.notes.iter().all(|n| !n.contains("order")),
                "{:?}",
                results.notes
            );
        }
    }

    #[test]
    fn a_repeat_whose_other_case_erred_is_measured_by_the_one_that_did_not() {
        // One measurement fewer than the test states tt -40 °C: its other
        // case stopped before its line.
        let mut report = shard(&[
            ("tt", -40.0, 34.0),
            ("tt", 125.0, 31.0),
            ("ss", -40.0, 33.0),
            ("ss", 125.0, 32.0),
        ]);
        let base = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])
            .reports
            .remove(0);
        let mut erred: TestError = base.errors[0].clone();
        erred.condition = report.measurements[0].condition.clone();
        report.errors.push(erred);
        let view = view_of(vec![report]).expect("a view");
        let (conditions, cells) = gain(&view);
        assert_eq!(conditions[0].1, vec![0, 4]);
        assert_eq!(cells[0], (Some(34.0), vec![]));
    }

    #[test]
    fn several_evaluations_under_one_label_at_one_condition_show_the_worst_and_list_them_all() {
        // A literal `gain` and an `each` member labelled `gain` both
        // evaluated at tt -40 °C, to different values: neither dropped, the
        // cell the one that the report's own rule ranks worst.
        let report = shard(&[
            ("tt", -40.0, 34.0),
            ("tt", 125.0, 31.0),
            ("ss", -40.0, 33.0),
            ("tt", -40.0, 31.5),
            ("ss", 125.0, 32.0),
        ]);
        let view = view_of(vec![report]).expect("a view");
        let (_, cells) = gain(&view);
        let (value, evaluations) = &cells[0];
        assert_eq!(*value, Some(31.5));
        assert_eq!(evaluations.len(), 2, "{evaluations:?}");
        assert!(evaluations[0].starts_with("31.5 dB"), "{evaluations:?}");
        assert!(evaluations[1].starts_with("34 dB"), "{evaluations:?}");
        // The page carries them, and its hover text and detail say so.
        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        assert!(page.contains("\"es\":[\"31.5 dB"), "the page's evaluations");
    }

    #[test]
    fn conditions_that_the_report_records_alike_are_one_cell_that_says_what_differs() {
        // Two supply scales that the runner's `resolve` keeps apart and that
        // give one voltage on a 1.8 V supply, 1.0080000000000002 V, which
        // is all that the report records of them; an expectation may read
        // the scale, so their measurements may differ.
        assert_eq!(0.56_f64 * 1.8, 0.560_000_000_000_000_2_f64 * 1.8);
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "pvt = corners(\"tt\", \"ss\") * temperatures(-40, 125)",
                    "pvt = corners(\"tt\") * supplies(0.56, 0.5600000000000002)",
                )
                .into_boxed_str(),
        );
        let at = |value: f64| {
            let mut m = measured("response", "gain", "tt", 27.0, value, 30.0);
            m.condition.as_option_mut().expect("a condition").vdd =
                buffa::MessageField::some(q(0.56 * 1.8, "V"));
            m
        };
        let mut report = shard(&[("tt", 27.0, 34.0)]);
        report.measurements = vec![at(34.0), at(31.0)];
        report.expectations[0].worst = buffa::MessageField::some(at(31.0));
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        found.reports = vec![report];
        let view = made_of(spec, Some(found), None).expect("a view");
        let response = view
            .tests
            .iter()
            .find(|t| t.name == "response")
            .expect("response");
        let conditions = &response
            .conditions
            .as_option()
            .expect("conditions")
            .conditions;
        assert_eq!(conditions.len(), 1);
        assert_eq!(conditions[0].indices, [0, 1]);
        assert_eq!(
            conditions[0].alike,
            "2 conditions of this test that the report records alike: supply scale 0.56 and 0.5600000000000002"
        );
        let (_, cells) = gain(&view);
        assert_eq!(cells[0].1.len(), 2, "{:?}", cells[0]);
        // A condition stated twice, equal in every field, says nothing so.
        let twice = made_of(
            overlapping(),
            Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
            None,
        )
        .expect("a view");
        let response = twice
            .tests
            .iter()
            .find(|t| t.name == "response")
            .expect("response");
        assert!(
            response
                .conditions
                .as_option()
                .unwrap()
                .conditions
                .iter()
                .all(|c| c.alike.is_empty())
        );
    }

    #[test]
    fn a_measurement_of_no_condition_of_its_test_fails_the_view() {
        let report = shard(&[("tt", -40.0, 34.0), ("ff", -40.0, 33.0)]);
        let errors = view_of(vec![report]).expect_err("refused");
        assert!(
            errors.iter().any(|e| e
                .contains("test response, line gain: the report's measurement at ff|")
                && e.contains("is of none of the test's conditions")),
            "{errors:?}"
        );
    }

    #[test]
    fn a_line_of_groups_has_every_planned_group_a_place_of_its_own() {
        use buffa::EnumValue;
        use measurement_rust_proto::ledare::{
            ConditionMember, ConditionReduction, Group, ReductionKind,
        };
        // A spread of the gain over the passive corners at each corner and
        // temperature: four groups of two conditions each, of which the
        // report measures three, the third the worst, and records the
        // fourth's error at its condition. A group's condition, its passive
        // corner collapsed, reads as one of the test's at the typical one,
        // which no cell of a line of groups is.
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "conditions = pvt,",
                    "conditions = pvt * passive_corners(\"tt\", \"hh\"),",
                )
                .replace(
                    "at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\", doc = \"In dB.\"),",
                    "at_most(greatest(amplitude_db(gain.gain), over = \"passive_corner\", per = [\"corner\", \"temperature\"]), q(\"3 dB\"), label = \"gain\"),",
                )
                .into_boxed_str(),
        );
        let at = |corner: &str, t: f64, value: f64, conditions: [i32; 2]| {
            let mut m = measured("response", "gain", corner, t, value, 0.0);
            m.limit = buffa::MessageField::some(measurement_rust_proto::ledare::Limit {
                kind: Some(measurement_rust_proto::ledare::limit::Kind::AtMost(3.0)),
                ..Default::default()
            });
            m.margin = 3.0 - value;
            m.passed = value <= 3.0;
            m.group = buffa::MessageField::some(Group {
                kept: vec!["corner".into(), "temperature".into()],
                conditions: conditions.to_vec(),
                reductions: vec![ConditionReduction {
                    kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
                    over: vec!["passive_corner".into()],
                    per: vec!["corner".into(), "temperature".into()],
                    members: conditions
                        .iter()
                        .map(|c| ConditionMember {
                            conditions: vec![*c],
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            });
            m
        };
        let mut report = shard(&[("tt", -40.0, 34.0)]);
        report.measurements = vec![
            at("tt", -40.0, 1.0, [0, 1]),
            at("tt", 125.0, 2.0, [2, 3]),
            at("ss", -40.0, 4.0, [4, 5]),
        ];
        let summary = &mut report.expectations[0];
        summary.worst = buffa::MessageField::some(report.measurements[2].clone());
        summary.evaluations = 3;
        summary.failures = 1;
        summary.passed = false;
        report.errors = vec![TestError {
            test: "test_response".into(),
            condition: buffa::MessageField::some(Recorded {
                corner: "ss".into(),
                temperature: buffa::MessageField::some(q(125.0, "degC")),
                vdd: buffa::MessageField::some(q(1.8, "V")),
                ..Default::default()
            }),
            message: "the type raised".into(),
            label: "gain".into(),
            group_conditions: vec![6, 7],
            expectation: Some(0),
            ..Default::default()
        }];
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        found.reports = vec![report];
        let view = made_of(spec, Some(found), None).expect("a view: no group joins a condition");
        let results = view.schematic.as_option().expect("results");
        let line = results
            .lines
            .iter()
            .find(|l| l.label == "gain")
            .expect("gain");
        assert!(line.cells.is_empty(), "{:?}", line.cells);
        assert_eq!(line.worst, -1);
        assert_eq!(line.worst_group, Some(2));
        let groups: Vec<(&str, &[u32], bool, &str)> = line
            .groups
            .iter()
            .map(|g| {
                (
                    g.name.as_str(),
                    g.indices.as_slice(),
                    g.cell.measured,
                    g.cell.error.as_str(),
                )
            })
            .collect();
        assert_eq!(
            groups,
            [
                ("tt, -40 °C, over passive corner", &[0, 1][..], true, ""),
                ("tt, 125 °C, over passive corner", &[2, 3][..], true, ""),
                ("ss, -40 °C, over passive corner", &[4, 5][..], true, ""),
                (
                    "ss, 125 °C, over passive corner",
                    &[6, 7][..],
                    false,
                    "the type raised"
                ),
            ]
        );
        assert_eq!(line.groups[0].conditions, [0, 1]);
        assert_eq!(
            line.reduced,
            [
                "at each corner and temperature (4 groups)",
                "the peak-to-peak over 2 points of passive corner"
            ]
        );
        // Its words, its worst group's, and a failed group's line in the
        // ranking, ahead of the measured ones.
        let words = crate::summary::render(&view);
        assert!(
            words.contains(
                "response/gain: limit ≤ 3 dB; worst 4 dB at ss, -40 °C, over passive corner; \
                 margin -1 dB; ERROR at ss, 125 °C, over passive corner: the type raised"
            ),
            "{words}"
        );
        let ranks = crate::results::tightest_first(results);
        let at_line = results
            .lines
            .iter()
            .position(|l| l.label == "gain")
            .unwrap();
        assert_eq!(ranks[at_line].1, 0);
        // A line of conditions keeps its worst group unset, and no cell of
        // it holds the group's error, though the group's condition reads as
        // one of the test's, at the typical passive corner.
        let high = results
            .lines
            .iter()
            .find(|l| l.label == "high")
            .expect("high");
        assert_eq!(high.worst_group, None);
        assert!(
            high.cells.iter().all(|c| c.error != "the type raised"),
            "{:?}",
            high.cells
        );
    }

    #[test]
    fn measurements_differing_only_in_every_members_are_distinct_and_legacy_every_reads() {
        let with_every = |second_value: f64, include_members: bool| {
            let mut m = measured("response", "gain", "tt", -40.0, 34.0, 30.0);
            let members = if include_members {
                vec![
                    EveryMember {
                        key: "0".into(),
                        value: 34.0,
                        estimate: Some(35.0),
                        ..Default::default()
                    },
                    EveryMember {
                        key: "1".into(),
                        value: second_value,
                        estimate: Some(36.0),
                        ..Default::default()
                    },
                ]
            } else {
                vec![]
            };
            m.every = buffa::MessageField::some(Every {
                key: "0".into(),
                count: 2,
                members,
                ..Default::default()
            });
            m
        };
        let mut base = shard(&[
            ("tt", -40.0, 34.0),
            ("tt", 125.0, 31.0),
            ("ss", -40.0, 33.0),
            ("ss", 125.0, 32.0),
        ]);
        // Two measurements at tt -40 °C identical in every field including
        // every.members collapse to one evaluation.
        base.measurements[0] = with_every(37.0, true);
        let mut same = base.clone();
        same.measurements.push(with_every(37.0, true));
        let view = view_of(vec![same]).expect("deduplicated");
        let (_, cells) = gain(&view);
        assert_eq!(cells[0], (Some(34.0), vec![]));

        // Two measurements at tt -40 °C differing ONLY in a non-judged member's
        // value in every.members are kept as distinct evaluations.
        let mut diff = base.clone();
        diff.measurements.push(with_every(38.0, true));
        let view = view_of(vec![diff]).expect("distinct every.members");
        let (_, cells) = gain(&view);
        assert_eq!(cells[0].0, Some(34.0));
        assert_eq!(cells[0].1.len(), 2, "{:?}", cells[0]);

        // Members that differ only in the sign of a zero are two records
        // of the report, and stay two evaluations.
        let mut signed = base.clone();
        signed.measurements[0] = with_every(0.0, true);
        signed.measurements.push(with_every(-0.0, true));
        let view = view_of(vec![signed]).expect("signed zeros");
        let (_, cells) = gain(&view);
        assert_eq!(cells[0].1.len(), 2, "{:?}", cells[0]);

        // An older report whose Every has no members still reads cleanly.
        let mut legacy = base;
        legacy.measurements[0] = with_every(37.0, false);
        let view = view_of(vec![legacy]).expect("legacy every");
        let (_, cells) = gain(&view);
        assert_eq!(cells[0], (Some(34.0), vec![]));
    }

    #[test]
    fn after_layout_a_line_of_groups_holds_the_groups_that_it_runs() {
        use buffa::EnumValue;
        use measurement_rust_proto::ledare::{
            ConditionMember, ConditionReduction, Group, ReductionKind,
        };
        // A spread over the temperature at each corner, narrowed after layout
        // to ss's whole group: the extracted check's line holds ss's group
        // alone, tt's not run after layout and no group of its own.
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "            measures = [gain := bench().gain],\n",
                    "            measures = [gain := bench().gain],\n            after_layout = after_layout(\n                conditions = corners(\"ss\") * temperatures(-40, 125),\n                why = \"the slow corner alone after layout\",\n            ),\n",
                )
                .replace(
                    "at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\", doc = \"In dB.\"),",
                    "at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"5 dB\"), label = \"gain\"),",
                )
                .into_boxed_str(),
        );
        let mut found = check(Netlist::EXTRACTED, "amp_0_extracted", [34.0, 31.0, 33.0]);
        let report = &mut found.reports[0];
        let mut m = crate::testing::measured("response", "gain", "ss", -40.0, 2.0, 0.0);
        m.condition
            .as_option_mut()
            .expect("a condition")
            .temperature = buffa::MessageField::none();
        m.limit = buffa::MessageField::some(measurement_rust_proto::ledare::Limit {
            kind: Some(measurement_rust_proto::ledare::limit::Kind::AtMost(5.0)),
            ..Default::default()
        });
        m.margin = 3.0;
        m.passed = true;
        m.group = buffa::MessageField::some(Group {
            kept: vec!["corner".into()],
            conditions: vec![2, 3],
            reductions: vec![ConditionReduction {
                kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
                over: vec!["temperature".into()],
                per: vec!["corner".into()],
                members: [2, 3]
                    .into_iter()
                    .map(|c| ConditionMember {
                        conditions: vec![c],
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        });
        report.measurements.retain(|x| x.test != "test_response");
        report.measurements.push(m.clone());
        for summary in &mut report.expectations {
            if summary.test == "test_response" && summary.label == "gain" {
                summary.evaluations = 1;
                summary.failures = 0;
                summary.passed = true;
                summary.worst = buffa::MessageField::some(m.clone());
            }
        }
        report.errors.clear();
        let built = made_of(spec, None, Some(found)).expect("view builds");
        let results = built.extracted.as_option().expect("extracted results");
        let line = results
            .lines
            .iter()
            .find(|l| l.test == "response" && l.label == "gain")
            .expect("gain line");
        let groups: Vec<(&str, &[u32], bool)> = line
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.indices.as_slice(), g.cell.measured))
            .collect();
        assert_eq!(groups, [("ss, over temperature", &[2, 3][..], true)]);
        assert_eq!(line.worst_group, Some(0));
        assert!(!crate::fill::line_has_error(line, &[]));
    }

    #[test]
    fn omitted_postlayout_cells_are_marked_not_run_and_not_errors() {
        use spec_report_rust_proto::ledare::PostlayoutSubset;

        // Narrow `response` after layout to only index 3 (ss, 125 °C) on the test PDK.
        let subset_spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "            measures = [gain := bench().gain],\n",
                    "            measures = [gain := bench().gain],\n            after_layout = after_layout(\n                conditions = corners(\"ss\") * temperatures(125),\n                why = \"full post-layout grid exceeds budget\",\n            ),\n",
                )
                .into_boxed_str(),
        );
        let mut extracted_check = check(Netlist::EXTRACTED, "amp_0_extracted", [34.0, 31.0, 33.0]);
        let rep = &mut extracted_check.reports[0];
        // Replace response measurements with only the single subset condition (ss, 125 °C).
        rep.measurements.retain(|m| m.test != "test_response");
        rep.measurements.push(crate::testing::measured(
            "response", "gain", "ss", 125.0, 32.0, 30.0,
        ));
        for summary in &mut rep.expectations {
            if summary.test == "test_response" {
                summary.evaluations = 1;
                summary.failures = 0;
                summary.passed = true;
                if let Some(m) = rep
                    .measurements
                    .iter()
                    .find(|m| m.test == summary.test && m.label == summary.label)
                {
                    summary.worst = buffa::MessageField::some(m.clone());
                }
            }
        }
        rep.errors.clear();
        rep.postlayout_subsets.push(PostlayoutSubset {
            test: "test_response".into(),
            full_conditions: 4,
            subset_conditions: 1,
            why: "full post-layout grid exceeds budget".into(),
            ..Default::default()
        });

        let built = made_of(subset_spec, None, Some(extracted_check)).expect("view builds");
        let results = built.extracted.as_option().expect("extracted results");
        let gain_line = results
            .lines
            .iter()
            .find(|l| l.test == "response" && l.label == "gain")
            .expect("gain line");
        assert_eq!(gain_line.cells.len(), 4);
        assert!(gain_line.cells[3].measured);
        for i in 0..3 {
            assert!(!gain_line.cells[i].measured);
            assert_eq!(gain_line.cells[i].error, crate::fill::NOT_RUN_AFTER_LAYOUT);
        }
        assert!(!crate::fill::line_has_error(gain_line, &[]));
        // tightest_first must not classify a subsetted passing line into error group 0.
        let ranks = crate::results::tightest_first(results);
        let pos = results
            .lines
            .iter()
            .position(|l| l.test == "response" && l.label == "gain")
            .unwrap();
        assert_ne!(
            ranks[pos].1, 0,
            "subsetted line should not be error group 0"
        );
        // Omitted conditions are skipped from `returned`, and notes mention the subset.
        let returned_response: Vec<u32> = results
            .returned
            .iter()
            .filter(|r| r.test == "response")
            .map(|r| r.condition)
            .collect();
        assert_eq!(returned_response, vec![3]);
        assert!(
            results
                .notes
                .iter()
                .any(|n| n.contains("test_response ran a post-layout subset of 1 of 4 conditions")),
            "{:?}",
            results.notes
        );
    }
}

// The page's data of a check's reports and its pool's extractions.
mod reading {
    use buffa::MessageField;
    use spec_fixtures::protocol::Packed;
    use spec_fixtures::protocol::response::Outcome;

    use crate::proto;
    use crate::testing::{Netlist, check, extracted, high_check, made_with, probe_result};

    fn results(view: &proto::BenchView, after: bool) -> &proto::Results {
        if after {
            &view.extracted
        } else {
            &view.schematic
        }
        .as_option()
        .expect("results")
    }

    fn line<'r>(results: &'r proto::Results, label: &str) -> &'r proto::Line {
        results
            .lines
            .iter()
            .find(|l| l.label == label)
            .expect(label)
    }

    #[test]
    fn a_calls_result_is_its_fields_and_a_failed_one_its_sentence() {
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        found.extracted = extracted(vec![
            (
                "response/0/gain/0",
                probe_result(2.5, 1.2, &[0.1, 0.2, 0.3]),
            ),
            (
                "response/1/gain/0",
                Outcome::Result(Box::new(Packed {
                    type_name: "ledare.bench_view_test.ProbeResult".into(),
                    payload: vec![0xff, 0xff, 0xff],
                    ..Default::default()
                })),
            ),
            (
                "response/2/gain/0",
                Outcome::Error("Traceback (most recent call last)\nValueError: no gain".into()),
            ),
            (
                "response/3/gain/0",
                Outcome::Result(Box::new(Packed {
                    type_name: "ledare.nothing.Unknown".into(),
                    ..Default::default()
                })),
            ),
        ]);
        let view = made_with(Some(found), None);
        let returned = &results(&view, false).returned;
        let of = |condition: u32| {
            returned
                .iter()
                .find(|r| r.test == "response" && r.condition == condition && r.measure == "gain")
                .expect("a call")
        };
        let fields: Vec<(&str, &str)> = of(0)
            .fields
            .iter()
            .map(|f| (f.path.as_str(), f.text.as_str()))
            .collect();
        assert_eq!(
            fields,
            [
                ("gain.gain", "2.5 V/V"),
                ("gain.high", "1.2 V"),
                ("gain.linearity", "0.1, 0.2, 0.3")
            ]
        );
        assert!(
            of(1).error.starts_with(
                "gain (probe): its result doesn't decode as a ledare.bench_view_test.ProbeResult: "
            ),
            "{}",
            of(1).error
        );
        // A type's error: what it raised, never its traceback.
        assert_eq!(of(2).error, "ValueError: no gain");
        assert_eq!(
            of(3).error,
            "gain (probe): extracted a ledare.nothing.Unknown, not its declared result ledare.bench_view_test.ProbeResult"
        );
        // The nominal test's call, which the pool didn't extract.
        let nominal = returned
            .iter()
            .find(|r| r.test == "nominal")
            .expect("its call");
        assert_eq!(nominal.error, "the pool extracted no result of it");
    }

    #[test]
    fn figure_for_mismatched_or_missing_extraction_is_dropped_and_duplicate_ids_are_refused() {
        use buffa::Message;

        let pool = std::sync::Arc::new(
            buffa_descriptor::DescriptorPool::new(crate::testing::descriptors()).expect("pool"),
        );
        let bad_payload = crate::testing::message(
            &pool,
            "ledare.bench_view_test.ProbeResult",
            vec![
                ("gain", crate::testing::quantity(&pool, 2.5, "V/V")),
                ("high", crate::testing::quantity(&pool, 1200.0, "mV")),
            ],
        );
        let fig_responses = spec_fixtures::protocol::Responses {
            responses: [0u32, 1u32, 2u32]
                .into_iter()
                .map(|c| spec_fixtures::protocol::Response {
                    id: format!("response/{c}/gain/0"),
                    outcome: Some(Outcome::Figure(Box::new(
                        figure_rust_proto::ledare::measurements::Figure {
                            caption: format!("figure {c}"),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };

        // 1. Condition 0 has a conforming extraction (kept), condition 1 has a
        // same-dimension unit mismatch (`mV` in `V`, dropped), and condition 2
        // has no extraction at all (dropped).
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        found.extracted = extracted(vec![
            ("response/0/gain/0", probe_result(2.5, 1.2, &[])),
            (
                "response/1/gain/0",
                Outcome::Result(Box::new(Packed {
                    type_name: "ledare.bench_view_test.ProbeResult".into(),
                    payload: bad_payload,
                    ..Default::default()
                })),
            ),
        ]);
        found.figures = vec![fig_responses.encode_to_vec()];
        let view = made_with(Some(found), None);
        let res = results(&view, false);
        let kept_conditions: Vec<u32> = res
            .figures
            .iter()
            .filter(|f| f.test == "response" && f.measure == "gain")
            .map(|f| f.condition)
            .collect();
        assert_eq!(kept_conditions, vec![0]);
        let bad_returned = res
            .returned
            .iter()
            .find(|r| r.test == "response" && r.condition == 1 && r.measure == "gain")
            .expect("returned entry for condition 1");
        assert!(
            bad_returned
                .error
                .contains("high is in \"mV\", where its field states \"V\""),
            "got {:?}",
            bad_returned.error
        );
        let missing_returned = res
            .returned
            .iter()
            .find(|r| r.test == "response" && r.condition == 2 && r.measure == "gain")
            .expect("returned entry for condition 2");
        assert_eq!(missing_returned.error, "the pool extracted no result of it");

        // 2. Empty extractions keep zero figures.
        let mut empty = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        empty.figures = vec![fig_responses.encode_to_vec()];
        let empty_view = made_with(Some(empty), None);
        assert!(results(&empty_view, false).figures.is_empty());

        // 3. Duplicate extraction IDs fail the view with the same message as
        // `Extracted::new`.
        let mut duplicate = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        duplicate.extracted = extracted(vec![
            ("response/0/gain/0", probe_result(2.5, 1.2, &[])),
            ("response/0/gain/0", probe_result(3.0, 1.2, &[])),
        ]);
        let err = crate::testing::made_of(crate::testing::SPEC, Some(duplicate), None)
            .expect_err("duplicate extraction IDs must be refused");
        assert_eq!(err, vec!["response/0/gain/0 is extracted twice"]);
    }

    #[test]
    fn a_statistics_samples_are_each_samples_figure_and_a_failed_sample_says_which() {
        let recorded = || {
            let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
            found.reports[0]
                .measurements
                .push(crate::testing::sampled_spread("mismatch", "spread"));
            found
        };
        let mut found = recorded();
        let gains = [2.0, 2.1, 1.9, 2.05, 1.95];
        let ids: Vec<String> = (0..5).map(|s| format!("mismatch/0/gains/{s}")).collect();
        let outcomes = |failing: Option<usize>| {
            extracted(
                ids.iter()
                    .zip(gains)
                    .enumerate()
                    .map(|(s, (id, g))| {
                        let outcome = if failing == Some(s) {
                            Outcome::Error("ValueError: diverged".into())
                        } else {
                            probe_result(g, 1.0, &[])
                        };
                        (id.as_str(), outcome)
                    })
                    .collect(),
            )
        };
        let spread = |view: &proto::BenchView| {
            results(view, false)
                .samples
                .iter()
                .find(|s| s.label == "spread" && s.condition == 0)
                .cloned()
                .expect("samples")
        };
        found.extracted = outcomes(None);
        let all = spread(&made_with(Some(found), None));
        assert_eq!(all.values, gains);
        assert_eq!((all.unit.as_str(), all.axis.as_str()), ("V/V", "spread"));
        assert!((all.mean - 2.0).abs() < 1e-12);
        assert_eq!(all.statistic, "3 * sigma(gains.gain)");
        let mut found = recorded();
        found.extracted = outcomes(Some(1));
        let failed = spread(&made_with(Some(found), None));
        assert!(failed.values.is_empty());
        assert_eq!(failed.error, "sample 1: ValueError: diverged");
    }

    /// The tests' spec with `codes`, current_dac's
    /// `each(3 * sigma(curves.linearity))` across three codes, of 3 samples.
    fn codes_spec() -> &'static str {
        Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"codes\": test(\n            measures = [curves := monte_carlo(bench().gain, samples = 3)],\n            expect = [at_most(each(3 * sigma(curves.linearity)), 1, label = \"{}_3sigma\")],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        )
    }

    /// A check whose report holds `codes`' lines `labels`, each a spread's
    /// record, and whose pool extracted each sample's three codes'
    /// linearity.
    fn codes_check(labels: &[(&str, f64)]) -> crate::results::Check {
        use measurement_rust_proto::ledare::{SampleAxis, Sampled};
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        for (label, value) in labels {
            let mut m = crate::testing::measured("codes", label, "tt", 27.0, *value, 0.0);
            m.unit = "1".into();
            m.sampled = MessageField::some(Sampled {
                estimate: *value,
                samples: 3,
                confidence: 0.95,
                axis: buffa::EnumValue::from(SampleAxis::DISTANCE),
                ..Default::default()
            });
            found.reports[0].measurements.push(m);
        }
        let codes = [[0.1, 0.2, 0.3], [0.1, 0.4, 0.3], [0.1, 0.3, 0.3]];
        let ids: Vec<String> = (0..3).map(|s| format!("codes/0/curves/{s}")).collect();
        found.extracted = extracted(
            ids.iter()
                .zip(codes)
                .map(|(id, linearity)| (id.as_str(), probe_result(2.0, 1.0, &linearity)))
                .collect(),
        );
        found
    }

    #[test]
    fn a_members_line_of_a_collections_spread_reads_its_own_codes_samples() {
        // Through the whole reader: the report's member lines, each sample's
        // result, the runner's crossing of the collection and the label's
        // key.
        let found = codes_check(&[("0_3sigma", 0.0), ("1_3sigma", 0.6), ("2_3sigma", 0.3)]);
        let view = crate::testing::made_of(codes_spec(), Some(found), None).expect("a view");
        let read = results(&view, false);
        let of = |label: &str| {
            read.samples
                .iter()
                .find(|s| s.test == "codes" && s.label == label)
                .cloned()
                .unwrap_or_else(|| panic!("no samples of {label}"))
        };
        let second = of("1_3sigma");
        assert_eq!(second.error, "");
        assert_eq!(second.values, [0.2, 0.4, 0.3]);
        assert_eq!(second.statistic, "3 * sigma(curves.linearity)");
        assert_eq!(second.axis, "spread");
        assert!((second.mean - 0.3).abs() < 1e-12);
        assert_eq!(of("0_3sigma").values, [0.1, 0.1, 0.1]);
        // Its line is the member of its own key.
        let line = line(read, "1_3sigma");
        assert_eq!(
            (line.expectation.as_str(), line.key.as_deref()),
            ("{}_3sigma", Some("1"))
        );
    }

    #[test]
    fn every_over_a_statistic_samples_the_judged_member_for_each_form_condition_and_stage() {
        use measurement_rust_proto::ledare::{Every, Limit, SampleAxis, Sampled, limit};
        use spec_report_rust_proto::ledare::ExpectationSummary;

        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"every_mc\": test(\n            conditions = corners(\"tt\", \"ss\"),\n            measures = [curves := monte_carlo(bench().gain, samples = 3)],\n            expect = [\n                at_most(worst(3 * sigma(curves.linearity)), q(\"1 1\"), label = \"lin_3sigma\"),\n                at_most(worst(3 * sigma(curves.linearity[1:])), q(\"1 1\"), label = \"lin_slice_3sigma\"),\n                at_most(worst(abs(mean(curves.linearity))), q(\"1 1\"), label = \"lin_abs_mean\"),\n                at_most(worst(sigma(curves.outputs.low)), q(\"100 mV\"), label = \"out_low_sigma\"),\n            ],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );

        let make_check = |netlist: Netlist,
                          module: &str,
                          keys: &[(&str, &str, &str, i32, &str, f64)]|
         -> crate::results::Check {
            let mut found = check(netlist, module, [34.0, 31.0, 33.0]);
            for &(label, corner, key, count, unit, bound) in keys {
                let mut m = crate::testing::measured("every_mc", label, corner, 27.0, bound, 0.0);
                m.unit = unit.into();
                let limit_val = if unit == "mV" { 100.0 } else { 1.0 };
                m.limit = MessageField::some(Limit {
                    kind: Some(limit::Kind::AtMost(limit_val)),
                    ..Default::default()
                });
                m.margin = limit_val - bound;
                m.passed = m.margin >= 0.0;
                m.no_relative_margin = false;
                m.relative_margin = m.margin / limit_val;
                // As the run records each statistic's place on its
                // samples' axis.
                let axis = if label == "lin_abs_mean" {
                    SampleAxis::MIRRORED
                } else {
                    SampleAxis::DISTANCE
                };
                m.sampled = MessageField::some(Sampled {
                    estimate: bound * 0.8,
                    samples: 3,
                    confidence: 0.95,
                    axis: buffa::EnumValue::from(axis),
                    ..Default::default()
                });
                m.every = MessageField::some(Every {
                    key: key.into(),
                    count,
                    ..Default::default()
                });
                found.reports[0].measurements.push(m);
            }
            for label in [
                "lin_3sigma",
                "lin_slice_3sigma",
                "lin_abs_mean",
                "out_low_sigma",
            ] {
                let worst = found.reports[0]
                    .measurements
                    .iter()
                    .filter(|m| m.test == "test_every_mc" && m.label == label)
                    .min_by(|a, b| a.relative_margin.total_cmp(&b.relative_margin))
                    .cloned()
                    .expect("a worst");
                found.reports[0].expectations.push(ExpectationSummary {
                    test: "test_every_mc".into(),
                    label: label.into(),
                    passed: true,
                    evaluations: 2,
                    worst: MessageField::some(worst),
                    ..Default::default()
                });
            }
            // Condition 0 (tt) and condition 1 (ss), 3 samples each, distinct
            // values per member and per condition.
            let cond0_lin = [[0.10, 0.20, 0.30], [0.11, 0.24, 0.35], [0.12, 0.22, 0.31]];
            let cond1_lin = [[0.40, 0.50, 0.60], [0.42, 0.55, 0.61], [0.41, 0.52, 0.65]];
            let cond0_out = [
                [("outa", 0.20, 3.0), ("outb", 0.30, 3.0)],
                [("outa", 0.21, 3.0), ("outb", 0.33, 3.0)],
                [("outa", 0.22, 3.0), ("outb", 0.31, 3.0)],
            ];
            let cond1_out = [
                [("outa", 0.40, 3.0), ("outb", 0.50, 3.0)],
                [("outa", 0.44, 3.0), ("outb", 0.51, 3.0)],
                [("outa", 0.42, 3.0), ("outb", 0.52, 3.0)],
            ];
            let mut ids = Vec::new();
            let mut outcomes = Vec::new();
            for s in 0..3 {
                ids.push(format!("every_mc/0/curves/{s}"));
                outcomes.push(crate::testing::probe_result_with_outputs(
                    2.0,
                    1.0,
                    &cond0_lin[s],
                    &cond0_out[s],
                ));
                ids.push(format!("every_mc/1/curves/{s}"));
                outcomes.push(crate::testing::probe_result_with_outputs(
                    2.0,
                    1.0,
                    &cond1_lin[s],
                    &cond1_out[s],
                ));
            }
            found.extracted = extracted(
                ids.iter()
                    .zip(outcomes)
                    .map(|(id, o)| (id.as_str(), o))
                    .collect(),
            );
            found
        };

        let before = make_check(
            Netlist::SCHEMATIC,
            "amp_0",
            &[
                ("lin_3sigma", "tt", "0", 3, "1", 0.2),
                ("lin_3sigma", "ss", "2", 3, "1", 0.3),
                ("lin_slice_3sigma", "tt", "2", 2, "1", 0.25),
                ("lin_slice_3sigma", "ss", "1", 2, "1", 0.35),
                ("lin_abs_mean", "tt", "1", 3, "1", 0.28),
                ("lin_abs_mean", "ss", "0", 3, "1", 0.45),
                ("out_low_sigma", "tt", "outb", 2, "mV", 30.0),
                ("out_low_sigma", "ss", "outa", 2, "mV", 40.0),
            ],
        );
        // After layout: judged members change for both conditions.
        let after = make_check(
            Netlist::EXTRACTED,
            "amp_0_extracted",
            &[
                ("lin_3sigma", "tt", "2", 3, "1", 0.21),
                ("lin_3sigma", "ss", "1", 3, "1", 0.31),
                ("lin_slice_3sigma", "tt", "1", 2, "1", 0.26),
                ("lin_slice_3sigma", "ss", "2", 2, "1", 0.36),
                ("lin_abs_mean", "tt", "0", 3, "1", 0.29),
                ("lin_abs_mean", "ss", "2", 3, "1", 0.46),
                ("out_low_sigma", "tt", "outa", 2, "mV", 25.0),
                ("out_low_sigma", "ss", "outb", 2, "mV", 35.0),
            ],
        );
        let view = crate::testing::made_of(spec, Some(before), Some(after)).expect("a view");

        let sample = |after: bool, label: &str, cond: u32| -> proto::Samples {
            results(&view, after)
                .samples
                .iter()
                .find(|s| s.test == "every_mc" && s.label == label && s.condition == cond)
                .cloned()
                .unwrap_or_else(|| panic!("no samples of {label}@{cond}"))
        };

        // Before layout: one member's samples per condition.
        let s_lin0 = sample(false, "lin_3sigma", 0);
        assert_eq!(
            (s_lin0.error.as_str(), s_lin0.axis.as_str()),
            ("", "spread")
        );
        assert_eq!(s_lin0.values, [0.10, 0.11, 0.12]);
        assert_eq!(sample(false, "lin_3sigma", 1).values, [0.60, 0.61, 0.65]);

        let s_slice0 = sample(false, "lin_slice_3sigma", 0);
        assert_eq!(
            (s_slice0.error.as_str(), s_slice0.axis.as_str()),
            ("", "spread")
        );
        assert_eq!(s_slice0.values, [0.30, 0.35, 0.31]);
        assert_eq!(
            sample(false, "lin_slice_3sigma", 1).values,
            [0.50, 0.55, 0.52]
        );

        let s_abs0 = sample(false, "lin_abs_mean", 0);
        assert_eq!((s_abs0.error.as_str(), s_abs0.axis.as_str()), ("", "abs"));
        assert_eq!(s_abs0.values, [0.20, 0.24, 0.22]);
        assert_eq!(sample(false, "lin_abs_mean", 1).values, [0.40, 0.42, 0.41]);

        // Map of messages, converted from V to the line's unit (mV).
        let s_map0 = sample(false, "out_low_sigma", 0);
        assert_eq!(
            (
                s_map0.error.as_str(),
                s_map0.axis.as_str(),
                s_map0.unit.as_str()
            ),
            ("", "spread", "mV")
        );
        assert_eq!(s_map0.values, [300.0, 330.0, 310.0]);
        assert_eq!(
            sample(false, "out_low_sigma", 1).values,
            [400.0, 440.0, 420.0]
        );

        // After layout: follows after-layout's judged members.
        assert_eq!(sample(true, "lin_3sigma", 0).values, [0.30, 0.35, 0.31]);
        assert_eq!(sample(true, "lin_3sigma", 1).values, [0.50, 0.55, 0.52]);
        assert_eq!(
            sample(true, "lin_slice_3sigma", 0).values,
            [0.20, 0.24, 0.22]
        );
        assert_eq!(
            sample(true, "lin_slice_3sigma", 1).values,
            [0.60, 0.61, 0.65]
        );
        assert_eq!(sample(true, "lin_abs_mean", 0).values, [0.10, 0.11, 0.12]);
        assert_eq!(sample(true, "lin_abs_mean", 1).values, [0.60, 0.61, 0.65]);
        assert_eq!(
            sample(true, "out_low_sigma", 0).values,
            [200.0, 210.0, 220.0]
        );
        assert_eq!(
            sample(true, "out_low_sigma", 1).values,
            [500.0, 510.0, 520.0]
        );

        // Exactly one Samples entry per (line, condition), not per member.
        assert_eq!(
            results(&view, false)
                .samples
                .iter()
                .filter(|s| s.test == "every_mc")
                .count(),
            4 * 2
        );

        // Encoded HTML carries no collection error and keeps ev/ek beside samples.
        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        assert!(
            !page.contains("is a collection"),
            "collection error in page"
        );
        assert!(page.contains("\"ev\":\"the one nearest failing of 2, at [outb]\""));
        assert!(page.contains("\"ek\":\"outb\""));
    }

    #[test]
    fn every_over_a_statistic_without_a_judged_key_leaves_samples_empty_with_no_error() {
        use measurement_rust_proto::ledare::{Condition, Limit, SampleAxis, Sampled, limit};
        use spec_report_rust_proto::ledare::{ExpectationSummary, TestError};

        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"every_missing\": test(\n            conditions = corners(\"tt\", \"ss\"),\n            measures = [curves := monte_carlo(bench().gain, samples = 3)],\n            expect = [at_most(worst(3 * sigma(curves.linearity[1:])), q(\"1 1\"), label = \"dnl_3sigma\")],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        // Condition 0 (tt): measured measurement with no `every` field (older report).
        let mut older =
            crate::testing::measured("every_missing", "dnl_3sigma", "tt", 27.0, 0.2, 0.0);
        older.unit = "1".into();
        older.limit = MessageField::some(Limit {
            kind: Some(limit::Kind::AtMost(1.0)),
            ..Default::default()
        });
        older.margin = 0.8;
        older.passed = true;
        older.sampled = MessageField::some(Sampled {
            estimate: 0.15,
            samples: 3,
            confidence: 0.95,
            axis: buffa::EnumValue::from(SampleAxis::DISTANCE),
            ..Default::default()
        });
        found.reports[0].measurements.push(older.clone());
        found.reports[0].expectations.push(ExpectationSummary {
            test: "test_every_missing".into(),
            label: "dnl_3sigma".into(),
            passed: true,
            evaluations: 1,
            worst: MessageField::some(older),
            ..Default::default()
        });
        // Condition 1 (ss): errored condition (no measurement at all).
        found.reports[0].errors.push(TestError {
            test: "test_every_missing".into(),
            condition: MessageField::some(Condition {
                corner: "ss".into(),
                temperature: MessageField::some(crate::testing::q(27.0, "degC")),
                vdd: MessageField::some(crate::testing::q(1.8, "V")),
                ..Default::default()
            }),
            message: "the solver didn't converge".into(),
            ..Default::default()
        });
        let ids: Vec<String> = (0..2)
            .flat_map(|c| (0..3).map(move |s| format!("every_missing/{c}/curves/{s}")))
            .collect();
        found.extracted = extracted(
            ids.iter()
                .map(|id| (id.as_str(), probe_result(2.0, 1.0, &[0.1, 0.2, 0.3])))
                .collect(),
        );

        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);
        for cond in [0, 1] {
            let s = read
                .samples
                .iter()
                .find(|s| {
                    s.test == "every_missing" && s.label == "dnl_3sigma" && s.condition == cond
                })
                .expect("samples entry");
            assert!(s.values.is_empty(), "cond {cond}: {:?}", s.values);
            assert_eq!(s.error, "", "cond {cond}: no collection error");
            // The line's place on the axis, as the run recorded it at the
            // condition that it measured, of the condition that erred too.
            assert_eq!(s.axis, "spread");
        }
    }

    /// Runs the real `spec_runner::evaluation::Evaluation` over `test_name` of
    /// `spec` on `extracted_bytes` and returns a `Check` holding the resulting
    /// report (with per-label summaries) and extracted outcomes.
    fn evaluated_check(
        spec: &'static str,
        test_name: &str,
        extracted_bytes: Vec<u8>,
    ) -> crate::results::Check {
        evaluated_check_with_area(spec, test_name, extracted_bytes, None)
    }

    fn evaluated_check_with_area(
        spec: &'static str,
        test_name: &str,
        extracted_bytes: Vec<u8>,
        area: Option<quantity_rust_proto::ledare::Quantity>,
    ) -> crate::results::Check {
        evaluated_check_inner(spec, test_name, extracted_bytes, area, false)
    }

    fn evaluated_check_allowing_errors(
        spec: &'static str,
        test_name: &str,
        extracted_bytes: Vec<u8>,
        area: Option<quantity_rust_proto::ledare::Quantity>,
    ) -> crate::results::Check {
        evaluated_check_inner(spec, test_name, extracted_bytes, area, true)
    }

    fn evaluated_check_inner(
        spec: &'static str,
        test_name: &str,
        extracted_bytes: Vec<u8>,
        area: Option<quantity_rust_proto::ledare::Quantity>,
        allow_errors: bool,
    ) -> crate::results::Check {
        use buffa::DecodeOptions;
        use spec_fixtures::load::{Block, Text, loaded};
        use spec_fixtures::protocol;
        use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport, TestError};
        use spec_runner::evaluation::Evaluation;
        use spec_runner::figures::{ExpectedResults, Extracted};

        let descriptors = crate::testing::descriptors();
        let pool = std::sync::Arc::new(
            buffa_descriptor::DescriptorPool::new(descriptors.clone()).expect("a pool"),
        );
        let parameters = crate::testing::message(
            &pool,
            crate::testing::PARAMETERS,
            vec![("bias_current", crate::testing::quantity(&pool, 20.0, "uA"))],
        );
        let requirements = crate::testing::message(
            &pool,
            crate::testing::REQUIREMENTS,
            vec![
                ("load", crate::testing::quantity(&pool, 1e-12, "F")),
                ("min_gain", crate::testing::quantity(&pool, 30.0, "dB")),
                (
                    "high_per_supply",
                    buffa_descriptor::reflect::Value::F64(0.9),
                ),
            ],
        );
        let pdk = crate::testing::pdk();
        let circuit = crate::testing::circuit();
        let block = spec_fixtures::BlockUnderTest {
            pdk: MessageField::some(pdk.clone()),
            dut: MessageField::some(spec_fixtures::compile::Fixture {
                testbench: MessageField::some(circuit.clone()),
                ..Default::default()
            }),
            parameters,
            requirements,
            schematic: MessageField::some(circuit),
            area: area.map_or_else(MessageField::none, MessageField::some),
            ..Default::default()
        };
        let loaded = loaded(
            Text {
                path: "test.bench",
                text: crate::testing::BENCH,
            },
            Text {
                path: "test.spec",
                text: spec,
            },
            Block {
                block,
                descriptors: descriptors.clone(),
                parameters_type: crate::testing::PARAMETERS.to_string(),
                requirements_type: crate::testing::REQUIREMENTS.to_string(),
                types: vec![crate::testing::probe(&descriptors)],
            },
        )
        .expect("loaded");
        let responses: protocol::Responses = DecodeOptions::new()
            .decode_from_slice(&extracted_bytes)
            .expect("responses");
        let expected = ExpectedResults::from_loaded(&loaded);
        let extracted_map =
            Extracted::new(loaded.pool.clone(), &expected, &responses).expect("extracted");
        let eval = Evaluation {
            spec_file: &loaded.spec_file,
            formulas: &loaded.spec_formulas,
            messages: &loaded.messages,
            block: &loaded.block,
            extracted: &extracted_map,
            typed: &spec_runner::evaluation::UNTYPED,
        };
        let spec_test = loaded
            .spec
            .tests
            .iter()
            .find(|t| t.name == test_name)
            .expect("spec test");
        let expanded = loaded
            .spec_formulas
            .expanded(&spec_test.conditions, &spec_test.added, &loaded.spec_file)
            .expect("expanded");
        let resolved = spec_fixtures::conditions::resolve(&expanded, &pdk).expect("resolved");
        let mut report = SpecReport {
            netlist: buffa::EnumValue::from(Netlist::SCHEMATIC),
            module: "amp_0".into(),
            ..Default::default()
        };
        for (idx, cond) in resolved.iter().enumerate() {
            let vdd = cond.vdd(&pdk).expect("vdd");
            let rec = eval.test(spec_test, idx, cond, vdd);
            for err in rec.errors {
                assert!(allow_errors, "runner eval error at {idx}: {:?}", err);
                report.errors.push(TestError {
                    test: format!("test_{test_name}"),
                    condition: MessageField::some(measurement_rust_proto::ledare::Condition {
                        corner: cond.corner.clone(),
                        temperature: MessageField::some(crate::testing::q(
                            cond.temperature_c,
                            "degC",
                        )),
                        vdd: MessageField::some(crate::testing::q(vdd, "V")),
                        ..Default::default()
                    }),
                    message: err.message,
                    label: err.label,
                    expectation: err
                        .expectation
                        .map(|at| i32::try_from(at).unwrap_or(i32::MAX)),
                    ..Default::default()
                });
            }
            report.measurements.extend(rec.measurements);
        }
        // Summarize each label as the report does, picking worst by `worst_first`.
        let mut labels: Vec<String> = Vec::new();
        for m in &report.measurements {
            if !labels.contains(&m.label) {
                labels.push(m.label.clone());
            }
        }
        for label in labels {
            let of: Vec<&measurement_rust_proto::ledare::Measurement> = report
                .measurements
                .iter()
                .filter(|m| m.label == label)
                .collect();
            let order = crate::results::worst_first(&of);
            let worst = of[order[0]].clone();
            let failures = of.iter().filter(|m| !m.passed).count();
            report.expectations.push(ExpectationSummary {
                test: format!("test_{test_name}"),
                label,
                passed: failures == 0,
                evaluations: i32::try_from(of.len()).unwrap(),
                failures: i32::try_from(failures).unwrap(),
                worst: MessageField::some(worst),
                ..Default::default()
            });
        }
        crate::results::Check {
            reports: vec![report],
            extracted: extracted_bytes,
            pool: None,
            figures: Vec::new(),
            block_under_test: None,
        }
    }

    #[test]
    fn merged_condition_shows_note_and_no_samples_while_unmerged_cell_is_unaffected() {
        // Two supply scales that produce the exact same recorded voltage on a
        // 1.8 V PDK (`0.56 * 1.8 == 0.5600000000000002 * 1.8`), so the page
        // merges them into cell 0 (`Condition.indices = [0, 1]`), alongside an
        // unmerged supply scale `1.0` in cell 1 (`Condition.indices = [2]`).
        // The merged cell shows no samples and a plain note for every kind of
        // statistic line (`worst`, plain, `each`), while the unmerged cell of
        // the same lines plots its samples normally.
        assert_eq!(0.56_f64 * 1.8, 0.560_000_000_000_000_2_f64 * 1.8);
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"merged_mc\": test(\n            conditions = corners(\"tt\") * supplies(0.56, 0.5600000000000002, 1.0),\n            measures = [m := monte_carlo(bench().gain, samples = 3)],\n            expect = [\n                at_most(worst(3 * sigma(m.linearity)), q(\"2 1\"), label = \"lin_every\"),\n                at_most(3 * sigma(m.gain), q(\"2 V/V\"), label = \"gain_plain\"),\n                at_most(each(3 * sigma(m.linearity)), q(\"2 1\"), label = \"lin_{}\"),\n            ],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let c0_lin = [[0.10, 0.20, 0.80], [0.11, 0.22, 0.70], [0.12, 0.21, 0.90]];
        let c1_lin = [[0.10, 0.20, 0.00], [0.11, 0.22, 0.10], [0.12, 0.21, 0.9583]];
        let c2_lin = [[0.10, 0.20, 0.10], [0.11, 0.22, 0.30], [0.12, 0.21, 0.50]];
        let c0_gain = [1.0, 1.05, 1.1];
        let c1_gain = [1.0, 1.5, 2.0];
        let c2_gain = [2.0, 2.2, 2.4];
        let mut entries: Vec<(String, Outcome)> = Vec::new();
        for s in 0..3 {
            entries.push((
                format!("merged_mc/0/m/{s}"),
                probe_result(c0_gain[s], 1.0, &c0_lin[s]),
            ));
            entries.push((
                format!("merged_mc/1/m/{s}"),
                probe_result(c1_gain[s], 1.0, &c1_lin[s]),
            ));
            entries.push((
                format!("merged_mc/2/m/{s}"),
                probe_result(c2_gain[s], 1.0, &c2_lin[s]),
            ));
        }
        let extracted_bytes = extracted(
            entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let found = evaluated_check(spec, "merged_mc", extracted_bytes);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let test = view
            .tests
            .iter()
            .find(|t| t.name == "merged_mc")
            .expect("merged_mc");
        let conds = &test.conditions.as_option().unwrap().conditions;
        assert_eq!(conds.len(), 2);
        assert_eq!(conds[0].indices, [0, 1]);
        assert!(!conds[0].alike.is_empty());
        assert_eq!(conds[1].indices, [2]);
        assert!(conds[1].alike.is_empty());

        let read = results(&view, false);
        let sample_of = |label: &str, cond: u32| {
            read.samples
                .iter()
                .find(|s| s.test == "merged_mc" && s.label == label && s.condition == cond)
                .cloned()
                .unwrap_or_else(|| panic!("no samples of {label}@{cond}"))
        };

        // Cell 0 (merged): no samples, no red error, plain note for every line kind.
        let expected_note = "This cell holds several conditions that the report records alike, so their samples cannot be told apart; no samples are shown.";
        for label in ["lin_every", "gain_plain", "lin_2"] {
            let smp = sample_of(label, 0);
            assert!(smp.values.is_empty(), "{label}@0: {:?}", smp.values);
            assert_eq!(smp.error, "", "{label}@0: no red error");
            assert_eq!(smp.note, expected_note, "{label}@0");
        }

        // Cell 1 (unmerged) of the same lines: unaffected, plots condition 2's samples.
        for (label, want) in [
            ("lin_every", vec![0.10, 0.30, 0.50]),
            ("gain_plain", vec![2.0, 2.2, 2.4]),
            ("lin_2", vec![0.10, 0.30, 0.50]),
        ] {
            let smp = sample_of(label, 1);
            assert_eq!(smp.error, "", "{label}@1");
            assert_eq!(smp.note, "", "{label}@1");
            assert_eq!(smp.values, want, "{label}@1");
        }

        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        assert!(page.contains(&format!("\"nt\":\"{expected_note}\"")));
    }

    #[test]
    fn logarithmic_line_keeps_samples_linear_and_converts_marks() {
        // Reviewer's case: `at_most(worst(mean(m.outputs.low)), q("10 dBV"))`
        // with judged samples [0.2, 0.4, 0.6] V. Also tests plain `mean` in
        // dBV and `abs(mean)` with negative voltages in dBV: a statistic in V
        // held to a limit in dBV, as a level meets a linear value of its
        // dimension in a comparison. Samples, mean and sigma stay in linear V
        // — never converted through log10 and never infinite sigma — while
        // marks convert back from dBV onto the samples' linear axis.
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"log_mc\": test(\n            measures = [m := monte_carlo(bench().gain, samples = 3)],\n            expect = [\n                at_most(worst(mean(m.outputs.low)), q(\"10 dBV\"), label = \"out_low_dbv\"),\n                at_most(mean(m.high), q(\"10 dBV\"), label = \"plain_dbv\"),\n                at_most(abs(mean(-m.high)), q(\"10 dBV\"), label = \"abs_dbv\"),\n            ],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let samples_out = [
            [("outa", 0.2, 3.0), ("outb", 0.05, 3.0)],
            [("outa", 0.4, 3.0), ("outb", 0.06, 3.0)],
            [("outa", 0.6, 3.0), ("outb", 0.07, 3.0)],
        ];
        let highs = [0.2, 0.4, 0.6];
        let gains = [2.0, 2.5, 3.0];
        let mut entries: Vec<(String, Outcome)> = Vec::new();
        for s in 0..3 {
            entries.push((
                format!("log_mc/0/m/{s}"),
                crate::testing::probe_result_with_outputs(gains[s], highs[s], &[], &samples_out[s]),
            ));
        }
        let extracted_bytes = extracted(
            entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let found = evaluated_check(spec, "log_mc", extracted_bytes);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);

        for label in ["out_low_dbv", "plain_dbv"] {
            let l = line(read, label);
            assert_eq!(l.unit, "dBV");
            let est_dbv = l.cells[0].estimate.expect("estimate");
            assert!((est_dbv - 20.0 * 0.4_f64.log10()).abs() < 1e-12);
            let smp = read
                .samples
                .iter()
                .find(|s| s.test == "log_mc" && s.label == label)
                .expect("samples");
            assert_eq!(smp.error, "");
            assert_eq!(smp.note, "");
            assert_eq!(smp.unit, "V");
            assert_eq!(smp.values, [0.2, 0.4, 0.6]);
            assert!((smp.mean - 0.4).abs() < 1e-12, "linear mean {}", smp.mean);
            assert!(
                (smp.sigma - 0.2).abs() < 1e-12,
                "linear sigma {}",
                smp.sigma
            );
            assert!(smp.sigma.is_finite());
            assert_eq!(smp.axis, "mean");
        }

        // abs(mean(-m.high)) in dBV: samples are [-0.2, -0.4, -0.6] V, linear mean -0.4 V.
        let abs_smp = read
            .samples
            .iter()
            .find(|s| s.test == "log_mc" && s.label == "abs_dbv")
            .expect("abs samples");
        assert_eq!(abs_smp.unit, "V");
        assert_eq!(abs_smp.values, [-0.2, -0.4, -0.6]);
        assert!((abs_smp.mean - (-0.4)).abs() < 1e-12);
        assert!((abs_smp.sigma - 0.2).abs() < 1e-12);
        assert_eq!(abs_smp.axis, "abs");

        // Encoded JSON keeps linear mean/sigma text and emits converted `mk` marks.
        let mut json = String::new();
        crate::results_html::json(&view, &mut json, false);
        assert!(
            json.contains("\"mt\":\"0.4 V\""),
            "linear mean text: {json}"
        );
        assert!(
            json.contains("\"sdt\":\"0.2 V\""),
            "linear sigma text: {json}"
        );
        assert!(!json.contains("inf dBV"), "no infinite sigma");
        assert!(json.contains("\"mk\":["), "converted marks emitted");
        // Limit 10 dBV converts back to 10^(10/20) ≈ 3.16227766 V.
        assert!(
            json.contains("3.1622776601683795"),
            "exact 10 dBV -> V mark"
        );
    }

    #[test]
    fn formulas_in_and_around_statistics_resolve_samples_and_axis() {
        // Spec formulas: keyed `weights` inside `mean(...)` (both after and
        // before the measure), literal `k = 4`, non-literal `k_expr = 2 + 2`,
        // condition-dependent `k_cond = condition().supply_scale * 3`, and an
        // unevaluable `layout()` expression that produces a plain note instead
        // of a red runner error.
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "reference = q(\"1 V\")",
                    "reference = q(\"1 V\")\nk = 4\nk_expr = 2 + 2\nk_cond = condition().supply_scale * 3\nweights = {\"outa\": q(\"1 1\"), \"outb\": q(\"2 1\")}",
                )
                .replace(
                    "        \"area\": test(",
                    "        \"formula_mc\": test(\n            measures = [m := monte_carlo(bench().gain, samples = 3)],\n            expect = [\n                at_most(worst(mean(m.outputs.low * weights)), q(\"2 V\"), label = \"weighted_every\"),\n                at_most(each(mean(weights * m.outputs.low)), q(\"2 V\"), label = \"weighted_{}\"),\n                at_most(worst(k * sigma(m.linearity[:-1])), q(\"5 1\"), label = \"k_lit_every\"),\n                at_most(k * sigma(m.gain), q(\"5 V/V\"), label = \"k_lit_plain\"),\n                at_most(worst(k_expr * sigma(m.linearity[:-1])), q(\"5 1\"), label = \"k_expr_every\"),\n                at_most(worst(k_cond * sigma(m.outputs.low)), q(\"2 V\"), label = \"k_cond_every\"),\n            ],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let samples_out = [
            [("outa", 0.2, 3.0), ("outb", 0.3, 3.0)],
            [("outa", 0.25, 3.0), ("outb", 0.4, 3.0)],
            [("outa", 0.3, 3.0), ("outb", 0.5, 3.0)],
        ];
        let samples_lin = [[0.1, 0.2, 0.9], [0.15, 0.4, 0.9], [0.12, 0.3, 0.9]];
        let gains = [2.0, 2.2, 2.4];
        let mut entries: Vec<(String, Outcome)> = Vec::new();
        for s in 0..3 {
            entries.push((
                format!("formula_mc/0/m/{s}"),
                crate::testing::probe_result_with_outputs(
                    gains[s],
                    1.0,
                    &samples_lin[s],
                    &samples_out[s],
                ),
            ));
        }
        let extracted_bytes = extracted(
            entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let found = evaluated_check(spec, "formula_mc", extracted_bytes);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);
        let sample_of = |label: &str| {
            read.samples
                .iter()
                .find(|s| s.test == "formula_mc" && s.label == label)
                .cloned()
                .unwrap_or_else(|| panic!("no samples of {label}"))
        };

        // worst(mean(m.outputs.low * weights)): outb has weight 2 -> [0.6, 0.8, 1.0] V.
        let we = sample_of("weighted_every");
        assert_eq!(
            (we.error.as_str(), we.note.as_str(), we.axis.as_str()),
            ("", "", "mean")
        );
        assert_eq!(we.unit, "V");
        assert_eq!(
            line(read, "weighted_every").cells[0].every_key.as_deref(),
            Some("outb")
        );
        for (got, want) in we.values.iter().zip([0.6, 0.8, 1.0]) {
            assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
        }

        // each(mean(weights * m.outputs.low)): weights written BEFORE measure.
        let wa = sample_of("weighted_outa");
        assert_eq!(
            (wa.error.as_str(), wa.note.as_str(), wa.axis.as_str()),
            ("", "", "mean")
        );
        assert_eq!(wa.unit, "mV");
        for (got, want) in wa.values.iter().zip([200.0, 250.0, 300.0]) {
            assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
        }
        let wb = sample_of("weighted_outb");
        assert_eq!(
            (wb.error.as_str(), wb.note.as_str(), wb.axis.as_str()),
            ("", "", "mean")
        );
        assert_eq!(wb.unit, "V");
        for (got, want) in wb.values.iter().zip([0.6, 0.8, 1.0]) {
            assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
        }

        // k = 4 (literal), k_expr = 2 + 2 (non-literal), k_cond (condition-dependent): all "spread".
        for (label, want_values) in [
            ("k_lit_every", vec![0.2, 0.4, 0.3]),
            ("k_lit_plain", vec![2.0, 2.2, 2.4]),
            ("k_expr_every", vec![0.2, 0.4, 0.3]),
            ("k_cond_every", vec![0.3, 0.4, 0.5]),
        ] {
            let smp = sample_of(label);
            assert_eq!(
                (smp.error.as_str(), smp.note.as_str(), smp.axis.as_str()),
                ("", "", "spread"),
                "{label}"
            );
            assert_eq!(smp.values.len(), want_values.len(), "{label}");
            for (got, want) in smp.values.iter().zip(&want_values) {
                assert!((got - want).abs() < 1e-9, "{label}: got {got}, want {want}");
            }
        }

        // An expression the view cannot evaluate (reads the layout's
        // coupling, which the view's block doesn't carry) produces a plain
        // note rather than a red runner error, even on a real runner report.
        // A statistic reads no layout().area, which a test of measures
        // doesn't read (spec_format's checker).
        let layout_spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"layout_mc\": test(\n            measures = [m := monte_carlo(bench().gain, samples = 3)],\n            expect = [at_most(mean(m.high * layout().coupling[\"inp\"][\"out\"]), q(\"1 V*F\"), label = \"lay_mean\")],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let lay_extracted = extracted(vec![
            ("layout_mc/0/m/0", probe_result(2.0, 0.2, &[])),
            ("layout_mc/0/m/1", probe_result(2.0, 0.4, &[])),
            ("layout_mc/0/m/2", probe_result(2.0, 0.6, &[])),
        ]);
        let lay_check = evaluated_check_allowing_errors(
            layout_spec,
            "layout_mc",
            lay_extracted,
            Some(crate::testing::q(1.0, "m^2")),
        );
        let lay_view = crate::testing::made_of(layout_spec, Some(lay_check), None).expect("a view");
        let lay_smp = results(&lay_view, false)
            .samples
            .iter()
            .find(|s| s.test == "layout_mc" && s.label == "lay_mean")
            .expect("samples");
        assert!(lay_smp.values.is_empty());
        assert_eq!(lay_smp.error, "", "never a red runner error");
        assert!(
            lay_smp.note.contains("layout data"),
            "plain view note: {:?}",
            lay_smp.note
        );
    }

    #[test]
    fn condition_dependent_formula_does_not_leak_cached_value_across_conditions() {
        // `factor = condition().supply_scale - 0.75` is -0.25 at supply scale
        // 0.5 and +0.25 at supply scale 1.0. Each condition must get a fresh
        // `Values` cache so that `mean(m.high * factor)` doesn't reuse
        // condition 0's negative factor at condition 1. A spread takes no
        // negative factor, which the run refuses, so `scale * sigma(m.high)`
        // takes the supply scale, 0.5 and 1.0, a spread at each condition.
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "reference = q(\"1 V\")",
                    "reference = q(\"1 V\")\nfactor = condition().supply_scale - 0.75\nscale = condition().supply_scale",
                )
                .replace(
                    "        \"area\": test(",
                    "        \"signed_mc\": test(\n            conditions = corners(\"tt\") * supplies(0.5, 1.0),\n            measures = [m := monte_carlo(bench().gain, samples = 3)],\n            expect = [\n                at_most(mean(m.high * factor), q(\"1 V\"), label = \"mean_signed\"),\n                at_most(scale * sigma(m.high), q(\"1 V\"), label = \"spread_scaled\"),\n            ],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let highs = [0.2, 0.3, 0.4];
        let mut entries: Vec<(String, Outcome)> = Vec::new();
        for cond in 0..2 {
            for (s, &high) in highs.iter().enumerate() {
                entries.push((
                    format!("signed_mc/{cond}/m/{s}"),
                    probe_result(2.0, high, &[]),
                ));
            }
        }
        let extracted_bytes = extracted(
            entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let found = evaluated_check(spec, "signed_mc", extracted_bytes);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);
        let sample_of = |label: &str, cond: u32| {
            read.samples
                .iter()
                .find(|s| s.test == "signed_mc" && s.label == label && s.condition == cond)
                .cloned()
                .unwrap_or_else(|| panic!("no samples of {label}@{cond}"))
        };

        // mean(m.high * factor): cond 0 has mean -75 mV, cond 1 has mean +75 mV.
        let m0 = sample_of("mean_signed", 0);
        let m1 = sample_of("mean_signed", 1);
        assert_eq!(m0.unit, "mV");
        assert_eq!(m1.unit, "mV");
        assert!((m0.mean - (-75.0)).abs() < 1e-9, "cond 0 mean {}", m0.mean);
        assert!((m1.mean - 75.0).abs() < 1e-9, "cond 1 mean {}", m1.mean);

        // scale * sigma(m.high): a positive factor at each condition, so a
        // spread at each.
        let s0 = sample_of("spread_scaled", 0);
        let s1 = sample_of("spread_scaled", 1);
        assert_eq!(s0.error, "");
        assert_eq!(s1.error, "");
        assert_eq!(s0.axis, "spread");
        assert_eq!(s1.axis, "spread");
    }

    #[test]
    fn sample_returning_level_in_linear_field_is_refused_in_runner_and_view() {
        // A measurement type must return each quantity in its field's stated
        // unit (`V/V` for `gain`), never a level (`dB`): both the runner and
        // the spec view refuse a sample that bypasses `_checked` with `dB`,
        // surfacing the refusal cleanly without panicking, while valid `V/V`
        // samples evaluate as expected.
        let gain_with_unit = |val: f64, unit: &str| {
            let pool = std::sync::Arc::new(
                buffa_descriptor::DescriptorPool::new(crate::testing::descriptors()).expect("pool"),
            );
            let payload = crate::testing::message(
                &pool,
                "ledare.bench_view_test.ProbeResult",
                vec![
                    ("gain", crate::testing::quantity(&pool, val, unit)),
                    ("high", crate::testing::quantity(&pool, 1.0, "V")),
                ],
            );
            Outcome::Result(Box::new(spec_fixtures::protocol::Packed {
                type_name: "ledare.bench_view_test.ProbeResult".into(),
                payload,
                ..Default::default()
            }))
        };
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"db_first\": test(\n            measures = [m := monte_carlo(bench().gain, samples = 3)],\n            expect = [\n                at_most(mean(m.gain), q(\"1 V/V\"), label = \"mean_gain\"),\n                at_most(3 * sigma(m.gain), q(\"1 V/V\"), label = \"sigma_gain\"),\n            ],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        // Valid samples in the field's stated unit (`V/V`) succeed.
        let valid_entries: Vec<(String, Outcome)> = [0.1, 0.2, 0.3]
            .iter()
            .enumerate()
            .map(|(s, &v)| (format!("db_first/0/m/{s}"), gain_with_unit(v, "V/V")))
            .collect();
        let valid_bytes = extracted(
            valid_entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let found = evaluated_check(spec, "db_first", valid_bytes);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);
        for (label, want_axis) in [("mean_gain", "mean"), ("sigma_gain", "spread")] {
            let smp = read
                .samples
                .iter()
                .find(|s| s.test == "db_first" && s.label == label)
                .unwrap_or_else(|| panic!("no samples of {label}"));
            assert_eq!(smp.error, "", "{label}");
            assert_eq!(smp.note, "", "{label}");
            assert_eq!(smp.unit, "V/V", "{label}");
            assert_eq!(smp.axis, want_axis, "{label}");
            for (got, want) in smp.values.iter().zip([0.1, 0.2, 0.3]) {
                assert!(
                    (got - want).abs() < 1e-12,
                    "{label}: got {got}, want {want}"
                );
            }
            assert!((smp.mean - 0.2).abs() < 1e-12, "{label}: mean {}", smp.mean);
            assert!(
                (smp.sigma - 0.1).abs() < 1e-12,
                "{label}: sigma {}",
                smp.sigma
            );
        }
        let mut json = String::new();
        crate::results_html::json(&view, &mut json, false);
        for label in ["mean_gain", "sigma_gain"] {
            let line = format!("{{\"t\":\"db_first\",\"l\":\"{label}\",\"e\":\"{label}\",");
            assert!(json.contains(&format!("{line}\"u\":\"V/V\"")), "{json}");
        }
        assert!(!json.contains("\"mk\":"), "same V/V unit needs no mk");

        // A sample returning `dB` in `gain` (`V/V`) is refused by both the
        // runner and the view.
        let bad_entries: Vec<(String, Outcome)> = [(-20.0, "dB"), (0.2, "V/V"), (0.3, "V/V")]
            .iter()
            .enumerate()
            .map(|(s, &(v, u))| (format!("db_first/0/m/{s}"), gain_with_unit(v, u)))
            .collect();
        let bad_bytes = extracted(
            bad_entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let bad_check = evaluated_check_allowing_errors(spec, "db_first", bad_bytes, None);
        let bad_view = crate::testing::made_of(spec, Some(bad_check), None).expect("a view");
        let bad_read = results(&bad_view, false);
        for label in ["mean_gain", "sigma_gain"] {
            let smp = bad_read
                .samples
                .iter()
                .find(|s| s.test == "db_first" && s.label == label)
                .unwrap_or_else(|| panic!("no samples of {label}"));
            assert!(
                smp.error.contains(
                    "gain: \"dB\" is no unit of dimension \"V/V\": a field of \"V/V\" takes linear units"
                ),
                "{label}: {}",
                smp.error
            );
        }
    }

    #[test]
    fn extraction_failure_on_every_line_shows_sample_error() {
        // When a sample of `worst(3 * sigma(m.linearity))` fails to extract,
        // the report has no judged key at that condition; the Samples tab must
        // carry the extraction error rather than returning empty ("No samples.").
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"every_err\": test(\n            conditions = corners(\"tt\", \"ss\"),\n            measures = [m := monte_carlo(bench().gain, samples = 3)],\n            expect = [\n                at_most(worst(3 * sigma(m.linearity)), q(\"2 1\"), label = \"lin_every\"),\n                at_most(3 * sigma(m.gain), q(\"2 V/V\"), label = \"gain_plain\"),\n            ],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let mut entries: Vec<(String, Outcome)> = Vec::new();
        for s in 0..3 {
            entries.push((
                format!("every_err/0/m/{s}"),
                probe_result(2.0 + 0.1 * s as f64, 1.0, &[0.1, 0.2, 0.3 + 0.1 * s as f64]),
            ));
        }
        entries.push((
            "every_err/1/m/0".into(),
            probe_result(2.0, 1.0, &[0.1, 0.2, 0.3]),
        ));
        entries.push((
            "every_err/1/m/1".into(),
            Outcome::Error("the solver didn't converge".into()),
        ));
        entries.push((
            "every_err/1/m/2".into(),
            probe_result(2.2, 1.0, &[0.1, 0.2, 0.5]),
        ));
        let extracted_bytes = extracted(
            entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let found = evaluated_check_allowing_errors(spec, "every_err", extracted_bytes, None);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);
        for label in ["lin_every", "gain_plain"] {
            let ok_smp = read
                .samples
                .iter()
                .find(|s| s.test == "every_err" && s.label == label && s.condition == 0)
                .expect("cond 0 samples");
            assert_eq!(ok_smp.error, "", "{label}@0");
            assert_eq!(ok_smp.values.len(), 3, "{label}@0");

            let bad_smp = read
                .samples
                .iter()
                .find(|s| s.test == "every_err" && s.label == label && s.condition == 1)
                .expect("cond 1 samples");
            assert!(bad_smp.values.is_empty(), "{label}@1");
            assert_eq!(bad_smp.note, "", "{label}@1");
            assert_eq!(
                bad_smp.error, "sample 1: the solver didn't converge",
                "{label}@1"
            );
        }
    }

    #[test]
    fn extraction_failure_of_another_measure_on_every_line_shows_its_error() {
        // The population's samples all extract, and another measure that the
        // expectation reads outside its statistic fails: the runner refuses
        // the condition, and the Samples tab shows that failure.
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"every_other\": test(\n            conditions = corners(\"tt\"),\n            measures = [m := monte_carlo(bench().gain, samples = 3), n := bench().gain],\n            expect = [\n                at_most(worst(3 * sigma(m.linearity) + n.linearity[0]), q(\"2 1\"), label = \"lin_every\"),\n            ],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let mut entries: Vec<(String, Outcome)> = (0..3)
            .map(|s| {
                (
                    format!("every_other/0/m/{s}"),
                    probe_result(2.0 + 0.1 * s as f64, 1.0, &[0.1, 0.2, 0.3 + 0.1 * s as f64]),
                )
            })
            .collect();
        entries.push((
            "every_other/0/n/0".into(),
            Outcome::Error("nominal failed".into()),
        ));
        let extracted_bytes = extracted(
            entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let found = evaluated_check_allowing_errors(spec, "every_other", extracted_bytes, None);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);
        let samples = read
            .samples
            .iter()
            .find(|s| s.test == "every_other" && s.label == "lin_every")
            .expect("samples");
        assert!(samples.values.is_empty());
        assert_eq!(samples.error, "n: nominal failed");

        // A call that the pool never extracted is refused where the runner
        // refuses it, before a later measure's failure.
        let missing = extracted(
            entries
                .iter()
                .filter(|(id, _)| id != "every_other/0/m/0")
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        let found = evaluated_check_allowing_errors(spec, "every_other", missing, None);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);
        let samples = read
            .samples
            .iter()
            .find(|s| s.test == "every_other" && s.label == "lin_every")
            .expect("samples");
        assert_eq!(
            samples.error,
            "sample 0: the pool extracted no result of it"
        );
    }

    #[test]
    fn a_line_whose_key_the_measured_collection_lacks_is_of_no_expectation() {
        // `7_3sigma` fits `{}_3sigma`, but the pool's results have codes 0
        // to 2 alone: shown as a line of no expectation, which says why.
        let found = codes_check(&[("1_3sigma", 0.6), ("7_3sigma", 0.3)]);
        let view = crate::testing::made_of(codes_spec(), Some(found), None).expect("a view");
        let read = results(&view, false);
        assert_eq!(line(read, "1_3sigma").key.as_deref(), Some("1"));
        let stray = line(read, "7_3sigma");
        assert_eq!(stray.expectation, "");
        assert_eq!(
            stray.unowned,
            "the report's line 7_3sigma is of no expectation of the spec: {}_3sigma gives it with the key 7, which the collection that it reads doesn't have (0, 1, 2)"
        );
    }

    #[test]
    fn a_member_line_over_the_layouts_coupling_is_of_the_aggressors_that_the_block_has() {
        // `each(layout().coupling["inp"])` after layout, the runner's other
        // kind of collection: its keys the aggressors into `inp` of the
        // pool's block under test (`Scope::layout_crossing`), and a literal
        // label that its pattern also gives ambiguous.
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"coupled\": test(expect = [\n            at_most(each(layout().coupling[\"inp\"]), q(\"1 fF\"), label = \"inp_from_{}\"),\n            at_most(layout().area, q(\"1e-9 m^2\"), label = \"inp_from_out\"),\n        ]),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let mut after = check(Netlist::EXTRACTED, "amp_0_extracted", [33.5, 29.0, 32.0]);
        for (label, value) in [
            ("inp_from_clk", 0.1),
            ("inp_from_out", 0.2),
            ("inp_from_vdd", 0.3),
        ] {
            let mut m = crate::testing::measured("coupled", label, "tt", 27.0, value, 0.0);
            m.unit = "fF".into();
            after.reports[0].measurements.push(m);
        }
        let femto = |value: f64| quantity_rust_proto::ledare::Quantity {
            value: Some(value),
            unit: Some("F".into()),
            ..Default::default()
        };
        let mut block = spec_fixtures::BlockUnderTest::default();
        block.coupling.insert(
            "inp".into(),
            spec_fixtures::Coupling {
                aggressors: [
                    ("clk".to_string(), femto(1e-16)),
                    ("out".to_string(), femto(2e-16)),
                ]
                .into_iter()
                .collect(),
                ..Default::default()
            },
        );
        after.block_under_test = Some(block);
        let view = crate::testing::made_of(spec, None, Some(after)).expect("a view");
        let read = results(&view, true);
        let clk = line(read, "inp_from_clk");
        assert_eq!(
            (clk.expectation.as_str(), clk.key.as_deref()),
            ("inp_from_{}", Some("clk"))
        );
        assert_eq!(
            line(read, "inp_from_out").unowned,
            "the report's line inp_from_out is of several of the spec's expectations: inp_from_out, inp_from_{}"
        );
        assert_eq!(
            line(read, "inp_from_vdd").unowned,
            "the report's line inp_from_vdd is of no expectation of the spec: inp_from_{} gives it with the key vdd, which the collection that it reads doesn't have (clk, out)"
        );
    }

    #[test]
    fn a_literal_label_of_different_quantities_is_a_line_of_its_evaluations_and_no_worst() {
        // The report drops the summary of a label recorded in dB and in fF
        // (summaries.rs, `refuse_mixed_units`) and keeps its measurements.
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        let report = &mut found.reports[0];
        report.measurements[1].unit = "fF".into();
        report.measurements[1].value = 2.0;
        report.measurements[1].passed = false;
        let view = made_with(Some(found), None);
        let read = results(&view, false);
        let gain = line(read, "gain");
        assert!(
            gain.mixed.contains("dB") && gain.mixed.contains("fF"),
            "{}",
            gain.mixed
        );
        assert_eq!(gain.worst, -1);
        assert!(gain.checked && !gain.passed);
        assert!(gain.cells.iter().all(|c| !c.ranked && c.rank == 0));
        assert_eq!(gain.cells[1].text, "2 fF");
        assert_eq!(gain.cells[0].text, "34 dB");
        // Each cell's one evaluation with its own limit and verdict, in its
        // own unit, which the hover and the detail show.
        assert_eq!(gain.cells[0].evaluations, ["34 dB against ≥ 30 dB, passes"]);
        assert_eq!(gain.cells[1].evaluations, ["2 fF against ≥ 30 fF, fails"]);
        // The page writes each in its own unit, and never 2 in dB.
        let page = crate::html::render(&view, &crate::html::Options::default(), true, "results");
        assert!(page.contains("\"t\":\"2 fF\""), "its own unit");
        assert!(page.contains("\"mx\":"), "its sentence");
    }

    #[test]
    fn a_generated_label_without_a_summary_is_still_a_line() {
        // A member of `each(...)` across a collection recorded in two units
        // at its condition, as two expectations that give its label may:
        // the report keeps both measurements and drops its summary.
        let mut found = codes_check(&[("1_3sigma", 0.6), ("1_3sigma", 2.0)]);
        let report = &mut found.reports[0];
        let last = report.measurements.len() - 1;
        report.measurements[last].unit = "fF".into();
        report.measurements[last].passed = false;
        let view = crate::testing::made_of(codes_spec(), Some(found), None).expect("a view");
        let read = results(&view, false);
        let member = line(read, "1_3sigma");
        assert_eq!(
            (member.expectation.as_str(), member.key.as_deref()),
            ("{}_3sigma", Some("1"))
        );
        assert!(!member.mixed.is_empty());
        assert!(member.checked && !member.passed);
        let evaluations = &member.cells[0].evaluations;
        assert_eq!(evaluations.len(), 2, "{evaluations:?}");
        assert!(
            evaluations
                .iter()
                .any(|e| e.starts_with("2 fF") && e.contains("fails")),
            "{evaluations:?}"
        );
        assert!(
            evaluations
                .iter()
                .any(|e| e.starts_with("0.6,") || e.starts_with("0.6 ")),
            "{evaluations:?}"
        );
    }

    #[test]
    fn a_value_is_never_written_in_a_unit_that_it_was_not_converted_to() {
        use measurement_rust_proto::ledare::{Limit, limit};
        let mut m = crate::testing::measured("t", "c", "tt", 27.0, 2.0, 0.0);
        m.unit = "fF".into();
        m.passed = false;
        m.limit = buffa::MessageField::some(Limit {
            kind: Some(limit::Kind::AtMost(1.0)),
            ..Default::default()
        });
        // In a line of m^2, which fF doesn't convert to: its own unit.
        let text = crate::results::evaluation_text(&m, "m^2");
        assert!(text.starts_with("2 fF"), "{text}");
        assert!(text.contains("≤ 1 fF"), "{text}");
        assert!(text.contains("fails"), "{text}");
        assert!(!text.contains("m^2") && !text.contains("m²"), "{text}");
        assert_eq!(
            crate::results::limit_text(m.limit.as_option().unwrap(), "fF", "m^2"),
            "≤ 1 fF"
        );
        // Where it converts, in the line's unit.
        assert!(crate::results::evaluation_text(&m, "aF").starts_with("2000 aF"));
    }

    #[test]
    fn keys_of_a_population_whose_samples_disagree_are_none_as_the_runner_rejects_them() {
        // The runner refuses a population whose samples' collections differ
        // in their keys (evaluation.rs, `crossing_figures`): sample 2 has a
        // fourth code. Its key is none that the runner used, so a literal
        // `3_3sigma` is the literal's line, not ambiguous.
        let spec: &'static str = Box::leak(
            codes_spec()
                .replace(
                    "label = \"{}_3sigma\")],",
                    "label = \"{}_3sigma\"), at_most(3 * sigma(curves.gain), q(\"1 V/V\"), label = \"3_3sigma\")],",
                )
                .into_boxed_str(),
        );
        let mut found = codes_check(&[("3_3sigma", 0.3)]);
        let codes: [&[f64]; 3] = [&[0.1, 0.2, 0.3], &[0.1, 0.4, 0.3], &[0.1, 0.3, 0.3, 0.9]];
        let ids: Vec<String> = (0..3).map(|s| format!("codes/0/curves/{s}")).collect();
        found.extracted = extracted(
            ids.iter()
                .zip(codes)
                .map(|(id, linearity)| (id.as_str(), probe_result(2.0, 1.0, linearity)))
                .collect(),
        );
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let read = results(&view, false);
        let literal = line(read, "3_3sigma");
        assert_eq!(literal.unowned, "");
        assert_eq!(literal.expectation, "3_3sigma");
    }

    #[test]
    fn a_population_with_an_errored_sample_gives_no_keys_as_the_runner_refuses_it() {
        // The runner reads a case's samples in order and refuses it at the
        // first whose result is missing or errored (evaluation.rs,
        // `crossing_figures`): its later samples' fourth code is no key that
        // it used, so the literal `3_3sigma` is the literal's line.
        let spec: &'static str = Box::leak(
            codes_spec()
                .replace(
                    "label = \"{}_3sigma\")],",
                    "label = \"{}_3sigma\"), at_most(3 * sigma(curves.gain), q(\"1 V/V\"), label = \"3_3sigma\")],",
                )
                .into_boxed_str(),
        );
        let mut found = codes_check(&[("3_3sigma", 0.3)]);
        let four: &[f64] = &[0.1, 0.2, 0.3, 0.9];
        found.extracted = extracted(vec![
            (
                "codes/0/curves/0",
                Outcome::Error("ValueError: diverged".into()),
            ),
            ("codes/0/curves/1", probe_result(2.0, 1.0, four)),
            ("codes/0/curves/2", probe_result(2.0, 1.0, four)),
        ]);
        let view = crate::testing::made_of(spec, Some(found), None).expect("a view");
        let literal = line(results(&view, false), "3_3sigma");
        assert_eq!(literal.unowned, "");
        assert_eq!(literal.expectation, "3_3sigma");
    }

    #[test]
    fn a_reports_shards_merge_into_one_line_its_worst_the_least_of_them() {
        let whole = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        let report = &whole.reports[0];
        let mut first = report.clone();
        let mut second = report.clone();
        first.measurements.truncate(2);
        second.measurements = report.measurements[2..].to_vec();
        second.errors.clear();
        let summary = |r: &mut spec_report_rust_proto::ledare::SpecReport, n: i32| {
            let worst = r
                .measurements
                .iter()
                .min_by(|a, b| a.margin.total_cmp(&b.margin))
                .cloned()
                .expect("a worst");
            r.expectations[0].evaluations = n;
            r.expectations[0].worst = MessageField::some(worst);
        };
        summary(&mut first, 2);
        summary(&mut second, 1);
        let sharded = crate::results::Check {
            reports: vec![first, second],
            ..check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])
        };
        let view = made_with(Some(sharded), None);
        let gain = line(results(&view, false), "gain");
        assert_eq!(gain.cells.iter().filter(|c| c.measured).count(), 3);
        assert_eq!(gain.evaluations, 3);
        // The worst of both shards: 31 dB, at tt, 125 °C.
        assert_eq!(gain.worst, 1);
        assert_eq!(gain.cells[3].error, "the solver didn't converge");
    }

    #[test]
    fn two_stages_keep_their_units_and_worsts_and_a_line_missing_from_one_is_unchecked() {
        let before = high_check(Netlist::SCHEMATIC, [0.9, 0.95, 0.98], [0.8; 3]);
        let mut after = high_check(Netlist::EXTRACTED, [1.2, 0.85, 1.1], [0.8; 3]);
        for m in &mut after.reports[0].measurements {
            m.value *= 1e3;
            m.margin *= 1e3;
            m.unit = "mV".into();
            if let Some(limit) = m.limit.as_option_mut()
                && let Some(measurement_rust_proto::ledare::limit::Kind::AtLeast(bound)) =
                    &mut limit.kind
            {
                *bound *= 1e3;
            }
        }
        let view = made_with(Some(before), Some(after));
        let (s, x) = (
            line(results(&view, false), "high"),
            line(results(&view, true), "high"),
        );
        assert_eq!((s.unit.as_str(), x.unit.as_str()), ("mV", "V"));
        assert_eq!((s.worst, x.worst), (0, 1));
        // `gain`, of the spec, is in neither report: unchecked in both.
        assert!(!line(results(&view, false), "gain").checked);
        assert!(!line(results(&view, true), "gain").checked);
    }

    #[test]
    fn judged_field_accepts_bare_each_and_worst_and_refuses_expressions() {
        use crate::results_html::{JudgedField, judged_field};
        let exp = |value: &str, measures: &[&str]| proto::Expectation {
            value: value.into(),
            measures: measures.iter().map(|m| (*m).into()).collect(),
            ..Default::default()
        };
        assert_eq!(
            judged_field(&exp("curve.gain_error", &["curve"])),
            Some(JudgedField::Bare("curve", "gain_error".into()))
        );
        assert_eq!(
            judged_field(&exp("curve.nested.gain", &["curve"])),
            Some(JudgedField::Bare("curve", "nested.gain".into()))
        );
        assert_eq!(
            judged_field(&exp("each(curve.linearity)", &["curve"])),
            Some(JudgedField::Each("curve", "linearity".into()))
        );
        assert_eq!(
            judged_field(&exp("each(curve.outputs.low)", &["curve"])),
            Some(JudgedField::Each("curve", "outputs.low".into()))
        );
        assert_eq!(
            judged_field(&exp("worst(curve.current_budget)", &["curve"])),
            Some(JudgedField::Every("curve", "current_budget".into()))
        );
        assert_eq!(
            judged_field(&exp("worst(weights.dnl_magnitude[1:])", &["weights"])),
            Some(JudgedField::Every("weights", "dnl_magnitude".into()))
        );
        assert_eq!(
            judged_field(&exp("worst(weights.dnl_magnitude[:16])", &["weights"])),
            Some(JudgedField::Every("weights", "dnl_magnitude".into()))
        );
        assert_eq!(
            judged_field(&exp("each(cycles.cycles[1:-1].energy)", &["cycles"])),
            Some(JudgedField::Each("cycles", "cycles.energy".into()))
        );
        assert_eq!(
            judged_field(&exp("each(curve.outputs.settling[1])", &["curve"])),
            Some(JudgedField::Each("curve", "outputs.settling[1]".into()))
        );
        assert_eq!(
            judged_field(&exp("worst(cycles.cycles[1:].samples[0])", &["cycles"])),
            Some(JudgedField::Every("cycles", "cycles.samples[0]".into()))
        );
        // Constant single-member subscripts: bare index, map key, map key then
        // index, list index then index, empty map key, and dot inside map key.
        assert_eq!(
            judged_field(&exp("curve.a[0]", &["curve"])),
            Some(JudgedField::Member("curve", "a".into(), "0".into()))
        );
        assert_eq!(
            judged_field(&exp("cycles.cycles[2].decision_time", &["cycles"])),
            Some(JudgedField::Member(
                "cycles",
                "cycles.decision_time".into(),
                "2".into()
            ))
        );
        assert_eq!(
            judged_field(&exp("curve.outputs[\"outa\"].low", &["curve"])),
            Some(JudgedField::Member(
                "curve",
                "outputs.low".into(),
                "outa".into()
            ))
        );
        assert_eq!(
            judged_field(&exp("curve.outputs[\"\"].low", &["curve"])),
            Some(JudgedField::Member(
                "curve",
                "outputs.low".into(),
                "".into()
            ))
        );
        assert_eq!(
            judged_field(&exp("curve.outputs[\"a.b\"].low", &["curve"])),
            Some(JudgedField::Member(
                "curve",
                "outputs.low".into(),
                "a.b".into()
            ))
        );
        assert_eq!(
            judged_field(&exp("curve.outputs[\"outa\"].settling[1]", &["curve"])),
            Some(JudgedField::Member(
                "curve",
                "outputs.settling[1]".into(),
                "outa".into()
            ))
        );
        assert_eq!(
            judged_field(&exp(
                "curve.nested.outputs[\"outa\"].steps[0].samples[1]",
                &["curve"]
            )),
            Some(JudgedField::Member(
                "curve",
                "nested.outputs.steps[0].samples[1]".into(),
                "outa".into()
            ))
        );
        assert_eq!(
            judged_field(&exp("groups.groups[0].items[1]", &["groups"])),
            Some(JudgedField::Member(
                "groups",
                "groups.items[1]".into(),
                "0".into()
            ))
        );
        // A field converted to dB, bare, a member or across a collection,
        // judges the field that it converts, through the conversion, which
        // it is known to convert.
        use crate::results_html::converts_judged_field;
        for (value, judged) in [
            (
                "amplitude_db(curve.gain_error)",
                JudgedField::Bare("curve", "gain_error".into()),
            ),
            (
                "power_db(curve.a[0])",
                JudgedField::Member("curve", "a".into(), "0".into()),
            ),
            (
                "each(amplitude_db(curve.linearity))",
                JudgedField::Each("curve", "linearity".into()),
            ),
            (
                "worst(power_db(weights.dnl_magnitude[1:]))",
                JudgedField::Every("weights", "dnl_magnitude".into()),
            ),
        ] {
            let expectation = exp(value, &["curve", "weights"]);
            assert_eq!(judged_field(&expectation), Some(judged), "{value}");
            assert!(converts_judged_field(&expectation), "{value}");
        }
        assert!(!converts_judged_field(&exp("curve.gain_error", &["curve"])));
        assert!(!converts_judged_field(&exp(
            "each(curve.linearity)",
            &["curve"]
        )));
        // Expressions, bare slices, negative indices, two map keys, unwrapped
        // dicts, stepped slices, double slices, malformed paths, unknown
        // measures, layout hooks and a conversion of anything but a field
        // are refused.
        for bad in [
            "amplitude_db(curve.a) + amplitude_db(curve.b)",
            "amplitude_db(2 * curve.a)",
            "amplitude_ratio(curve.a)",
            "power_db(each(curve.a))",
            "each(3 * sigma(curves.linearity))",
            "each(threshold_sensitivity(cases.linearity))",
            "each(curve.a + curve.b)",
            "each(curve.a) + each(curve.b)",
            "each(curve.a[0])",
            "each(curve.outputs[\"outa\"].low)",
            "each({\"a\": curve.outputs[\"outa\"].low, \"b\": curve.outputs[\"outb\"].high})",
            "abs(curve.a[0])",
            "2 * curve.outputs[\"outa\"].settling[1]",
            "curve.a[-1]",
            "curve.outputs[\"outa\"].settling[-1]",
            "curve.outputs[\"outa\"].sub[\"k\"]",
            "curve.outputs[\"outa\"][0]",
            "curve.a[0][1]",
            "curve[0]",
            "curve[\"outa\"]",
            "weights.dnl_magnitude[1:]",
            "nothing(curve.current_budget)",
            "worst(weights.dnl_magnitude[1:10:2])",
            "each(curve.a[1:].b[2:])",
            "each(curve.outputs.steps[0].items[1:])",
            "each(curve.outputs.settling[-1])",
            "each(curve.a[1:]x)",
            "each(curve..a)",
            "each(curve.a.)",
            "other.gain",
            "layout().area",
        ] {
            let expectation = exp(bad, &["curve", "curves", "cases", "weights"]);
            assert_eq!(judged_field(&expectation), None, "{bad}");
            assert!(!converts_judged_field(&expectation), "{bad}");
        }
    }

    #[test]
    fn cell_every_members_convert_units_keep_order_and_match_judged_cell() {
        use measurement_rust_proto::ledare::{Every, EveryMember, Limit, Sampled, limit};
        // Values in V around 20 mV so `line_unit` picks mV; member order is
        // preserved, units convert to mV, and the judged member matches cell.
        let mut with_members = crate::testing::measured("t", "spread", "tt", 27.0, 0.024, 0.006);
        with_members.unit = "V".into();
        with_members.quantity = true;
        with_members.limit = MessageField::some(Limit {
            kind: Some(limit::Kind::AtMost(0.030)),
            ..Default::default()
        });
        with_members.sampled = MessageField::some(Sampled {
            samples: 20,
            estimate: 0.018,
            confidence: 0.95,
            ..Default::default()
        });
        with_members.every = MessageField::some(Every {
            key: "outb".into(),
            count: 3,
            members: vec![
                EveryMember {
                    key: "outa".into(),
                    value: 0.012,
                    estimate: Some(0.009),
                    ..Default::default()
                },
                EveryMember {
                    key: "outb".into(),
                    value: 0.024,
                    estimate: Some(0.018),
                    ..Default::default()
                },
                EveryMember {
                    key: "outc".into(),
                    value: 0.006,
                    estimate: Some(0.0045),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let cell = crate::results::cell_of(
            &with_members,
            0,
            "mV",
            crate::results::MarginRatio {
                multiplier: 20.0,
                stated: true,
            },
        );
        let keys: Vec<&str> = cell.every_members.iter().map(|m| m.key.as_str()).collect();
        assert_eq!(keys, ["outa", "outb", "outc"]);
        assert!((cell.every_members[0].value - 12.0).abs() < 1e-12);
        assert!((cell.every_members[0].estimate.unwrap() - 9.0).abs() < 1e-12);
        // Judged member matches cell's own value and estimate identically.
        assert_eq!(cell.every_members[1].value, cell.value);
        assert_eq!(cell.every_members[1].estimate, cell.estimate);
        assert!((cell.every_members[2].value - 6.0).abs() < 1e-12);

        // Older report without `Every.members` leaves `every_members` empty.
        let mut older = with_members.clone();
        older.every.as_option_mut().unwrap().members.clear();
        let older_cell = crate::results::cell_of(
            &older,
            0,
            "mV",
            crate::results::MarginRatio {
                multiplier: 20.0,
                stated: true,
            },
        );
        assert!(older_cell.every_members.is_empty());
        assert_eq!(older_cell.every_key.as_deref(), Some("outb"));
    }

    #[test]
    fn every_statistic_reads_all_member_samples_across_lists_slices_and_maps() {
        use measurement_rust_proto::ledare::{Every, EveryMember, Limit, Sampled, limit};
        let spec = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "codes": test(
            conditions = corners("tt"),
            measures = [curves := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(3 * sigma(curves.linearity)), q("2 1"), label = "lin_all"),
                at_most(worst(3 * sigma(curves.linearity[1:])), q("2 1"), label = "lin_slice"),
                at_most(worst(mean(curves.outputs.low)), q("1 V"), label = "out_map"),
            ],
        ),
    },
)
"#;
        let mk_meas = |label: &str,
                       unit: &str,
                       limit_val: f64,
                       judged: &str,
                       members: &[(&str, f64, f64)]| {
            let &(jk, jv, je) = members.iter().find(|(k, ..)| *k == judged).unwrap();
            let mut m = crate::testing::measured("codes", label, "tt", 27.0, jv, limit_val - jv);
            m.unit = unit.into();
            m.quantity = true;
            m.limit = MessageField::some(Limit {
                kind: Some(limit::Kind::AtMost(limit_val)),
                ..Default::default()
            });
            m.sampled = MessageField::some(Sampled {
                samples: 3,
                estimate: je,
                confidence: 0.95,
                ..Default::default()
            });
            m.every = MessageField::some(Every {
                key: jk.into(),
                count: i32::try_from(members.len()).unwrap(),
                members: members
                    .iter()
                    .map(|&(k, v, e)| EveryMember {
                        key: k.into(),
                        value: v,
                        estimate: Some(e),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            });
            m
        };
        let m_all = mk_meas(
            "lin_all",
            "1",
            2.0,
            "1",
            &[("0", 0.0, 0.0), ("1", 0.6, 0.3), ("2", 0.3, 0.15)],
        );
        let m_slice = mk_meas(
            "lin_slice",
            "1",
            2.0,
            "1",
            &[("1", 0.6, 0.3), ("2", 0.3, 0.15)],
        );
        let m_map = mk_meas(
            "out_map",
            "V",
            1.0,
            "outb",
            &[("outa", 0.25, 0.2), ("outb", 0.65, 0.5)],
        );
        let measurements = vec![m_all, m_slice, m_map];
        let expectations = measurements
            .iter()
            .map(|m| spec_report_rust_proto::ledare::ExpectationSummary {
                test: "test_codes".into(),
                label: m.label.clone(),
                passed: true,
                evaluations: 1,
                worst: MessageField::some(m.clone()),
                ..Default::default()
            })
            .collect();
        let report = spec_report_rust_proto::ledare::SpecReport {
            block: "//test:amp".into(),
            pdk: "test".into(),
            module: "amp_0".into(),
            netlist: buffa::EnumValue::from(Netlist::SCHEMATIC),
            expectations,
            measurements,
            ..Default::default()
        };
        let check = crate::results::Check {
            reports: vec![report],
            extracted: extracted(vec![
                (
                    "codes/0/curves/0",
                    crate::testing::probe_result_with_collections(
                        2.0,
                        1.0,
                        &[0.0, 0.1, 0.2],
                        &[("outa", 0.18, 3.0), ("outb", 0.45, 3.0)],
                        &[],
                    ),
                ),
                (
                    "codes/0/curves/1",
                    crate::testing::probe_result_with_collections(
                        2.0,
                        1.0,
                        &[0.0, 0.2, 0.25],
                        &[("outa", 0.20, 3.0), ("outb", 0.50, 3.0)],
                        &[],
                    ),
                ),
                (
                    "codes/0/curves/2",
                    crate::testing::probe_result_with_collections(
                        2.0,
                        1.0,
                        &[0.0, 0.3, 0.3],
                        &[("outa", 0.22, 3.0), ("outb", 0.55, 3.0)],
                        &[],
                    ),
                ),
            ]),
            pool: None,
            figures: Vec::new(),
            block_under_test: None,
        };
        let view = crate::testing::made_of(spec, Some(check), None).expect("view");
        let res = results(&view, false);
        let smp = |label: &str| {
            res.samples
                .iter()
                .find(|s| s.label == label)
                .unwrap_or_else(|| panic!("samples for {label}"))
        };

        // Plain list: 3 members in order, [0] constant 0.0, judged [1] matches values.
        let all = smp("lin_all");
        assert_eq!(
            all.members
                .iter()
                .map(|m| m.key.as_str())
                .collect::<Vec<_>>(),
            ["0", "1", "2"]
        );
        assert_eq!(all.members[0].values, [0.0, 0.0, 0.0]);
        assert_eq!(all.members[1].values, all.values);
        assert_eq!(all.members[2].values, [0.2, 0.25, 0.3]);

        // List slice `[1:]`: keys "1" and "2" only, values match element 1 and 2.
        let slice = smp("lin_slice");
        assert_eq!(
            slice
                .members
                .iter()
                .map(|m| m.key.as_str())
                .collect::<Vec<_>>(),
            ["1", "2"]
        );
        assert_eq!(slice.members[0].values, [0.1, 0.2, 0.3]);
        assert_eq!(slice.members[1].values, [0.2, 0.25, 0.3]);

        // Map of messages (`outputs.low`): scaled linearly from V to mV along with line unit.
        let map = smp("out_map");
        assert_eq!(map.unit, "mV");
        assert_eq!(
            map.members
                .iter()
                .map(|m| m.key.as_str())
                .collect::<Vec<_>>(),
            ["outa", "outb"]
        );
        assert!((map.members[0].values[0] - 180.0).abs() < 1e-9);
        assert!((map.members[1].values[1] - 500.0).abs() < 1e-9);
    }

    #[test]
    fn member_samples_budget_keeps_judged_everywhere_and_all_members_on_favoured_conditions() {
        let cond = |corner: &str, temp: f64, idx: u32| proto::Condition {
            corner: corner.into(),
            temperature_c: temp,
            supply_scale: 1.0,
            vdd: 1.8,
            indices: vec![idx],
            ..Default::default()
        };
        let view = proto::BenchView {
            tests: vec![proto::Test {
                name: "mc".into(),
                conditions: MessageField::some(proto::Conditions {
                    // 4 conditions: 0 = nominal (tt, 27), 1 = worst (ss, 27),
                    // 2 = axis-worst (tt, 125), 3 = non-favoured (tt, 85 ->
                    // wait: temp 85 is unique so give two ss/125? Make 4 cells
                    // of a 2x2 grid: (tt,27)=0 nom, (tt,125)=1, (ss,27)=2, (ss,125)=3).
                    // If rank order is: 3 (worst=1), 0 (nom=2), 2 (ss,27=3), 1 (tt,125=4):
                    // favoured = worst(3), nom(0), corner tt->0, corner ss->3, temp 27->0, temp 125->3.
                    // So conditions 1 and 2 are NOT favoured!
                    conditions: vec![
                        cond("tt", 27.0, 0),
                        cond("tt", 125.0, 1),
                        cond("ss", 27.0, 2),
                        cond("ss", 125.0, 3),
                    ],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let cell = |condition: u32, rank: u32| proto::Cell {
            condition,
            measured: true,
            rank,
            every_key: Some("1".into()),
            ..Default::default()
        };
        let line = proto::Line {
            test: "mc".into(),
            label: "dnl".into(),
            worst: 3,
            cells: vec![cell(0, 2), cell(1, 4), cell(2, 3), cell(3, 1)],
            ..Default::default()
        };
        let mk_smp = |condition: u32| proto::Samples {
            test: "mc".into(),
            label: "dnl".into(),
            condition,
            values: vec![0.1, 0.2, 0.3],
            members: vec![
                proto::MemberSamples {
                    key: "0".into(),
                    values: (0..20).map(|i| i as f64 * 0.01).collect(),
                    ..Default::default()
                },
                proto::MemberSamples {
                    key: "1".into(),
                    values: vec![0.1, 0.2, 0.3],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut res = proto::Results {
            lines: vec![line.clone()],
            samples: (0..4).map(mk_smp).collect(),
            ..Default::default()
        };
        let favoured = crate::fill::favoured_conditions(&view, &[line], &[]);
        assert!(favoured[&("mc".into(), "dnl".into())].contains(&0));
        assert!(favoured[&("mc".into(), "dnl".into())].contains(&3));
        assert!(!favoured[&("mc".into(), "dnl".into())].contains(&1));
        assert!(!favoured[&("mc".into(), "dnl".into())].contains(&2));

        // Within a generous budget: every condition keeps its member samples.
        let mut within = res.clone();
        crate::fill::budget_member_samples(&mut within, &favoured, 0, false, 100_000);
        assert!(
            within
                .samples
                .iter()
                .all(|s| !s.members.is_empty() && !s.members_budgeted)
        );

        // Over a tight budget: favoured conditions (0, 3) keep all members,
        // non-favoured (1, 2) drop `members` and set `members_budgeted`, while
        // every condition keeps `values` (judged member).
        crate::fill::budget_member_samples(&mut res, &favoured, 0, false, 500);
        assert!(!res.samples[0].members.is_empty() && !res.samples[0].members_budgeted);
        assert!(res.samples[1].members.is_empty() && res.samples[1].members_budgeted);
        assert!(res.samples[2].members.is_empty() && res.samples[2].members_budgeted);
        assert!(!res.samples[3].members.is_empty() && !res.samples[3].members_budgeted);
        for s in &res.samples {
            assert_eq!(s.values, [0.1, 0.2, 0.3]);
        }
    }

    #[test]
    fn every_member_samples_share_normative_unit_across_members_and_fresh_formula_cache_per_condition()
     {
        // Condition-dependent formula `shift = condition().vdd` and mixed units
        // across members via a keyed formula (`mV` on judged member "b", `V` on
        // member "a", while the measurement returns every `low` field in its
        // stated unit `V`) must not leak cached formula values across
        // conditions and must pick one normative unit (`V`) across all members
        // of a condition.
        let spec = r#"
shift = condition().vdd
zeros = {"a": q("0 V"), "b": q("0 mV")}

spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "conds": test(
            conditions = corners("tt") * supplies(0.8, 1.2),
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(mean(zeros + m.outputs.low + shift)), q("5 V"), label = "shifted"),
            ],
        ),
    },
)
"#;
        let pool = std::sync::Arc::new(
            buffa_descriptor::DescriptorPool::new(crate::testing::descriptors()).expect("pool"),
        );
        let mk_map = |entries: &[(&str, f64, &str)]| {
            use buffa_descriptor::reflect::{
                DynamicMessage, MapKey, MapValue, ReflectMessageMut, Value as Field,
            };
            let mut map = MapValue::new();
            for &(name, val, u) in entries {
                let mut span =
                    DynamicMessage::new_by_name(pool.clone(), "ledare.bench_view_test.ProbeSpan")
                        .expect("span");
                let desc = pool.message(span.message_index());
                span.try_set(
                    desc.field_by_name("low").unwrap(),
                    crate::testing::quantity(&pool, val, u),
                )
                .unwrap();
                span.try_set(
                    desc.field_by_name("high").unwrap(),
                    crate::testing::quantity(&pool, 3.0, "V"),
                )
                .unwrap();
                map.insert(MapKey::String(name.into()), Field::Message(span));
            }
            Field::Map(map)
        };
        let mk_outcome = |out: &[(&str, f64, &str)]| {
            let payload = crate::testing::message(
                &pool,
                "ledare.bench_view_test.ProbeResult",
                vec![
                    ("gain", crate::testing::quantity(&pool, 2.0, "V/V")),
                    ("high", crate::testing::quantity(&pool, 1.0, "V")),
                    ("outputs", mk_map(out)),
                ],
            );
            Outcome::Result(Box::new(spec_fixtures::protocol::Packed {
                type_name: "ledare.bench_view_test.ProbeResult".into(),
                payload,
                ..Default::default()
            }))
        };
        // Condition 0: vdd = 1.44 V; condition 1: vdd = 2.16 V.
        // For `shifted`: judged member "b" evaluates in `mV` (via `zeros["b"]`)
        // while non-judged "a" evaluates in `V` -> condition's shared normative
        // unit is `V` (never picked from the judged member alone), and
        // condition 1 adds 2.16 V (fresh formula cache per condition) for both
        // members.
        let extracted_bytes = extracted(vec![
            (
                "conds/0/m/0",
                mk_outcome(&[("a", 0.10, "V"), ("b", 0.40, "V")]),
            ),
            (
                "conds/0/m/1",
                mk_outcome(&[("a", 0.20, "V"), ("b", 0.50, "V")]),
            ),
            (
                "conds/0/m/2",
                mk_outcome(&[("a", 0.30, "V"), ("b", 0.60, "V")]),
            ),
            (
                "conds/1/m/0",
                mk_outcome(&[("a", 0.10, "V"), ("b", 0.40, "V")]),
            ),
            (
                "conds/1/m/1",
                mk_outcome(&[("a", 0.20, "V"), ("b", 0.50, "V")]),
            ),
            (
                "conds/1/m/2",
                mk_outcome(&[("a", 0.30, "V"), ("b", 0.60, "V")]),
            ),
        ]);
        let check = evaluated_check(spec, "conds", extracted_bytes);
        let view = crate::testing::made_of(spec, Some(check), None).expect("view");
        let res = results(&view, false);
        let s0 = res
            .samples
            .iter()
            .find(|s| s.label == "shifted" && s.condition == 0)
            .unwrap();
        let s1 = res
            .samples
            .iter()
            .find(|s| s.label == "shifted" && s.condition == 1)
            .unwrap();
        assert_eq!(s0.unit, "V");
        assert_eq!(s1.unit, "V");
        assert!((s0.members[0].values[0] - 1.54).abs() < 1e-9);
        assert!((s0.members[0].values[1] - 1.64).abs() < 1e-9);
        assert!((s0.members[0].values[2] - 1.74).abs() < 1e-9);
        assert!((s0.members[1].values[0] - 1.84).abs() < 1e-9);
        assert!((s1.members[0].values[0] - 2.26).abs() < 1e-9);
        assert!((s1.members[0].values[1] - 2.36).abs() < 1e-9);
        assert!((s1.members[0].values[2] - 2.46).abs() < 1e-9);
        assert!((s1.members[1].values[0] - 2.56).abs() < 1e-9);
    }

    #[test]
    fn missing_judged_key_keeps_other_every_members_readable_and_establishes_unit() {
        let spec = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
    },
    no_activity = "biased at DC",
    no_steering = "a follower",
    tests = {
        "miss": test(
            measures = [m := monte_carlo(bench().gain, samples = 3)],
            expect = [
                at_most(worst(3 * sigma(m.linearity)), q("1 1"), label = "lin"),
            ],
        ),
    },
)
"#;
        let extracted_bytes = extracted(vec![
            ("miss/0/m/0", probe_result(2.0, 1.0, &[0.0, 0.10, -0.08])),
            ("miss/0/m/1", probe_result(2.0, 1.0, &[0.0, 0.12, 0.00])),
            ("miss/0/m/2", probe_result(2.0, 1.0, &[0.0, 0.14, 0.08])),
        ]);
        let mut check = evaluated_check(spec, "miss", extracted_bytes);
        // Point the report's judged key at a missing member ("99") while
        // keeping readable members "0", "1", "2" in `every.members`.
        let meas = &mut check.reports[0].measurements[0];
        let every = meas.every.as_option_mut().unwrap();
        every.key = "99".into();
        every
            .members
            .push(measurement_rust_proto::ledare::EveryMember {
                key: "99".into(),
                value: 0.9,
                estimate: Some(0.8),
                ..Default::default()
            });
        let view = crate::testing::made_of(spec, Some(check), None).expect("view");
        let res = results(&view, false);
        let smp = res
            .samples
            .iter()
            .find(|s| s.test == "miss" && s.label == "lin")
            .unwrap();
        assert!(smp.values.is_empty());
        assert_eq!(smp.error, "");
        assert!(smp.note.contains("[99]"), "{}", smp.note);
        assert_eq!(smp.unit, "1");
        assert_eq!(smp.axis, "spread");
        assert_eq!(smp.members.len(), 4);
        assert_eq!(smp.members[0].values, [0.0, 0.0, 0.0]);
        assert_eq!(smp.members[1].values, [0.10, 0.12, 0.14]);
        assert_eq!(smp.members[2].values, [-0.08, 0.0, 0.08]);
        assert!(smp.members[3].values.is_empty());
        assert!(
            smp.members[3].note.contains("[99]"),
            "{}",
            smp.members[3].note
        );
    }

    #[test]
    fn derived_monte_carlo_statistic_keeps_its_histogram_samples() {
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    "        \"derived_mc\": test(\n            conditions = corners(\"tt\"),\n            measures = [m := monte_carlo(bench().gain, samples = 3)],\n            derived = [\n                spread := 3 * sigma(m.gain),\n                alias := spread,\n            ],\n            expect = [at_most(alias, q(\"10 V/V\"), label = \"gain_spread\")],\n        ),\n        \"area\": test(",
                )
                .into_boxed_str(),
        );
        let extracted_bytes = extracted(vec![
            ("derived_mc/0/m/0", probe_result(2.0, 1.0, &[0.1])),
            ("derived_mc/0/m/1", probe_result(2.2, 1.0, &[0.2])),
            ("derived_mc/0/m/2", probe_result(2.4, 1.0, &[0.3])),
        ]);
        let found = evaluated_check(spec, "derived_mc", extracted_bytes);
        let view = crate::testing::made_of(spec, Some(found), None).expect("view");
        let res = results(&view, false);
        let smp = res
            .samples
            .iter()
            .find(|s| s.test == "derived_mc" && s.label == "gain_spread")
            .expect("samples present for derived MC statistic");
        assert_eq!(smp.values, [2.0, 2.2, 2.4]);
        assert_eq!(smp.unit, "V/V");
        assert_eq!(smp.axis, "spread");
        assert_eq!(smp.statistic, "3 * sigma(m.gain)");
    }

    #[test]
    fn derived_values_inside_and_around_statistics_match_inline_histograms() {
        // Exercises derived values both around a statistic (`spread := sigma(...)`
        // read as `3 * spread`, `mu := mean(...)` read as `abs(mu)`, derived
        // factor `scale * spread`) and inside a statistic argument
        // (`scale := condition().supply_scale` read inside `3 * sigma(m.gain * scale)`,
        // chained `doubled := scale * 2`, and a collection reduction `peak :=
        // greatest(nom.linearity)` read inside `each(3 * sigma(m.linearity - peak))`),
        // across two supply scales to verify fresh per-condition evaluation.
        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    concat!(
                        "        \"derived_expr_mc\": test(\n",
                        "            conditions = corners(\"tt\") * supplies(0.9, 1.1),\n",
                        "            measures = [\n",
                        "                m := monte_carlo(bench().gain, samples = 3),\n",
                        "                nom := bench().gain,\n",
                        "            ],\n",
                        "            derived = [\n",
                        "                spread := sigma(m.gain),\n",
                        "                mu := mean(m.gain),\n",
                        "                scale := condition().supply_scale,\n",
                        "                doubled := scale * 2,\n",
                        "                scaled_spread := sigma(m.gain * doubled),\n",
                        "                peak := greatest(nom.linearity),\n",
                        "            ],\n",
                        "            expect = [\n",
                        "                at_most(3 * spread, q(\"10 V/V\"), label = \"scaled_outside\"),\n",
                        "                at_most(scale * spread, q(\"10 V/V\"), label = \"derived_factor\"),\n",
                        "                at_most(abs(mu), q(\"10 V/V\"), label = \"abs_mean\"),\n",
                        "                at_most(3 * sigma(m.gain * scale), q(\"10 V/V\"), label = \"derived_inside\"),\n",
                        "                at_most(3 * scaled_spread, q(\"20 V/V\"), label = \"both_chained\"),\n",
                        "                at_most(each(3 * sigma(m.linearity - peak)), q(\"10 1\"), label = \"lin_{}\"),\n",
                        "            ],\n",
                        "        ),\n",
                        "        \"area\": test(",
                    ),
                )
                .into_boxed_str(),
        );
        let extracted_bytes = extracted(vec![
            ("derived_expr_mc/0/m/0", probe_result(2.0, 1.0, &[0.5, 0.7])),
            ("derived_expr_mc/0/m/1", probe_result(2.2, 1.0, &[0.6, 0.8])),
            ("derived_expr_mc/0/m/2", probe_result(2.4, 1.0, &[0.7, 0.9])),
            (
                "derived_expr_mc/0/nom/0",
                probe_result(2.0, 1.0, &[0.1, 0.4]),
            ),
            ("derived_expr_mc/1/m/0", probe_result(2.0, 1.0, &[0.5, 0.7])),
            ("derived_expr_mc/1/m/1", probe_result(2.2, 1.0, &[0.6, 0.8])),
            ("derived_expr_mc/1/m/2", probe_result(2.4, 1.0, &[0.7, 0.9])),
            (
                "derived_expr_mc/1/nom/0",
                probe_result(2.0, 1.0, &[0.2, 0.5]),
            ),
        ]);
        let found = evaluated_check(spec, "derived_expr_mc", extracted_bytes);
        let view = crate::testing::made_of(spec, Some(found), None).expect("view");
        let res = results(&view, false);

        let sample_at = |label: &str, cond: u32| -> &crate::proto::Samples {
            res.samples
                .iter()
                .find(|s| s.test == "derived_expr_mc" && s.label == label && s.condition == cond)
                .unwrap_or_else(|| panic!("missing samples for {label}@{cond}"))
        };
        let assert_close = |actual: &[f64], expected: &[f64]| {
            assert_eq!(actual.len(), expected.len());
            for (a, e) in actual.iter().zip(expected) {
                assert!(
                    (a - e).abs() < 1e-12,
                    "actual={actual:?} expected={expected:?}"
                );
            }
        };

        // 1. `spread := sigma(m.gain)` read as `3 * spread`.
        for cond in 0..2 {
            let s = sample_at("scaled_outside", cond);
            assert_eq!(s.error, "");
            assert_eq!(s.note, "");
            assert_close(&s.values, &[2.0, 2.2, 2.4]);
            assert_eq!(s.unit, "V/V");
            assert_eq!(s.axis, "spread");
        }
        // 2. Derived numeric factor `scale * spread` sets `axis = "spread"`.
        for cond in 0..2 {
            let s = sample_at("derived_factor", cond);
            assert_eq!(s.error, "");
            assert_eq!(s.note, "");
            assert_close(&s.values, &[2.0, 2.2, 2.4]);
            assert_eq!(s.axis, "spread");
        }
        // 3. `mu := mean(m.gain)` read as `abs(mu)` sets `axis = "abs"`.
        let abs_m = sample_at("abs_mean", 0);
        assert_eq!(abs_m.error, "");
        assert_eq!(abs_m.note, "");
        assert_close(&abs_m.values, &[2.0, 2.2, 2.4]);
        assert_eq!(abs_m.axis, "abs");

        // 4. `scale := condition().supply_scale` read inside `3 * sigma(m.gain * scale)`.
        let inside_0 = sample_at("derived_inside", 0);
        assert_eq!(inside_0.error, "");
        assert_eq!(inside_0.note, "");
        assert_close(&inside_0.values, &[1.8, 1.98, 2.16]);
        assert_eq!(inside_0.unit, "V/V");
        assert_eq!(inside_0.axis, "spread");
        let inside_1 = sample_at("derived_inside", 1);
        assert_eq!(inside_1.error, "");
        assert_eq!(inside_1.note, "");
        assert_close(&inside_1.values, &[2.2, 2.42, 2.64]);
        assert_eq!(inside_1.axis, "spread");

        // 5. Chained derived inside AND outside (`3 * scaled_spread` with `doubled := scale * 2`).
        let both_0 = sample_at("both_chained", 0);
        assert_eq!(both_0.error, "");
        assert_eq!(both_0.note, "");
        assert_close(&both_0.values, &[3.6, 3.96, 4.32]);
        assert_eq!(both_0.axis, "spread");
        let both_1 = sample_at("both_chained", 1);
        assert_eq!(both_1.error, "");
        assert_eq!(both_1.note, "");
        assert_close(&both_1.values, &[4.4, 4.84, 5.28]);
        assert_eq!(both_1.axis, "spread");

        // 6. Collection-reduction derived value (`peak := greatest(nom.linearity)`)
        //    read inside `each(3 * sigma(m.linearity - peak))`: peak is 0.4 at cond 0, 0.5 at cond 1.
        let lin0_c0 = sample_at("lin_0", 0);
        assert_eq!(lin0_c0.error, "");
        assert_eq!(lin0_c0.note, "");
        assert_close(&lin0_c0.values, &[0.1, 0.2, 0.3]);
        assert_eq!(lin0_c0.axis, "spread");
        let lin1_c1 = sample_at("lin_1", 1);
        assert_eq!(lin1_c1.error, "");
        assert_eq!(lin1_c1.note, "");
        assert_close(&lin1_c1.values, &[0.2, 0.3, 0.4]);
        assert_eq!(lin1_c1.axis, "spread");
    }

    #[test]
    fn derived_gradient_term_around_and_inside_monte_carlo_matches_inline_histogram() {
        // Both placements of a derived gradient sensitivity term alongside a
        // Monte Carlo mean must keep the histogram and match inline/runner
        // semantics:
        // 1. Outside `mean`: `abs(mu + gradient_offset)` and
        //    `abs(gradient_offset + mu)` select the Monte Carlo statistic
        //    (never the gradient sensitivity) and match inline
        //    `abs(mean(m.gain) + abs(threshold_sensitivity(cases.gain)) * ...)`.
        // 2. Inside `mean`'s argument: `abs(mean(m.gain + gradient_offset))`
        //    evaluates `gradient_offset` through the runner's `Evaluation::derived`
        //    with the runner's own gradient sensitivity semantics, producing
        //    all shifted samples with no evaluation note.
        use buffa::{DecodeOptions, MessageField};
        use spec_fixtures::load::{Block, Text, loaded};
        use spec_report_rust_proto::ledare::{
            ExpectationSummary, SpecReport, spec_report::Netlist,
        };
        use spec_runner::evaluation::Evaluation;
        use spec_runner::figures::{ExpectedResults, Extracted};

        let spec: &'static str = Box::leak(
            crate::testing::SPEC
                .replace(
                    "        \"area\": test(",
                    concat!(
                        "        \"mc_and_grad\": test(\n",
                        "            conditions = corners(\"tt\"),\n",
                        "            measures = [\n",
                        "                m := monte_carlo(bench().gain, samples = 3),\n",
                        "                cases := gradients(bench().gain),\n",
                        "            ],\n",
                        "            derived = [\n",
                        "                gradient_offset := abs(threshold_sensitivity(cases.gain)) * process().threshold_gradient,\n",
                        "                mu := mean(m.gain),\n",
                        "            ],\n",
                        "            expect = [\n",
                        "                at_most(abs(mean(m.gain) + abs(threshold_sensitivity(cases.gain)) * process().threshold_gradient), q(\"50 V/V\"), label = \"inline_out\"),\n",
                        "                at_most(abs(abs(threshold_sensitivity(cases.gain)) * process().threshold_gradient + mean(m.gain)), q(\"50 V/V\"), label = \"inline_rev\"),\n",
                        "                at_most(abs(mu + gradient_offset), q(\"50 V/V\"), label = \"derived_out\"),\n",
                        "                at_most(abs(gradient_offset + mu), q(\"50 V/V\"), label = \"derived_rev\"),\n",
                        "                at_most(abs(mean(m.gain + gradient_offset)), q(\"50 V/V\"), label = \"derived_in\"),\n",
                        "            ],\n",
                        "        ),\n",
                        "        \"area\": test(",
                    ),
                )
                .into_boxed_str(),
        );
        // Build 3 Monte Carlo samples + 16 gradient cases where `gain` varies
        // linearly with the x threshold gradient (slope 2.0 (V/V)/(V/m)) so
        // `abs(threshold_sensitivity(cases.gain)) * 10 V/m = 20 V/V` (exact,
        // non-zero shift easy to verify).
        let pdk = crate::testing::pdk();
        let nom_cond = spec_fixtures::conditions::Condition::default();
        let grad_cases = spec_fixtures::conditions::gradients(&nom_cond);
        assert_eq!(grad_cases.len(), 16);
        let mut entries: Vec<(String, Outcome)> = vec![
            ("mc_and_grad/0/m/0".into(), probe_result(2.0, 1.0, &[0.1])),
            ("mc_and_grad/0/m/1".into(), probe_result(2.2, 1.0, &[0.2])),
            ("mc_and_grad/0/m/2".into(), probe_result(2.4, 1.0, &[0.3])),
        ];
        for (i, case) in grad_cases.iter().enumerate() {
            let g = case.gradient.as_ref().expect("gradient case");
            let g_val = if g.parameter == "threshold" && g.polarity == "nmos" && g.dx == 1.0 {
                5.0 + 2.0 * g.size
            } else {
                5.0
            };
            entries.push((
                format!("mc_and_grad/0/cases/{i}"),
                probe_result(g_val, 1.0, &[0.1]),
            ));
        }
        let extracted_bytes = extracted(
            entries
                .iter()
                .map(|(id, o)| (id.as_str(), o.clone()))
                .collect(),
        );
        // Evaluate with a BlockUnderTest carrying `threshold_gradient = 10 V/m`,
        // matching a post-layout check.
        let descriptors = crate::testing::descriptors();
        let pool = std::sync::Arc::new(
            buffa_descriptor::DescriptorPool::new(descriptors.clone()).expect("pool"),
        );
        let parameters = crate::testing::message(
            &pool,
            crate::testing::PARAMETERS,
            vec![("bias_current", crate::testing::quantity(&pool, 20.0, "uA"))],
        );
        let requirements = crate::testing::message(
            &pool,
            crate::testing::REQUIREMENTS,
            vec![
                ("load", crate::testing::quantity(&pool, 1e-12, "F")),
                ("min_gain", crate::testing::quantity(&pool, 30.0, "dB")),
                (
                    "high_per_supply",
                    buffa_descriptor::reflect::Value::F64(0.9),
                ),
            ],
        );
        let circuit = crate::testing::circuit();
        let block = spec_fixtures::BlockUnderTest {
            pdk: MessageField::some(pdk.clone()),
            dut: MessageField::some(spec_fixtures::compile::Fixture {
                testbench: MessageField::some(circuit.clone()),
                ..Default::default()
            }),
            parameters,
            requirements,
            schematic: MessageField::some(circuit),
            threshold_gradient: MessageField::some(crate::testing::q(10.0, "V/m")),
            ..Default::default()
        };
        let loaded = loaded(
            Text {
                path: "test.bench",
                text: crate::testing::BENCH,
            },
            Text {
                path: "test.spec",
                text: spec,
            },
            Block {
                block: block.clone(),
                descriptors: descriptors.clone(),
                parameters_type: crate::testing::PARAMETERS.to_string(),
                requirements_type: crate::testing::REQUIREMENTS.to_string(),
                types: vec![crate::testing::probe(&descriptors)],
            },
        )
        .expect("loaded");
        let responses: spec_fixtures::protocol::Responses = DecodeOptions::new()
            .decode_from_slice(&extracted_bytes)
            .expect("responses");
        let expected = ExpectedResults::from_loaded(&loaded);
        let extracted_map =
            Extracted::new(loaded.pool.clone(), &expected, &responses).expect("extracted");
        let eval = Evaluation {
            spec_file: &loaded.spec_file,
            formulas: &loaded.spec_formulas,
            messages: &loaded.messages,
            block: &loaded.block,
            extracted: &extracted_map,
            typed: &spec_runner::evaluation::UNTYPED,
        };
        let spec_test = loaded
            .spec
            .tests
            .iter()
            .find(|t| t.name == "mc_and_grad")
            .expect("mc_and_grad");
        let vdd = nom_cond.vdd(&pdk).expect("vdd");
        let rec = eval.test(spec_test, 0, &nom_cond, vdd);
        assert!(rec.errors.is_empty(), "{:?}", rec.errors);
        let runner_in_estimate = rec
            .measurements
            .iter()
            .find(|m| m.label == "derived_in")
            .and_then(|m| m.sampled.as_option())
            .expect("derived_in sampled")
            .estimate;
        let mut report = SpecReport {
            netlist: buffa::EnumValue::from(Netlist::EXTRACTED),
            module: "amp_0".into(),
            ..Default::default()
        };
        for m in &rec.measurements {
            report.expectations.push(ExpectationSummary {
                test: "test_mc_and_grad".into(),
                label: m.label.clone(),
                passed: m.passed,
                evaluations: 1,
                failures: i32::from(!m.passed),
                worst: MessageField::some(m.clone()),
                ..Default::default()
            });
        }
        report.measurements = rec.measurements;
        let check = crate::results::Check {
            reports: vec![report],
            extracted: extracted_bytes,
            pool: None,
            figures: Vec::new(),
            block_under_test: Some(block),
        };
        let view = crate::testing::made_of(spec, None, Some(check)).expect("view");
        let res = results(&view, true);
        let sample_of = |label: &str| -> &crate::proto::Samples {
            res.samples
                .iter()
                .find(|s| s.test == "mc_and_grad" && s.label == label)
                .unwrap_or_else(|| panic!("missing samples for {label}"))
        };
        let inline_out = sample_of("inline_out");
        let inline_rev = sample_of("inline_rev");
        let derived_out = sample_of("derived_out");
        let derived_rev = sample_of("derived_rev");
        let derived_in = sample_of("derived_in");

        for s in [inline_out, inline_rev, derived_out, derived_rev, derived_in] {
            assert_eq!(s.error, "", "{s:?}");
            assert_eq!(s.note, "", "{s:?}");
            assert_eq!(s.unit, "V/V");
        }
        // Outside `mean`: derived forms match inline forms sample-for-sample.
        for s in [inline_rev, derived_out, derived_rev] {
            assert_eq!(s.values, inline_out.values);
            assert_eq!(s.mean, inline_out.mean);
            assert_eq!(s.sigma, inline_out.sigma);
            assert_eq!(s.axis, "");
        }
        assert_eq!(inline_out.values, [2.0, 2.2, 2.4]);
        // Inside `mean`: every sample is shifted by `gradient_offset` (20 V/V),
        // matching the runner's own mean estimate, with `axis = "abs"`.
        assert_eq!(derived_in.axis, "abs");
        assert!((derived_in.mean - runner_in_estimate).abs() < 1e-12);
        for (actual, expected_val) in derived_in.values.iter().zip([22.0, 22.2, 22.4]) {
            assert!(
                (actual - expected_val).abs() < 1e-9,
                "{actual} vs {expected_val}"
            );
        }
    }
}

/// The limit of a line that its check holds nothing of: its expectation's
/// own, where it is one at every condition (`stated_limit`), written as a
/// measured line's, and in the unit of its line in the other check.
mod stated {
    use buffa::MessageField;
    use measurement_rust_proto::ledare::{Limit, limit};
    use spec_report_rust_proto::ledare::ExpectationSummary;

    use crate::proto;
    use crate::results::{limit_text, stated_limit};
    use crate::testing::{Netlist, check, check_leaving_nominal, made_with, measured};

    fn evaluated(value: proto::evaluated::Value) -> proto::Evaluated {
        proto::Evaluated {
            value: Some(value),
            ..Default::default()
        }
    }

    /// A bound of `role`, `value` in `unit` at every condition.
    fn fixed(role: &str, value: f64, unit: &str) -> proto::Limit {
        proto::Limit {
            role: role.to_string(),
            evaluated: MessageField::some(evaluated(proto::evaluated::Value::Fixed(Box::new(
                proto::Figure {
                    value,
                    unit: unit.to_string(),
                    ..Default::default()
                },
            )))),
            ..Default::default()
        }
    }

    fn expectation(kind: &str, limits: Vec<proto::Limit>) -> proto::Expectation {
        proto::Expectation {
            label: "x".to_string(),
            kind: kind.to_string(),
            limits,
            ..Default::default()
        }
    }

    /// `e`'s stated limit as a measured line writes it, in `unit`.
    fn written(e: &proto::Expectation, unit: &str) -> Option<String> {
        stated_limit(e).map(|(limit, from)| limit_text(&limit, &from, unit))
    }

    #[test]
    fn a_limit_that_is_one_at_every_condition_is_bounded_as_the_runner_bounds_it() {
        let at_most = expectation("at_most", vec![fixed("limit", 38.25, "um^2")]);
        let (found, unit) = stated_limit(&at_most).expect("a limit");
        assert_eq!(
            found,
            Limit {
                kind: Some(limit::Kind::AtMost(38.25)),
                ..Default::default()
            }
        );
        assert_eq!(unit, "um^2");
        assert_eq!(written(&at_most, "um^2").as_deref(), Some("≤ 38.25 um^2"));
        let at_least = expectation("at_least", vec![fixed("limit", 40.0, "dB")]);
        assert_eq!(written(&at_least, "dB").as_deref(), Some("≥ 40 dB"));
        // A range in its lower bound's unit, its upper converted into it.
        let between = expectation(
            "between",
            vec![fixed("low", 0.5, "V"), fixed("high", 0.9, "V")],
        );
        assert_eq!(written(&between, "V").as_deref(), Some("0.5 V to 0.9 V"));
        let between = expectation(
            "between",
            vec![fixed("low", 0.5, "V"), fixed("high", 900.0, "mV")],
        );
        assert_eq!(written(&between, "V").as_deref(), Some("0.5 V to 0.9 V"));
        // A tolerance in a unit of its target's differences, K of degC, and
        // a factor in dB about a level.
        let within = expectation(
            "within",
            vec![fixed("target", 27.0, "degC"), fixed("absolute", 3.0, "K")],
        );
        assert_eq!(written(&within, "degC").as_deref(), Some("24 °C to 30 °C"));
        let within = expectation(
            "within",
            vec![fixed("target", 10.0, "dBm"), fixed("factor", 2.0, "dB")],
        );
        assert_eq!(written(&within, "dBm").as_deref(), Some("8 dBm to 12 dBm"));
        let within = expectation(
            "within",
            vec![fixed("target", 900.0, "mV"), fixed("absolute", 10.0, "mV")],
        );
        assert_eq!(written(&within, "mV").as_deref(), Some("890 mV to 910 mV"));
        let within = expectation(
            "within",
            vec![fixed("target", 0.9, "V"), fixed("absolute", 10.0, "mV")],
        );
        assert_eq!(written(&within, "V").as_deref(), Some("0.89 V to 0.91 V"));
        // A fraction of the target's size either side of it, a number's
        // unit "1", as the runner's; of a fraction in %, its number.
        let relative = expectation(
            "within",
            vec![fixed("target", -2.0, "uA"), fixed("relative", 0.1, "")],
        );
        assert_eq!(
            written(&relative, "uA").as_deref(),
            Some("-2.2 uA to -1.8 uA")
        );
        let relative = expectation(
            "within",
            vec![fixed("target", 4.0, "V"), fixed("relative", 25.0, "%")],
        );
        assert_eq!(written(&relative, "V").as_deref(), Some("3 V to 5 V"));
        // A factor's band, over and times its target.
        let factor = expectation(
            "within",
            vec![fixed("target", 100.0, "V/V"), fixed("factor", 1.25, "")],
        );
        assert_eq!(
            written(&factor, "V/V").as_deref(),
            Some("80 V/V to 125 V/V")
        );
        let number = expectation("at_least", vec![fixed("limit", 2.0, "")]);
        assert_eq!(
            stated_limit(&number).map(|(_, unit)| unit).as_deref(),
            Some("1")
        );
        // A limit that holds a guideline is its own bound, which `holds`
        // only names, as the runner records it (recording.rs, `made`).
        let mut holds = expectation("at_most", vec![fixed("limit", 0.1, "V/V")]);
        holds.holds = "RESISTOR_SIZE".to_string();
        assert_eq!(written(&holds, "V/V").as_deref(), Some("≤ 0.1 V/V"));
        let mut holds = expectation(
            "within",
            vec![fixed("target", 0.9, "V"), fixed("absolute", 0.01, "V")],
        );
        holds.holds = "SUPPLY_WIRING".to_string();
        assert_eq!(written(&holds, "V").as_deref(), Some("0.89 V to 0.91 V"));
    }

    /// Of each shape, what the runner refuses (recording.rs, limits.rs):
    /// the view states none of it.
    #[test]
    fn a_limit_that_the_runner_refuses_is_none() {
        // A range's bounds of two kinds.
        let between = expectation(
            "between",
            vec![fixed("low", 1.0, "V/V"), fixed("high", 40.0, "dB")],
        );
        assert_eq!(stated_limit(&between), None);
        // An empty range.
        let empty = expectation(
            "between",
            vec![fixed("low", 0.9, "V"), fixed("high", 0.5, "V")],
        );
        assert_eq!(stated_limit(&empty), None);
        // A band that its target doesn't take, or a tolerance of another
        // kind than the band takes about it: a ratio about a level, which
        // only a logarithm would take into dB.
        let level = expectation(
            "within",
            vec![fixed("target", 10.0, "dBm"), fixed("absolute", 2.0, "dB")],
        );
        assert_eq!(stated_limit(&level), None);
        let level = expectation(
            "within",
            vec![fixed("target", 10.0, "dBm"), fixed("factor", 2.0, "V/V")],
        );
        assert_eq!(stated_limit(&level), None);
        let level = expectation(
            "within",
            vec![fixed("target", 40.0, "dB"), fixed("factor", 1.0, "V/V")],
        );
        assert_eq!(stated_limit(&level), None);
        // A negative tolerance or fraction, and a factor under 1, which the
        // runner refuses before it forms the band.
        let negative = expectation(
            "within",
            vec![fixed("target", 1.0, "V"), fixed("absolute", -0.1, "V")],
        );
        assert_eq!(stated_limit(&negative), None);
        let negative = expectation(
            "within",
            vec![fixed("target", 4.0, "V"), fixed("relative", -0.25, "")],
        );
        assert_eq!(stated_limit(&negative), None);
        let small = expectation(
            "within",
            vec![fixed("target", 4.0, "V/V"), fixed("factor", 0.9, "")],
        );
        assert_eq!(stated_limit(&small), None);
        // A bound that isn't finite.
        let infinite = expectation("at_least", vec![fixed("limit", f64::INFINITY, "dB")]);
        assert_eq!(stated_limit(&infinite), None);
        // A guideline held by a lower bound, which recording refuses.
        let mut holds = expectation("at_least", vec![fixed("limit", 0.1, "V/V")]);
        holds.holds = "RESISTOR_SIZE".to_string();
        assert_eq!(stated_limit(&holds), None);
    }

    #[test]
    fn a_limit_that_is_no_one_figure_is_none() {
        // A functional check, of no bound.
        assert_eq!(stated_limit(&expectation("is_true", Vec::new())), None);
        // A bound that varies with the condition.
        let by_condition = expectation(
            "at_least",
            vec![proto::Limit {
                role: "limit".to_string(),
                evaluated: MessageField::some(evaluated(proto::evaluated::Value::Range(Box::new(
                    proto::Range {
                        low: MessageField::some(proto::Figure {
                            value: 0.8,
                            unit: "V".to_string(),
                            ..Default::default()
                        }),
                        high: MessageField::some(proto::Figure {
                            value: 1.0,
                            unit: "V".to_string(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                )))),
                ..Default::default()
            }],
        );
        assert_eq!(stated_limit(&by_condition), None);
        // Each key's own, read across a collection after simulation, or a
        // bound that reads the layout.
        let each = expectation(
            "at_least",
            vec![proto::Limit {
                role: "limit".to_string(),
                written: "each(point.weights)".to_string(),
                evaluated: MessageField::some(evaluated(proto::evaluated::Value::Unavailable(
                    "each key's own, read across the measured collection".to_string(),
                ))),
                ..Default::default()
            }],
        );
        assert_eq!(stated_limit(&each), None);
        // One bound of two unknown.
        let half = expectation("between", vec![fixed("low", 0.5, "V")]);
        assert_eq!(stated_limit(&half), None);
        // A relative tolerance about a quantity whose 0 is none, as the
        // runner refuses it.
        let level = expectation(
            "within",
            vec![fixed("target", 20.0, "dB"), fixed("relative", 0.1, "")],
        );
        assert_eq!(stated_limit(&level), None);
    }

    /// A check after layout's measurement of `nominal/level`, 1.2 V against
    /// 0.89 V to 0.91 V, beside `response/gain`'s.
    fn check_measuring_level() -> crate::results::Check {
        let mut found = check(Netlist::EXTRACTED, "amp_0_extracted", [33.5, 29.0, 32.0]);
        let mut level = measured("nominal", "level", "tt", 27.0, 1.2, 0.0);
        level.unit = "V".to_string();
        level.limit = MessageField::some(Limit {
            kind: Some(limit::Kind::Between(Box::new(
                measurement_rust_proto::ledare::Range {
                    low: 0.89,
                    high: 0.91,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        level.passed = false;
        level.margin = 0.91 - 1.2;
        level.relative_margin = level.margin / 0.01;
        level.no_relative_margin = false;
        let report = &mut found.reports[0];
        report.expectations.push(ExpectationSummary {
            test: "test_nominal".to_string(),
            label: "level".to_string(),
            passed: false,
            evaluations: 1,
            failures: 1,
            worst: MessageField::some(level.clone()),
            ..Default::default()
        });
        report.measurements.push(level);
        found
    }

    fn line<'a>(results: &'a proto::Results, test: &str, label: &str) -> &'a proto::Line {
        results
            .lines
            .iter()
            .find(|l| l.test == test && l.label == label)
            .unwrap_or_else(|| panic!("no {test}/{label}"))
    }

    /// A line that the check before layout leaves to the check after it
    /// takes its spec's limit, in the unit of its own largest bound on a
    /// page before layout alone, and in its measured line's unit after
    /// layout beside one, which keeps its own; a test that the report holds
    /// an error of keeps none.
    #[test]
    fn a_line_left_to_layout_takes_its_spec_limit() {
        let alone = made_with(Some(check_leaving_nominal()), None);
        let before = alone.schematic.as_option().expect("before layout");
        let level = line(before, "nominal", "level");
        assert!(!level.checked);
        assert_eq!(level.limit, "890 mV to 910 mV");
        assert_eq!(level.unit, "mV");
        assert_eq!(level.worst, -1);
        assert!(level.cells.iter().all(|c| !c.measured));
        // `response` has an error at a condition: its unmeasured line
        // `high` keeps none.
        assert_eq!(line(before, "response", "high").limit, "");
        // Its measured line keeps the report's.
        assert_eq!(line(before, "response", "gain").limit, "≥ 30 dB");

        let beside = made_with(Some(check_leaving_nominal()), Some(check_measuring_level()));
        let after = beside.extracted.as_option().expect("after layout");
        let measured = line(after, "nominal", "level");
        assert_eq!(measured.unit, "V");
        assert_eq!(measured.limit, "0.89 V to 0.91 V");
        let before = beside.schematic.as_option().expect("before layout");
        let level = line(before, "nominal", "level");
        assert_eq!(level.limit, "0.89 V to 0.91 V");
        assert_eq!(level.unit, "V");
        assert_eq!(level.difference_unit, "V");
        assert_eq!(
            (level.stated_low, level.stated_high),
            (Some(0.89), Some(0.91))
        );
        assert!(!level.checked);
    }

    /// A line of `t/x`, of the stated limit `limit` from `low` in `unit`
    /// and no measurement, or measured in `unit`.
    fn bare(limit: &str, unit: &str, low: Option<f64>, measured: bool) -> proto::Line {
        proto::Line {
            test: "t".to_string(),
            label: "x".to_string(),
            expectation: "x".to_string(),
            limit: limit.to_string(),
            unit: unit.to_string(),
            difference_unit: unit.to_string(),
            checked: measured,
            stated_low: low,
            cells: vec![proto::Cell {
                measured,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// Beside a measured line in another unit, a stated limit takes that
    /// unit only where every bound converts to it, finite: -1 mW and 0 mW
    /// are no finite level in dBm, though 2 mW converts, and keep their own.
    #[test]
    fn a_stated_limit_takes_the_other_check_s_unit_where_each_bound_converts() {
        let aligned = |bound: f64| {
            let tests = vec![proto::Test {
                name: "t".to_string(),
                expectations: vec![expectation("at_least", vec![fixed("limit", bound, "mW")])],
                ..Default::default()
            }];
            let own = limit_text(&expectations::limits::at_least(bound), "mW", "mW");
            let mut before = proto::Results {
                lines: vec![bare(&own, "mW", Some(bound), false)],
                ..Default::default()
            };
            let mut after = proto::Results {
                lines: vec![bare("≥ 0 dBm", "dBm", None, true)],
                ..Default::default()
            };
            crate::results::align_stated(&tests, &mut before, &mut after);
            before.lines.remove(0)
        };
        for bound in [-1.0, 0.0] {
            let line = aligned(bound);
            assert_eq!(line.unit, "mW", "{bound}");
            assert_eq!(line.limit, format!("≥ {bound} mW"), "{bound}");
            assert_eq!(line.stated_low, Some(bound), "{bound}");
        }
        let line = aligned(2.0);
        assert_eq!(line.unit, "dBm");
        assert_eq!(line.limit, "≥ 3.01 dBm");
        assert!((line.stated_low.expect("a bound") - 3.0103).abs() < 1e-4);
        assert_eq!(line.difference_unit, "dB");
    }
}

/// A line's limit stated before its measurement reads exactly as the same
/// line's once measured, for the same spec, requirements and conditions,
/// in each of the view's outputs: the line, the page's data, the static
/// page and the summary; and a limit that the view can't know so states
/// none.
mod stated_alike {
    use buffa::{EnumValue, MessageField};
    use expectations::recording::{Band, Expectation as Recording, Made, Refusal};
    use expectations::values::Given;
    use holds_rust_proto::ledare::Holds;
    use measurement_rust_proto::ledare::Measurement;
    use spec_report_rust_proto::ledare::ExpectationSummary;

    use crate::proto::{self, BenchView};
    use crate::results::stated_limit;
    use crate::testing::{Netlist, SPEC, check, made_of, measured, q};

    /// The tests' spec with a test of each limit's shape, in units that the
    /// page writes otherwise than the spec does (`display::unit`), and a
    /// test whose bound varies with the condition, in mV and in V.
    fn spec() -> &'static str {
        let tests = r#"        "shapes": test(
            measures = [open := bench().open_gain],
            expect = [
                at_least(amplitude_db(open.gain), q("40 dB"), label = "db"),
                at_most(open.high * q("1 nV/Hz^(1/2)") / q("1 V"), q("5 nV/Hz^(1/2)"), label = "noise"),
                at_most(open.high * q("1 uV/(%/mm)") / q("1 V"), q("8 uV/(%/mm)"), label = "drift"),
                at_most(open.high * q("1 %/um") / q("1 V"), q("3 %/um"), label = "slope"),
                between(open.high * q("1 deg") / q("1 V"), q("45 deg"), q("90 deg"), label = "phase"),
                between(open.duty, q("40 %"), q("60 %"), label = "duty"),
                within(open.high, q("900 mV"), absolute = q("10 mV"), label = "centre"),
                within(amplitude_db(open.gain), q("20 dB"), factor = q("1 dB"), label = "gain_db"),
                within(open.gain, q("2 V/V"), relative = 0.1, label = "ratio"),
                at_most(open.high, q("900 mV"), label = "drop", holds = "SUPPLY_WIRING"),
                between(open.high, q("800 mV"), q("950 mV"), label = "band", holds = "SUPPLY_WIRING"),
                within(open.high, q("900 mV"), absolute = q("10 mV"), label = "near", holds = "SUPPLY_WIRING"),
                within(open.high, q("900 mV"), relative = 0.05, label = "rel", holds = "SUPPLY_WIRING"),
            ],
        ),
        "swept": test(
            conditions = sweep("target", q("500 mV"), q("1.2 V")),
            measures = [swept := bench().gain],
            expect = [
                at_least(swept.high, condition()["target"], label = "vout"),
                at_least(swept.high, min(condition()["target"], q("0.4 V")), label = "floor"),
            ],
        ),
"#;
        let anchor = "        \"area\": test(";
        assert!(SPEC.contains(anchor));
        Box::leak(
            SPEC.replace(anchor, &format!("{tests}{anchor}"))
                .into_boxed_str(),
        )
    }

    /// The runner's measurement of `label`, `value` in `unit`, under the
    /// limit that `made` makes, at the test's one condition, as recording.rs
    /// records it.
    fn recorded(
        label: &str,
        (value, unit): (f64, &str),
        holds: Holds,
        made: impl FnOnce(&Recording) -> Result<Made, Refusal>,
    ) -> Measurement {
        let expectation = Recording::new(
            label,
            false,
            vec![(String::new(), Given::Quantity(q(value, unit)))],
            EnumValue::from(holds),
        )
        .unwrap_or_else(|e| panic!("{label}: {e}"));
        let mut found = made(&expectation)
            .unwrap_or_else(|e| panic!("{label}: {e}"))
            .record()
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        let at = measured("shapes", label, "tt", 27.0, 0.0, 0.0);
        found.test = at.test;
        found.condition = at.condition;
        found
    }

    /// Each shape's measurement, as the runner records it of the spec's
    /// expectation.
    fn measurements() -> Vec<Measurement> {
        let none = Holds::HOLDS_UNSPECIFIED;
        let wiring = Holds::SUPPLY_WIRING;
        vec![
            recorded("db", (45.0, "dB"), none, |e| e.at_least(&q(40.0, "dB"))),
            recorded("noise", (4.0, "nV/Hz^(1/2)"), none, |e| {
                e.at_most(&q(5.0, "nV/Hz^(1/2)"))
            }),
            recorded("drift", (6.0, "uV/(%/mm)"), none, |e| {
                e.at_most(&q(8.0, "uV/(%/mm)"))
            }),
            recorded("slope", (2.0, "%/um"), none, |e| e.at_most(&q(3.0, "%/um"))),
            recorded("phase", (60.0, "deg"), none, |e| {
                e.between(&q(45.0, "deg"), &q(90.0, "deg"))
            }),
            recorded("duty", (50.0, "%"), none, |e| {
                e.between(&q(40.0, "%"), &q(60.0, "%"))
            }),
            recorded("centre", (905.0, "mV"), none, |e| {
                e.within(&q(900.0, "mV"), Band::Absolute, &q(10.0, "mV"))
            }),
            recorded("gain_db", (20.5, "dB"), none, |e| {
                e.within(&q(20.0, "dB"), Band::Factor, &q(1.0, "dB"))
            }),
            recorded("ratio", (2.05, "V/V"), none, |e| {
                e.within(&q(2.0, "V/V"), Band::Relative, &q(0.1, "1"))
            }),
            recorded("drop", (850.0, "mV"), wiring, |e| {
                e.at_most(&q(900.0, "mV"))
            }),
            recorded("band", (900.0, "mV"), wiring, |e| {
                e.between(&q(800.0, "mV"), &q(950.0, "mV"))
            }),
            recorded("near", (905.0, "mV"), wiring, |e| {
                e.within(&q(900.0, "mV"), Band::Absolute, &q(10.0, "mV"))
            }),
            recorded("rel", (910.0, "mV"), wiring, |e| {
                e.within(&q(900.0, "mV"), Band::Relative, &q(0.05, "1"))
            }),
        ]
    }

    const LABELS: [&str; 13] = [
        "db", "noise", "drift", "slope", "phase", "duty", "centre", "gain_db", "ratio", "drop",
        "band", "near", "rel",
    ];

    /// A check of `netlist` that measures the shapes where `measuring`
    /// says, else holds nothing of them, as one that left them out.
    fn check_of(netlist: Netlist, module: &str, measuring: bool) -> crate::results::Check {
        let mut found = check(netlist, module, [34.0, 31.0, 33.0]);
        if measuring {
            let report = &mut found.reports[0];
            for m in measurements() {
                report.expectations.push(ExpectationSummary {
                    test: m.test.clone(),
                    label: m.label.clone(),
                    passed: m.passed,
                    evaluations: 1,
                    failures: i32::from(!m.passed),
                    worst: MessageField::some(m.clone()),
                    ..Default::default()
                });
                report.measurements.push(m);
            }
        }
        found
    }

    fn view(
        schematic: crate::results::Check,
        extracted: Option<crate::results::Check>,
    ) -> BenchView {
        made_of(spec(), Some(schematic), extracted)
            .unwrap_or_else(|errors| panic!("the view: {}", errors.join("\n")))
    }

    fn line<'a>(results: &'a proto::Results, test: &str, label: &str) -> &'a proto::Line {
        results
            .lines
            .iter()
            .find(|l| l.test == test && l.label == label)
            .unwrap_or_else(|| panic!("no {test}/{label}"))
    }

    /// The JSON string that follows `key` from `at` in `text`, as written.
    fn string_after<'a>(text: &'a str, key: &str) -> &'a str {
        let start = text.find(key).expect(key) + key.len();
        let rest = &text[start..];
        assert!(rest.starts_with('"'), "{key}: {rest}");
        let end = rest[1..].find('"').expect("its end") + 1;
        &rest[1..end]
    }

    /// The page's data of each line `shapes/<label>` in `json`, each
    /// check's: its unit and its limit, `u` and `lim`.
    fn page_data<'a>(json: &'a str, test: &str, label: &str) -> Vec<(&'a str, &'a str)> {
        let prefix = format!("{{\"t\":\"{test}\",\"l\":\"{label}\",");
        json.match_indices(&prefix)
            .map(|(at, _)| {
                let rest = &json[at..];
                (string_after(rest, "\"u\":"), string_after(rest, "\"lim\":"))
            })
            .collect()
    }

    /// What the page and the summary say of `test/label`'s limit: the
    /// line's limit and unit, its page data's, the static page's Limit and
    /// Unit cells, and the summary's words.
    fn shown(view: &BenchView, test: &str, label: &str) -> Vec<String> {
        let results = view.schematic.as_option().expect("a check");
        let found = line(results, test, label);
        let mut json = String::new();
        crate::results_html::json(view, &mut json, false);
        let data = page_data(&json, test, label);
        assert_eq!(data.len(), 1, "{test}/{label}: {json}");
        let fallback = crate::live::fallback(view).into_string();
        let row = format!("<td class=\"line\">{label}</td><td>");
        let at = fallback
            .find(&row)
            .unwrap_or_else(|| panic!("{row}: {fallback}"))
            + row.len();
        let rest = &fallback[at..];
        let limit = &rest[..rest.find("</td>").expect("its end")];
        let unit_cell = "<td class=\"unit\">";
        let unit_at = rest.find(unit_cell).expect("its unit") + unit_cell.len();
        let unit = &rest[unit_at..unit_at + rest[unit_at..].find("</td>").expect("its end")];
        let summary = crate::summary::render(view);
        let words = format!("  {test}/{label}: ");
        let at = summary
            .find(&words)
            .unwrap_or_else(|| panic!("{words}: {summary}"))
            + words.len();
        let said = &summary[at..at + summary[at..].find(';').expect("its end")];
        vec![
            found.limit.clone(),
            found.unit.clone(),
            data[0].0.to_string(),
            data[0].1.to_string(),
            limit.to_string(),
            unit.to_string(),
            said.to_string(),
        ]
    }

    #[test]
    fn a_stated_limit_reads_as_the_measured_line_s() {
        let before = view(check_of(Netlist::SCHEMATIC, "amp_0", false), None);
        let after = view(check_of(Netlist::SCHEMATIC, "amp_0", true), None);
        for label in LABELS {
            let stated = shown(&before, "shapes", label);
            let measured = shown(&after, "shapes", label);
            assert!(
                !line(
                    after.schematic.as_option().expect("a check"),
                    "shapes",
                    label
                )
                .cells
                .iter()
                .all(|c| !c.measured),
                "{label} is measured"
            );
            assert!(!stated[0].is_empty(), "{label} states its limit");
            assert_eq!(stated, measured, "{label}");
        }
        // As a measured line writes them: a unit that the page writes
        // otherwise than the spec once, after the limit, in its own column.
        assert_eq!(
            shown(&before, "shapes", "noise"),
            [
                "≤ 5 nV/Hz^(1/2)",
                "nV/Hz^(1/2)",
                "nV/√Hz",
                "≤ 5 nV/√Hz",
                "≤ 5",
                "nV/√Hz",
                "limit ≤ 5 nV/Hz^(1/2)"
            ]
        );
        assert_eq!(
            shown(&before, "shapes", "phase")[2..6],
            ["°", "45 to 90°", "45° to 90°", ""]
        );
        assert_eq!(
            shown(&before, "shapes", "centre")[2..6],
            ["mV", "890 to 910 mV", "890 to 910", "mV"]
        );
    }

    /// Before layout beside the check after layout that measures them,
    /// each stage's line of a shape writes one limit in one unit.
    #[test]
    fn a_stated_limit_reads_as_the_other_check_s_measured_line() {
        let page = view(
            check_of(Netlist::SCHEMATIC, "amp_0", false),
            Some(check_of(Netlist::EXTRACTED, "amp_0_extracted", true)),
        );
        let mut json = String::new();
        crate::results_html::json(&page, &mut json, false);
        let before = page.schematic.as_option().expect("before layout");
        let after = page.extracted.as_option().expect("after layout");
        for label in LABELS {
            let (stated, measured) = (line(before, "shapes", label), line(after, "shapes", label));
            assert!(!stated.limit.is_empty(), "{label}");
            assert_eq!(
                (&stated.limit, &stated.unit),
                (&measured.limit, &measured.unit),
                "{label}"
            );
            let data = page_data(&json, "shapes", label);
            assert_eq!(data.len(), 2, "{label}: {json}");
            assert_eq!(data[0], data[1], "{label}");
        }
    }

    /// A bound by condition, in mV at one and in V at the other, is no one
    /// limit: the spec's value is its range, and the line states none.
    #[test]
    fn a_bound_by_condition_in_two_units_states_none() {
        let page = view(check_of(Netlist::SCHEMATIC, "amp_0", false), None);
        let swept = page
            .tests
            .iter()
            .find(|t| t.name == "swept")
            .expect("the test");
        let vout = &swept.expectations[0];
        let bound = vout.limits[0].evaluated.as_option();
        assert_eq!(
            crate::testing::shown(bound),
            "500 mV to 1.2 V over 2 conditions"
        );
        assert_eq!(stated_limit(vout), None);
        let results = page.schematic.as_option().expect("a check");
        let found = line(results, "swept", "vout");
        assert_eq!((found.limit.as_str(), found.stated_low), ("", None));
        let said = crate::summary::render(&page);
        assert!(said.contains("  swept/vout: limit unavailable;"), "{said}");
    }

    /// A bound that agrees at every condition but in two units, as
    /// `min(condition()["target"], q("0.4 V"))` is 400 mV at 500 mV and
    /// 0.4 V at 1.2 V, is no one limit: the runner records each condition's
    /// in its own unit and refuses the label recorded in two
    /// (ledare/spec/summaries.rs, `unit_problems`), so its measured line has
    /// no limit, and nor has the line before it is measured.
    #[test]
    fn a_bound_that_agrees_in_two_units_by_condition_states_none() {
        let page = view(check_of(Netlist::SCHEMATIC, "amp_0", false), None);
        let swept = page
            .tests
            .iter()
            .find(|t| t.name == "swept")
            .expect("the test");
        let floor = &swept.expectations[1];
        assert_eq!(floor.label, "floor");
        let bound = floor.limits[0].evaluated.as_option();
        assert_eq!(
            crate::testing::shown(bound),
            "(400 mV at every condition, but in mV and V by condition, of no one unit)"
        );
        assert_eq!(stated_limit(floor), None);
        let results = page.schematic.as_option().expect("a check");
        let found = line(results, "swept", "floor");
        assert_eq!(
            (found.limit.as_str(), found.stated_low, found.stated_high),
            ("", None, None)
        );
        let said = crate::summary::render(&page);
        assert!(said.contains("  swept/floor: limit unavailable;"), "{said}");
    }
}

/// Lines of groups of a test's conditions, of the proposal's spreads over
/// temperature at each corner (proposals/done/spec_reductions.md, step 5): how
/// a group's error, a group that a check left out, a bound by group and a
/// margin of a group read in the page, its summary, its fallback and its
/// ranking.
mod groups {
    use buffa::{EnumValue, MessageField};
    use measurement_rust_proto::ledare::{
        ConditionMember, ConditionReduction, Group, Limit, Measurement, ReductionKind, Sampled,
        limit,
    };
    use spec_report_rust_proto::ledare::{ExpectationSummary, LeftToLayout, TestError};

    use crate::proto;
    use crate::testing::{Netlist, SPEC, check, made_of, measured, q};

    /// The tests' spec with `response`'s expectations `expect`, and its
    /// conditions `pvt` times `more`.
    fn spec(more: &str, expect: &str) -> &'static str {
        let found = SPEC
            .replace(
                "                at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\", doc = \"In dB.\"),\n                at_least(gain.high, r().high_per_supply * condition().vdd, label = \"high\"),\n",
                expect,
            )
            .replace("conditions = pvt,", &format!("conditions = pvt{more},"));
        Box::leak(found.into_boxed_str())
    }

    /// A measurement of `label`'s group of `conditions`, at `corner`, its
    /// collapsed temperature absent, at `vdd`: its spread `value` against
    /// at most `bound`, in dB.
    fn spread(
        label: &str,
        corner: &str,
        vdd: f64,
        conditions: &[i32],
        value: f64,
        bound: f64,
    ) -> Measurement {
        let mut m = measured("response", label, corner, -40.0, value, 0.0);
        let condition = m.condition.as_option_mut().expect("a condition");
        condition.temperature = MessageField::none();
        condition.vdd = MessageField::some(q(vdd, "V"));
        m.limit = MessageField::some(Limit {
            kind: Some(limit::Kind::AtMost(bound)),
            ..Default::default()
        });
        m.margin = bound - value;
        m.passed = value <= bound;
        m.group = MessageField::some(Group {
            kept: vec!["corner".into()],
            conditions: conditions.to_vec(),
            reductions: vec![ConditionReduction {
                kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
                over: vec!["temperature".into()],
                per: vec!["corner".into()],
                members: conditions
                    .iter()
                    .map(|c| ConditionMember {
                        conditions: vec![*c],
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        });
        m
    }

    /// The summary of `label`'s `measurements`, its worst the least margin.
    fn summary(label: &str, measurements: &[Measurement]) -> ExpectationSummary {
        let worst = measurements
            .iter()
            .min_by(|a, b| a.margin.total_cmp(&b.margin))
            .cloned()
            .expect("a worst");
        ExpectationSummary {
            test: "test_response".into(),
            label: label.into(),
            passed: measurements.iter().all(|m| m.passed),
            evaluations: i32::try_from(measurements.len()).unwrap(),
            failures: i32::try_from(measurements.iter().filter(|m| !m.passed).count()).unwrap(),
            worst: MessageField::some(worst),
            ..Default::default()
        }
    }

    /// The error of `label`'s group of `conditions`, at `corner`, as the
    /// runner records it.
    fn erred(
        label: &str,
        expectation: i32,
        corner: &str,
        conditions: &[i32],
        message: &str,
    ) -> TestError {
        TestError {
            test: "test_response".into(),
            condition: MessageField::some(measurement_rust_proto::ledare::Condition {
                corner: corner.into(),
                vdd: MessageField::some(q(1.8, "V")),
                ..Default::default()
            }),
            message: message.into(),
            label: label.into(),
            group_conditions: conditions.to_vec(),
            expectation: Some(expectation),
            ..Default::default()
        }
    }

    /// `m`, of the expectation at `expectation` among its test's, as its
    /// group's record names it.
    fn of(mut m: Measurement, expectation: i32) -> Measurement {
        m.group.as_option_mut().expect("a group").expectation = expectation;
        m
    }

    /// The view of `spec` of a check before layout whose report holds
    /// `measurements`, `summaries` and `errors`, and leaves out `left`.
    fn view(
        spec: &'static str,
        measurements: Vec<Measurement>,
        summaries: Vec<ExpectationSummary>,
        errors: Vec<TestError>,
        left: Vec<LeftToLayout>,
    ) -> proto::BenchView {
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        let report = &mut found.reports[0];
        report.measurements = measurements;
        report.expectations = summaries;
        report.errors = errors;
        report.left_to_layout = left;
        made_of(spec, Some(found), None).expect("a view")
    }

    fn line<'v>(view: &'v proto::BenchView, label: &str) -> (usize, &'v proto::Line) {
        view.schematic
            .as_option()
            .expect("results")
            .lines
            .iter()
            .enumerate()
            .find(|(_, l)| l.label == label)
            .expect("the line")
    }

    /// The summary's line of `label`.
    fn said<'s>(words: &'s str, label: &str) -> &'s str {
        words
            .lines()
            .find(|l| l.starts_with(&format!("  response/{label}: ")))
            .expect("the summary's line")
    }

    /// The fallback's row of `label`.
    fn row(view: &proto::BenchView, label: &str) -> String {
        let html = crate::live::fallback(view).into_string();
        let at = html
            .find(&format!("<td class=\"line\">{label}"))
            .expect("the fallback's row");
        let end = html[at..].find("</tr>").expect("its end");
        html[at..at + end].to_string()
    }

    #[test]
    fn a_group_that_erred_errs_its_line_in_every_reading_though_no_group_measured() {
        // The proposal's spread over the whole test, one group, whose
        // member's call the check refused: no measurement, no summary, its
        // error.
        let spec = spec(
            "",
            "                at_most(greatest(amplitude_db(gain.gain), over = [\"corner\", \"temperature\"]), q(\"3 dB\"), label = \"spread\"),\n",
        );
        let found = view(
            spec,
            Vec::new(),
            Vec::new(),
            vec![erred(
                "spread",
                0,
                "tt",
                &[0, 1, 2, 3],
                "its member gives no value",
            )],
            Vec::new(),
        );
        let (at, spread) = line(&found, "spread");
        // Errored, so evaluated and failed, though no summary counts it.
        assert!(spread.checked);
        assert_eq!(
            crate::results::erred_groups(spread),
            [("over corner and temperature", "its member gives no value")]
        );
        let results = found.schematic.as_option().expect("results");
        assert_eq!(crate::results::tightest_first(results)[at].1, 0);
        let words = crate::summary::render(&found);
        assert!(
            said(&words, "spread")
                .ends_with("; ERROR at over corner and temperature: its member gives no value"),
            "{words}"
        );
        let shown = row(&found, "spread");
        assert!(
            shown.contains(
                "title=\"over corner and temperature: its member gives no value\">✕ error<"
            ),
            "{shown}"
        );
    }

    #[test]
    fn a_spread_by_ratio_is_a_reduction_of_its_own_kind_in_its_line() {
        // The proposal's gain over temperature at each corner, in dB: the
        // line writes its word, says what it reduces by its kind, and holds
        // each corner's group, tt's under its limit and ss's over it.
        let spec = spec(
            "",
            "                at_most(greatest_to_least_ratio(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"0.1 dB\"), label = \"variation\"),\n",
        );
        let by_ratio = |mut m: Measurement, greatest: i32, least: i32| {
            let reduction = &mut m.group.as_option_mut().expect("a group").reductions[0];
            reduction.kind = EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO);
            reduction.unit = "dB".into();
            reduction.member_unit = "dB".into();
            reduction.greatest = Some(greatest);
            reduction.least = Some(least);
            m
        };
        let tt = by_ratio(spread("variation", "tt", 1.8, &[0, 1], 0.0104, 0.1), 0, 1);
        let ss = by_ratio(spread("variation", "ss", 1.8, &[2, 3], 0.172, 0.1), 1, 0);
        let found = view(
            spec,
            vec![tt.clone(), ss.clone()],
            vec![summary("variation", &[tt, ss])],
            Vec::new(),
            Vec::new(),
        );
        let written: Vec<&str> = found
            .tests
            .iter()
            .flat_map(|test| test.expectations.iter())
            .filter(|e| e.label == "variation")
            .map(|e| e.value.as_str())
            .collect();
        assert_eq!(
            written,
            [
                "greatest_to_least_ratio(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\")"
            ]
        );
        let (_, variation) = line(&found, "variation");
        assert_eq!(
            variation.reduced,
            [
                "at each corner (2 groups)",
                "the greatest-to-least ratio over 2 points of temperature"
            ]
        );
        let groups: Vec<(&str, bool)> = variation
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.cell.measured))
            .collect();
        assert_eq!(
            groups,
            [
                ("tt, over temperature", true),
                ("ss, over temperature", true)
            ]
        );
        assert_eq!(variation.worst_group, Some(1));
    }

    #[test]
    fn a_spread_by_ratios_margin_in_db_is_a_percentage_where_its_members_unit_says_its_ratio() {
        // A spread 3 dB under its ceiling of 6 dB at each corner: of levels
        // of a power, as the record's unit of its members says, about
        // +99.5 %, and of an amplitude's about +41.3 %, whatever the text;
        // of members in plain dB, whatever word made them, no percentage,
        // ranked as an amplitude's.
        let amplitude = 10f64.powf(3.0 / 20.0) - 1.0;
        let power = 10f64.powf(3.0 / 10.0) - 1.0;
        for (argument, member_unit, written, tightness) in [
            ("to(gain.high * q(\"1 mA\"), \"dBm\")", "dBm", true, power),
            ("to(gain.high, \"dBV\")", "dBV", true, amplitude),
            (
                "to(gain.high * q(\"1 mA\"), \"dBm\") * q(\"0 dB\")",
                "dBm",
                true,
                power,
            ),
            ("power_db(gain.gain)", "dB", false, amplitude),
            ("amplitude_db(gain.gain)", "dB", false, amplitude),
            (
                "amplitude_db(gain.gain) * q(\"0 dB\")",
                "dB",
                false,
                amplitude,
            ),
        ] {
            let spec = spec(
                "",
                &format!(
                    "                at_most(greatest_to_least_ratio({argument}, over = \"temperature\", per = \"corner\"), q(\"6 dB\"), label = \"variation\"),\n"
                ),
            );
            let by_ratio = |mut m: Measurement| {
                let reduction = &mut m.group.as_option_mut().expect("a group").reductions[0];
                reduction.kind = EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO);
                reduction.unit = "dB".into();
                reduction.member_unit = member_unit.into();
                m
            };
            let tt = by_ratio(spread("variation", "tt", 1.8, &[0, 1], 3.0, 6.0));
            let ss = by_ratio(spread("variation", "ss", 1.8, &[2, 3], 3.0, 6.0));
            let found = view(
                spec,
                vec![tt.clone(), ss.clone()],
                vec![summary("variation", &[tt, ss])],
                Vec::new(),
                Vec::new(),
            );
            let (_, variation) = line(&found, "variation");
            for group in &variation.groups {
                let cell = group.cell.as_option().expect("a measured group");
                assert!(cell.ranked, "{argument}");
                assert_eq!(cell.from_decibels, written, "{argument}");
                assert!(
                    (cell.tightness - tightness).abs() < 1e-12,
                    "{argument}: {}",
                    cell.tightness
                );
            }
        }
    }

    #[test]
    fn a_margin_in_plain_db_is_written_in_db_alone_whatever_word_made_it() {
        // A gain held in dB, 3 dB over its least at the test's one
        // condition, through power_db or amplitude_db, converting the field
        // itself or through a derived value that names the conversion, or of
        // a product of a field: plain dB says no ratio, so its margin has no
        // percentage, in the summary's "Tightest" and the page's data alike,
        // and it ranks as an amplitude's, by 20 dB a decade, as every margin
        // in plain dB does. A level in dBm, 3 dB over its least, has its
        // power's percentage written.
        let amplitude = 10f64.powf(3.0 / 20.0) - 1.0;
        let power = 10f64.powf(3.0 / 10.0) - 1.0;
        let held = |derived: &str, value: &str, unit: &str| {
            let text = spec(
                "",
                &format!(
                    "                at_least({value}, q(\"10 {unit}\"), label = \"power\"),\n"
                ),
            )
            .replace(
                "            measures = [gain := bench().gain],\n",
                &format!("            measures = [gain := bench().gain],\n{derived}"),
            )
            .replace(
                "pvt = corners(\"tt\", \"ss\") * temperatures(-40, 125)",
                "pvt = corners(\"tt\") * temperatures(-40)",
            );
            let text: &'static str = Box::leak(text.into_boxed_str());
            let mut m = measured("response", "power", "tt", -40.0, 13.0, 10.0);
            m.unit = unit.into();
            let found = view(
                text,
                vec![m.clone()],
                vec![summary("power", &[m])],
                Vec::new(),
                Vec::new(),
            );
            let (_, power_line) = line(&found, "power");
            let [cell] = power_line.cells.as_slice() else {
                panic!("{value}: one condition, not {:?}", power_line.cells);
            };
            assert!(cell.measured, "{value}: {cell:?}");
            let words = crate::summary::render(&found);
            let tightest = words
                .lines()
                .find(|l| l.starts_with("  Tightest: "))
                .unwrap_or_else(|| panic!("{value}: no tightest line in\n{words}"))
                .to_string();
            let page =
                crate::html::render(&found, &crate::html::Options::default(), true, "results");
            (cell.clone(), tightest, page)
        };
        for (derived, value) in [
            ("", "power_db(gain.gain)"),
            ("            derived = [g := power_db(gain.gain)],\n", "g"),
            ("", "amplitude_db(gain.gain)"),
            (
                "            derived = [g := amplitude_db(gain.gain)],\n",
                "g",
            ),
            ("", "power_db(gain.gain * 2)"),
        ] {
            let (cell, tightest, page) = held(derived, value, "dB");
            assert!(cell.ranked && !cell.from_decibels, "{value}: {cell:?}");
            assert!(
                (cell.tightness - amplitude).abs() < 1e-12,
                "{value}: {}",
                cell.tightness
            );
            assert_eq!(
                tightest, "  Tightest: response/power at tt, -40 °C, margin +3 dB",
                "{value}"
            );
            assert!(!page.contains("\"td\":1"), "{value}");
        }
        let (cell, tightest, page) = held("", "to(gain.high * q(\"1 mA\"), \"dBm\")", "dBm");
        assert!(cell.ranked && cell.from_decibels, "{cell:?}");
        assert!((cell.tightness - power).abs() < 1e-12, "{}", cell.tightness);
        assert_eq!(
            tightest,
            "  Tightest: response/power at tt, -40 °C, margin +3 dB (≈ +99.5%)"
        );
        assert!(page.contains("\"td\":1"));
    }

    #[test]
    fn a_geometric_statistics_margin_in_plain_db_is_written_in_db_alone() {
        // A geometric sigma of samples in dB or levels is a factor in plain
        // dB, which says no ratio, whatever its argument: its margin of 3 dB
        // has no percentage, through its powers and a derived value that
        // names it, and ranks as an amplitude's. The report records no
        // relative margin of it.
        let amplitude = 10f64.powf(3.0 / 20.0) - 1.0;
        for (derived, value) in [
            ("", "geometric_sigma(power_db(gains.gain)) ** 3"),
            ("", "geometric_sigma(amplitude_db(gains.gain)) ** 3"),
            ("", "(geometric_sigma(power_db(gains.gain)) ** 2) ** 3"),
            (
                "            derived = [g := geometric_sigma(power_db(gains.gain))],\n",
                "g ** 3",
            ),
            ("", "geometric_sigma(to(gains.high * q(\"1 mA\"), \"dBm\"))"),
            ("", "geometric_sigma(to(gains.high, \"dBV\"))"),
            (
                "",
                "geometric_sigma(amplitude_db(gains.gain) * q(\"0 dB\"))",
            ),
        ] {
            let text = spec(
                "",
                &format!("                at_most({value}, q(\"6 dB\"), label = \"spread\"),\n"),
            )
            .replace(
                "            measures = [gain := bench().gain],\n",
                &format!(
                    "            measures = [gain := bench().gain, gains := monte_carlo(bench().gain, samples = 3)],\n{derived}"
                ),
            );
            let text: &'static str = Box::leak(text.into_boxed_str());
            let mut m = measured("response", "spread", "tt", -40.0, 9.0, 6.0);
            m.sampled = MessageField::some(Sampled {
                estimate: 8.0,
                samples: 3,
                confidence: 0.95,
                geometric: true,
                ..Default::default()
            });
            assert!(m.no_relative_margin);
            let found = view(
                text,
                vec![m.clone()],
                vec![summary("spread", &[m])],
                Vec::new(),
                Vec::new(),
            );
            let (_, spread) = line(&found, "spread");
            let cell = spread
                .cells
                .iter()
                .find(|cell| cell.measured)
                .expect("a measured cell");
            assert!(cell.ranked && !cell.from_decibels, "{value}: {cell:?}");
            assert!(
                (cell.tightness - amplitude).abs() < 1e-12,
                "{value}: {}",
                cell.tightness
            );
            assert!(
                cell.sampled.contains("a geometric estimate"),
                "{value}: {}",
                cell.sampled
            );
        }
    }

    #[test]
    fn a_collections_reduction_says_the_members_that_set_it_in_its_cell() {
        // The report's record of a reduction across a collection reaches
        // the cell, in the report's words; a cell of another value has
        // none.
        use measurement_rust_proto::ledare::CollectionReduction;
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        let report = &mut found.reports[0];
        let record = CollectionReduction {
            kind: EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO),
            count: 4,
            greatest: Some("outc".into()),
            least: Some("outa".into()),
            ..Default::default()
        };
        for m in &mut report.measurements {
            if m.label == "gain" {
                m.collection_reduction = MessageField::some(record.clone());
            }
        }
        let found = made_of(SPEC, Some(found), None).expect("a view");
        let (_, gain) = line(&found, "gain");
        let measured: Vec<&str> = gain
            .cells
            .iter()
            .filter(|c| c.measured)
            .map(|c| c.reduced.as_str())
            .collect();
        assert!(!measured.is_empty());
        assert!(
            measured
                .iter()
                .all(|r| *r == "the greatest-to-least ratio of 4, [outa] to [outc]"),
            "{measured:?}"
        );
        let (_, high) = line(&found, "high");
        assert!(high.cells.iter().all(|c| c.reduced.is_empty()));
    }

    #[test]
    fn a_group_of_a_test_left_to_layout_is_missing_never_failed() {
        // The area's greatest over the supply, which reads the drawn layout:
        // the check before layout leaves its test out, so its one group has
        // no measurement and no error.
        let spec: &'static str = Box::leak(
            SPEC.replace(
                "\"area\": test(expect = [at_most(layout().area, q(\"1e-9 m^2\"), label = \"area\")]),",
                "\"area\": test(conditions = supplies(0.9, 1.1), expect = [at_most(greatest(layout().area * condition().supply_scale, over = \"supply\"), q(\"1e-9 m^2\"), label = \"area\")]),",
            )
            .into_boxed_str(),
        );
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        found.reports[0].errors.clear();
        found.reports[0].left_to_layout = vec![LeftToLayout {
            test: "test_area".into(),
            labels: vec!["area".into()],
            why: "it reads the drawn cell's size, layout().area or layout().width".into(),
            ..Default::default()
        }];
        let found = made_of(spec, Some(found), None).expect("a view");
        let (at, area) = found
            .schematic
            .as_option()
            .expect("results")
            .lines
            .iter()
            .enumerate()
            .find(|(_, l)| l.test == "area")
            .expect("area");
        let groups: Vec<(&str, &str)> = area
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.cell.error.as_str()))
            .collect();
        assert_eq!(groups, [("over supply", crate::fill::NO_MEASUREMENT)]);
        assert!(crate::results::erred_groups(area).is_empty());
        assert!(!crate::fill::line_has_error(area, &[]));
        let results = found.schematic.as_option().expect("results");
        assert_eq!(crate::results::tightest_first(results)[at].1, 4);
        let words = crate::summary::render(&found);
        let line = words
            .lines()
            .find(|l| l.starts_with("  area/area: "))
            .expect("area's line");
        assert!(!line.contains("ERROR"), "{line}");
        assert!(
            line.ends_with("; needs the drawn layout, which a check before layout doesn't read"),
            "{line}"
        );
        let shown = row(&found, "area");
        assert!(shown.contains(">needs layout<"), "{shown}");
        assert!(!shown.contains("error"), "{shown}");
    }

    #[test]
    fn two_expectations_at_one_group_each_read_their_own_error() {
        // The gain's and the high level's spreads at each corner: both of
        // ss's groups erred, each its own way, at one condition.
        let spec = spec(
            "",
            "                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"gain_spread\"),\n                at_most(peak_to_peak(gain.high, over = \"temperature\", per = \"corner\"), q(\"0.3 V\"), label = \"high_spread\"),\n",
        );
        let gain = spread("gain_spread", "tt", 1.8, &[0, 1], 1.0, 3.0);
        let mut high = of(spread("high_spread", "tt", 1.8, &[0, 1], 0.2, 0.3), 1);
        high.unit = "V".into();
        let found = view(
            spec,
            vec![gain.clone(), high.clone()],
            vec![
                summary("gain_spread", &[gain]),
                summary("high_spread", &[high]),
            ],
            // The high level's first, which a reader of the condition alone
            // would take for the gain's too.
            vec![
                erred(
                    "high_spread",
                    1,
                    "ss",
                    &[2, 3],
                    "the high level's call raised",
                ),
                erred("gain_spread", 0, "ss", &[2, 3], "the gain's call raised"),
            ],
            Vec::new(),
        );
        for (label, why) in [
            ("gain_spread", "the gain's call raised"),
            ("high_spread", "the high level's call raised"),
        ] {
            let (_, of) = line(&found, label);
            assert_eq!(
                crate::results::erred_groups(of),
                [("ss, over temperature", why)],
                "{label}"
            );
        }
    }

    #[test]
    fn a_bound_that_differs_by_group_is_said_as_the_worst_groups_with_its_name() {
        // The proposal's spread over temperature at each corner and supply
        // against a bound in proportion to the supply.
        let spec = spec(
            " * supplies(0.9, 1.1)",
            "                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = [\"corner\", \"supply\"]), q(\"2 dB\") ** condition().supply_scale, label = \"spread\"),\n",
        );
        let at = |corner: &str, scale: f64, conditions: &[i32], value: f64| {
            let mut m = spread(
                "spread",
                corner,
                1.8 * scale,
                conditions,
                value,
                2.0 * scale,
            );
            let group = m.group.as_option_mut().expect("a group");
            group.kept = vec!["corner".into(), "supply".into()];
            group.reductions[0].per = vec!["corner".into(), "supply".into()];
            m
        };
        let measurements = vec![
            at("tt", 0.9, &[0, 2], 1.0),
            at("tt", 1.1, &[1, 3], 1.5),
            at("ss", 0.9, &[4, 6], 1.7),
            at("ss", 1.1, &[5, 7], 1.9),
        ];
        let found = view(
            spec,
            measurements.clone(),
            vec![summary("spread", &measurements)],
            Vec::new(),
            Vec::new(),
        );
        let (_, of) = line(&found, "spread");
        assert_eq!(of.worst_group, Some(2));
        assert!(crate::results::limits_differ(of));
        let words = crate::summary::render(&found);
        assert!(
            said(&words, "spread").starts_with(
                "  response/spread: limit by group, ≤ 1.8 dB at the worst; worst 1.7 dB at ss, vdd 1.62 V, over temperature; margin +0.1 dB; pass"
            ),
            "{words}"
        );
        let shown = row(&found, "spread");
        assert!(
            shown.contains("<span class=\"dim\">worst at ss, vdd 1.62 V, over temperature</span>"),
            "{shown}"
        );
        assert!(
            shown.contains("<td>≤ 1.8 at the worst group</td>"),
            "{shown}"
        );
    }

    #[test]
    fn a_statistic_of_a_reduction_of_each_sample_is_a_line_of_its_groups() {
        // The proposal's drift of each part (step 6): each sample's spread
        // of the gain over temperature at each corner, and its 3 sigma,
        // whose record keeps the reduction's shape and no sample's value.
        let spec: &'static str = Box::leak(
            SPEC.replace(
                "            measures = [gains := monte_carlo(bench().gain, samples = 5)],\n            expect = [at_most(3 * sigma(gains.gain), q(\"0.1 V/V\"), label = \"spread\")],",
                "            conditions = pvt,\n            measures = [gains := monte_carlo(bench().gain, samples = 5)],\n            derived = [drift := peak_to_peak(gains.gain, over = \"temperature\", per = \"corner\")],\n            expect = [at_most(3 * sigma(drift), q(\"0.1 V/V\"), label = \"spread\")],",
            )
            .into_boxed_str(),
        );
        assert!(spec.contains("derived = [drift"), "{spec}");
        let at = |corner: &str, conditions: &[i32], bound: f64| {
            let mut m = measured("mismatch", "spread", corner, -40.0, bound, 0.0);
            m.unit = "V/V".into();
            let condition = m.condition.as_option_mut().expect("a condition");
            condition.temperature = MessageField::none();
            m.limit = MessageField::some(Limit {
                kind: Some(limit::Kind::AtMost(0.1)),
                ..Default::default()
            });
            m.margin = 0.1 - bound;
            m.passed = m.margin >= 0.0;
            m.no_relative_margin = false;
            m.relative_margin = m.margin / 0.1;
            m.sampled = MessageField::some(Sampled {
                estimate: bound * 0.8,
                samples: 5,
                confidence: 0.95,
                ..Default::default()
            });
            m.group = MessageField::some(Group {
                kept: vec!["corner".into()],
                conditions: conditions.to_vec(),
                reductions: vec![ConditionReduction {
                    kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
                    derived: "drift".into(),
                    over: vec!["temperature".into()],
                    per: vec!["corner".into()],
                    group: MessageField::some(measurement_rust_proto::ledare::Condition {
                        corner: corner.into(),
                        ..Default::default()
                    }),
                    each_sample: true,
                    ..Default::default()
                }],
                ..Default::default()
            });
            m
        };
        let measurements = vec![at("tt", &[0, 1], 0.05), at("ss", &[2, 3], 0.08)];
        let mut summarized = summary("spread", &measurements);
        summarized.test = "test_mismatch".into();
        let found = view(spec, measurements, vec![summarized], Vec::new(), Vec::new());
        let lines = &found.schematic.as_option().expect("results").lines;
        let of = lines
            .iter()
            .find(|l| l.test == "mismatch" && l.label == "spread")
            .expect("the line");
        assert_eq!(
            of.reduced,
            [
                "at each corner (2 groups)",
                "drift, of each sample the peak-to-peak over temperature"
            ]
        );
        let groups: Vec<(&str, &[u32], &[u32])> = of
            .groups
            .iter()
            .map(|g| {
                (
                    g.name.as_str(),
                    g.indices.as_slice(),
                    g.conditions.as_slice(),
                )
            })
            .collect();
        // Each group by its kept corner and the axis that its reduction of
        // each sample collapsed, and the calls that it reads, its own
        // conditions'.
        assert_eq!(
            groups,
            [
                ("tt, over temperature", &[0, 1][..], &[0, 1][..]),
                ("ss, over temperature", &[2, 3][..], &[2, 3][..]),
            ]
        );
        assert_eq!(of.worst_group, Some(1));
        // Each a statistic's cell: its bound, its estimate and its samples.
        for (group, bound) in of.groups.iter().zip([0.05, 0.08]) {
            let cell = group.cell.as_option().expect("a cell");
            assert!(cell.measured);
            assert_eq!(cell.estimate, Some(bound * 0.8));
            assert_eq!((cell.samples, cell.confidence), (5, 0.95));
            assert!(!cell.sampled.is_empty(), "{cell:?}");
        }
        let words = crate::summary::render(&found);
        let line = words
            .lines()
            .find(|l| l.starts_with("  mismatch/spread: "))
            .expect("the summary's line");
        assert!(line.contains("at ss, over temperature"), "{words}");
    }

    #[test]
    fn each_keys_line_says_the_reductions_that_its_value_reads() {
        // Two keys of each({...}), each the statistic of its own reduction
        // of each sample: each key's records are those that its value
        // reads, which its line says back.
        let spec: &'static str = Box::leak(
            SPEC.replace(
                "            measures = [gains := monte_carlo(bench().gain, samples = 5)],\n            expect = [at_most(3 * sigma(gains.gain), q(\"0.1 V/V\"), label = \"spread\")],",
                "            conditions = pvt,\n            measures = [gains := monte_carlo(bench().gain, samples = 5)],\n            derived = [\n                drift := peak_to_peak(gains.gain, over = \"temperature\", per = \"corner\"),\n                top := greatest(gains.gain, over = \"temperature\", per = \"corner\"),\n            ],\n            expect = [at_most(each({\"drift\": 3 * sigma(drift), \"top\": 3 * sigma(top)}), q(\"0.1 V/V\"), label = \"spread_{}\")],",
            )
            .into_boxed_str(),
        );
        assert!(spec.contains("top := greatest"), "{spec}");
        let at = |key: &str, kind: ReductionKind, corner: &str, conditions: &[i32]| {
            let mut m = measured(
                "mismatch",
                &format!("spread_{key}"),
                corner,
                -40.0,
                0.05,
                0.0,
            );
            m.unit = "V/V".into();
            m.condition
                .as_option_mut()
                .expect("a condition")
                .temperature = MessageField::none();
            m.limit = MessageField::some(Limit {
                kind: Some(limit::Kind::AtMost(0.1)),
                ..Default::default()
            });
            m.margin = 0.05;
            m.passed = true;
            m.no_relative_margin = false;
            m.relative_margin = 0.5;
            m.sampled = MessageField::some(Sampled {
                estimate: 0.04,
                samples: 5,
                confidence: 0.95,
                ..Default::default()
            });
            m.group = MessageField::some(Group {
                kept: vec!["corner".into()],
                conditions: conditions.to_vec(),
                key: key.into(),
                reductions: vec![ConditionReduction {
                    kind: EnumValue::from(kind),
                    derived: key.into(),
                    over: vec!["temperature".into()],
                    per: vec!["corner".into()],
                    each_sample: true,
                    ..Default::default()
                }],
                ..Default::default()
            });
            m
        };
        let drift = vec![
            at("drift", ReductionKind::PEAK_TO_PEAK, "tt", &[0, 1]),
            at("drift", ReductionKind::PEAK_TO_PEAK, "ss", &[2, 3]),
        ];
        let top = vec![
            at("top", ReductionKind::GREATEST, "tt", &[0, 1]),
            at("top", ReductionKind::GREATEST, "ss", &[2, 3]),
        ];
        let mut summaries = vec![summary("spread_drift", &drift), summary("spread_top", &top)];
        for found in &mut summaries {
            found.test = "test_mismatch".into();
        }
        let found = view(
            spec,
            drift.into_iter().chain(top).collect(),
            summaries,
            Vec::new(),
            Vec::new(),
        );
        let lines = &found.schematic.as_option().expect("results").lines;
        let reduced = |label: &str| -> Vec<String> {
            lines
                .iter()
                .find(|l| l.test == "mismatch" && l.label == label)
                .expect("the line")
                .reduced
                .clone()
        };
        assert_eq!(
            reduced("spread_drift"),
            [
                "at each corner (2 groups)",
                "drift, of each sample the peak-to-peak over temperature"
            ]
        );
        assert_eq!(
            reduced("spread_top"),
            [
                "at each corner (2 groups)",
                "top, of each sample the greatest over temperature"
            ]
        );
    }

    #[test]
    fn a_line_of_groups_is_by_margin_where_its_groups_record_no_relative_margin() {
        // The greatest temperature of a test of two, against 150 °C: one
        // group, the whole test's, its margin in kelvin, no relative one.
        let spec: &'static str = Box::leak(
            SPEC.replace(
                "        \"area\": test(",
                "        \"envelope\": test(conditions = temperatures(-40, 125), expect = [at_most(greatest(condition().temperature, over = \"temperature\"), q(\"150 degC\"), label = \"hottest\")]),\n        \"area\": test(",
            )
            .into_boxed_str(),
        );
        let mut hottest = spread("hottest", "tt", 1.8, &[0, 1], 125.0, 150.0);
        hottest.test = "test_envelope".into();
        hottest.unit = "degC".into();
        let group = hottest.group.as_option_mut().expect("a group");
        group.kept.clear();
        group.reductions[0].kind = EnumValue::from(ReductionKind::GREATEST);
        group.reductions[0].per.clear();
        assert!(hottest.no_relative_margin);
        let mut of = summary("hottest", std::slice::from_ref(&hottest));
        of.test = "test_envelope".into();
        let found = view(spec, vec![hottest], vec![of], Vec::new(), Vec::new());
        let (_, of) = line(&found, "hottest");
        assert!(of.by_margin);
        let mut data = String::new();
        crate::results_html::json(&found, &mut data, false);
        let at = data.find("\"l\":\"hottest\"").expect("its data");
        let end = data[at..].find("\"rd\":").expect("its groups");
        let of_line = &data[at..at + end];
        assert!(of_line.contains("\"bm\":1"), "{of_line}");
        assert!(of_line.contains("\"rm\":null"), "{of_line}");
        assert!(!of_line.contains("\"rt\":"), "{of_line}");
    }

    #[test]
    fn a_groups_error_is_of_its_own_expectations_line_alone() {
        // The proposal's spread over temperature at each corner beside the
        // gain at each condition, one test's: ss's group erred, the gain
        // passes at every condition, so no line but the spread's errs.
        let spec = spec(
            "",
            "                at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\", doc = \"In dB.\"),\n                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"spread\"),\n",
        );
        let gains: Vec<Measurement> = [("tt", -40.0), ("tt", 125.0), ("ss", -40.0), ("ss", 125.0)]
            .into_iter()
            .map(|(corner, t)| measured("response", "gain", corner, t, 34.0, 30.0))
            .collect();
        let spread = of(spread("spread", "tt", 1.8, &[0, 1], 1.0, 3.0), 1);
        let mut measurements = gains.clone();
        measurements.push(spread.clone());
        let found = view(
            spec,
            measurements,
            vec![summary("gain", &gains), summary("spread", &[spread])],
            vec![erred(
                "spread",
                1,
                "ss",
                &[2, 3],
                "its member gives no value",
            )],
            Vec::new(),
        );
        let results = found.schematic.as_option().expect("results");
        let (_, gain) = line(&found, "gain");
        let (_, of) = line(&found, "spread");
        // Its group's error is its own group's cell's, no test's error of
        // any line.
        assert!(crate::results::line_errors(results, gain).is_empty());
        assert!(crate::results::line_errors(results, of).is_empty());
        assert_eq!(crate::results::erred_groups(of).len(), 1);
        assert!(gain.cells.iter().all(|c| c.measured), "{:?}", gain.cells);
        let words = crate::summary::render(&found);
        assert!(said(&words, "gain").ends_with("; pass"), "{words}");
        assert!(
            said(&words, "spread")
                .ends_with("; ERROR at ss, over temperature: its member gives no value"),
            "{words}"
        );
        // The headline counts the spread as its line says it, no pass,
        // though its one measured group passed and its summary with it.
        assert!(of.passed);
        assert!(
            words.contains("): 1 of 2 expectations pass; "),
            "{}",
            words
                .lines()
                .find(|l| l.starts_with("Results"))
                .unwrap_or(&words)
        );
        // The page's data carries the error's label, its fourth field.
        let mut data = String::new();
        crate::results_html::json(&found, &mut data, false);
        let err = &data[data.find("\"err\":").expect("its errors")..];
        assert!(
            err.starts_with("\"err\":[[\"response\",")
                && err.contains("\"its member gives no value\",\"spread\"]]"),
            "{}",
            &err[..err.len().min(200)]
        );
    }

    #[test]
    fn a_condition_expectations_error_is_of_its_own_line_alone() {
        // Two condition-level expectations in one test: expectation 0 (`bad`)
        // errs at ss, 125 °C while expectation 1 (`gain`) passes at every
        // condition. `gain` passes in every reading; `bad` errs on its cell,
        // summary, fallback and ranking, and its error carries its label.
        let spec = spec(
            "",
            "                at_least(amplitude_db(gain.gain), r().min_gain, label = \"bad\"),\n                at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\", doc = \"In dB.\"),\n",
        );
        let bads: Vec<Measurement> = [("tt", -40.0), ("tt", 125.0), ("ss", -40.0)]
            .into_iter()
            .map(|(corner, t)| measured("response", "bad", corner, t, 34.0, 30.0))
            .collect();
        let gains: Vec<Measurement> = [("tt", -40.0), ("tt", 125.0), ("ss", -40.0), ("ss", 125.0)]
            .into_iter()
            .map(|(corner, t)| measured("response", "gain", corner, t, 34.0, 30.0))
            .collect();
        let mut measurements = bads.clone();
        measurements.extend(gains.clone());
        let cond_error = TestError {
            test: "test_response".into(),
            condition: MessageField::some(measurement_rust_proto::ledare::Condition {
                corner: "ss".into(),
                temperature: MessageField::some(crate::testing::q(125.0, "degC")),
                vdd: MessageField::some(crate::testing::q(1.8, "V")),
                ..Default::default()
            }),
            message: "test.spec:10:5: inl isn't set".into(),
            label: "bad".into(),
            expectation: Some(0),
            ..Default::default()
        };
        let found = view(
            spec,
            measurements,
            vec![summary("bad", &bads), summary("gain", &gains)],
            vec![cond_error],
            Vec::new(),
        );
        let results = found.schematic.as_option().expect("results");
        let (bad_idx, bad) = line(&found, "bad");
        let (_, gain) = line(&found, "gain");
        // Labelled per-expectation error does not taint sibling `gain`.
        assert!(crate::results::line_errors(results, gain).is_empty());
        assert!(crate::results::line_errors(results, bad).is_empty());
        assert!(gain.cells.iter().all(|c| c.measured), "{:?}", gain.cells);
        assert_eq!(
            crate::results::erred_conditions(bad),
            [(3, "test.spec:10:5: inl isn't set")]
        );
        assert_eq!(crate::results::tightest_first(results)[bad_idx].1, 0);
        let words = crate::summary::render(&found);
        assert!(said(&words, "gain").ends_with("; pass"), "{words}");
        assert!(
            said(&words, "bad").ends_with("; ERROR at ss, 125 °C: test.spec:10:5: inl isn't set"),
            "{words}"
        );
        assert!(
            words.contains("  Error in test_response/bad at ss, 125 °C, vdd 1.8 V: test.spec:10:5: inl isn't set\n"),
            "{words}"
        );
        // Headline counts `bad` as not passing despite its 3 passing cells.
        assert!(bad.passed);
        assert!(
            words.contains("): 1 of 2 expectations pass"),
            "{}",
            words
                .lines()
                .find(|l| l.starts_with("Results"))
                .unwrap_or(&words)
        );
        // Static fallback marks `bad` as `✕ error` and keeps `gain` measured.
        let bad_row = row(&found, "bad");
        assert!(
            bad_row.contains("title=\"ss, 125 °C: test.spec:10:5: inl isn't set\">✕ error<"),
            "{bad_row}"
        );
        let gain_row = row(&found, "gain");
        assert!(!gain_row.contains("✕ error"), "{gain_row}");
        // Page JSON carries `"bad"` as the error's fourth field.
        let mut data = String::new();
        crate::results_html::json(&found, &mut data, false);
        let err = &data[data.find("\"err\":").expect("its errors")..];
        assert!(
            err.starts_with("\"err\":[[\"response\",")
                && err.contains("\"test.spec:10:5: inl isn't set\",\"bad\"]]"),
            "{}",
            &err[..err.len().min(200)]
        );
    }

    #[test]
    fn a_shared_label_keeps_a_sibling_expectations_condition_error() {
        // Two expectations sharing label `gain`: expectation 0 measures at all
        // 4 conditions, expectation 1 errs at ss, 125 °C. Cell 3 keeps the
        // error so the line does not falsely pass.
        let spec = spec(
            "",
            "                at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\"),\n                at_most(amplitude_db(gain.gain), q(\"50 dB\"), label = \"gain\"),\n",
        );
        let gains: Vec<Measurement> = [("tt", -40.0), ("tt", 125.0), ("ss", -40.0), ("ss", 125.0)]
            .into_iter()
            .map(|(corner, t)| measured("response", "gain", corner, t, 34.0, 30.0))
            .collect();
        let cond_error = TestError {
            test: "test_response".into(),
            condition: MessageField::some(measurement_rust_proto::ledare::Condition {
                corner: "ss".into(),
                temperature: MessageField::some(crate::testing::q(125.0, "degC")),
                vdd: MessageField::some(crate::testing::q(1.8, "V")),
                ..Default::default()
            }),
            message: "test.spec:11:5: upper bound isn't set".into(),
            label: "gain".into(),
            expectation: Some(1),
            ..Default::default()
        };
        let found = view(
            spec,
            gains.clone(),
            vec![summary("gain", &gains)],
            vec![cond_error],
            Vec::new(),
        );
        let (_, gain) = line(&found, "gain");
        assert!(!gain.cells[3].measured);
        assert_eq!(gain.cells[3].error, "test.spec:11:5: upper bound isn't set");
        let words = crate::summary::render(&found);
        assert!(
            said(&words, "gain")
                .ends_with("; ERROR at ss, 125 °C: test.spec:11:5: upper bound isn't set"),
            "{words}"
        );
        assert!(
            words.contains("): 0 of 1 expectations pass"),
            "{}",
            words
                .lines()
                .find(|l| l.starts_with("Results"))
                .unwrap_or(&words)
        );
        // Condition-wide error also marks its fallback row `✕ error` (matching
        // JS `stageOf`), even when other conditions of that line measured.
        let wide = crate::testing::made_with(
            Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
            None,
        );
        let gain_row = row(&wide, "gain");
        assert!(
            gain_row.contains("title=\"ss, 125 °C: the solver didn't converge\">✕ error<"),
            "{gain_row}"
        );
    }

    #[test]
    fn two_expectations_held_at_groups_under_one_label_keep_every_evaluation() {
        // Two bounds of the proposal's spread over temperature at each
        // corner, under one label: four evaluations, two a group, of which
        // ss's upper bound fails; the line is of several expectations, and
        // keeps each group's evaluations, the report's worst and verdict.
        let spec = spec(
            "",
            "                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"span\"),\n                at_least(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"0.5 dB\"), label = \"span\"),\n",
        );
        let at_least = |corner: &str, conditions: &[i32], value: f64| {
            let mut m = spread("span", corner, 1.8, conditions, value, 0.5);
            m.limit = MessageField::some(Limit {
                kind: Some(limit::Kind::AtLeast(0.5)),
                ..Default::default()
            });
            m.margin = value - 0.5;
            m.passed = value >= 0.5;
            m
        };
        let measurements = vec![
            spread("span", "tt", 1.8, &[0, 1], 1.0, 3.0),
            spread("span", "ss", 1.8, &[2, 3], 4.0, 3.0),
            of(at_least("tt", &[0, 1], 1.0), 1),
            of(at_least("ss", &[2, 3], 4.0), 1),
        ];
        let found = view(
            spec,
            measurements.clone(),
            vec![summary("span", &measurements)],
            Vec::new(),
            Vec::new(),
        );
        let (_, span) = line(&found, "span");
        // Of each of its expectations, as the records name them, every
        // group: the line is of both exactly.
        assert!(span.unowned.is_empty());
        let groups: Vec<(&str, bool, f64)> = span
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.cell.measured, g.cell.value))
            .collect();
        assert_eq!(
            groups,
            [
                ("tt, over temperature", true, 1.0),
                ("ss, over temperature", true, 4.0),
                ("tt, over temperature", true, 1.0),
                ("ss, over temperature", true, 4.0),
            ]
        );
        assert_eq!(span.worst_group, Some(1));
        assert_eq!(
            (span.evaluations, span.failures, span.passed),
            (4, 1, false)
        );
        // Its worst cell, the failing upper bound's, ranks first.
        let ss = span.groups[1].cell.as_option().expect("ss's cell");
        assert_eq!((ss.value, ss.passed, ss.rank), (4.0, false, 1));
        let words = crate::summary::render(&found);
        assert!(
            said(&words, "span")
                .ends_with("worst 4 dB at ss, over temperature; margin -1 dB; FAIL at 1 of 4"),
            "{words}"
        );
    }

    #[test]
    fn one_expectations_erred_group_beside_anothers_pass_errs_their_shared_line() {
        // Two bounds of the spread under one label: the upper bound's groups
        // pass, the lower bound's ss group erred; the line errs in each
        // reading, though its summary passed.
        let spec = spec(
            "",
            "                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"span\"),\n                at_least(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"0.5 dB\"), label = \"span\"),\n",
        );
        let mut lower = of(spread("span", "tt", 1.8, &[0, 1], 1.0, 0.5), 1);
        lower.limit = MessageField::some(Limit {
            kind: Some(limit::Kind::AtLeast(0.5)),
            ..Default::default()
        });
        lower.margin = 0.5;
        lower.passed = true;
        let measurements = vec![
            spread("span", "tt", 1.8, &[0, 1], 1.0, 3.0),
            spread("span", "ss", 1.8, &[2, 3], 2.0, 3.0),
            lower,
        ];
        let found = view(
            spec,
            measurements.clone(),
            vec![summary("span", &measurements)],
            vec![erred(
                "span",
                1,
                "ss",
                &[2, 3],
                "the lower bound's member gives no value",
            )],
            Vec::new(),
        );
        let (at, span) = line(&found, "span");
        assert!(span.passed);
        assert_eq!(
            crate::results::erred_groups(span),
            [(
                "ss, over temperature",
                "the lower bound's member gives no value"
            )]
        );
        let results = found.schematic.as_option().expect("results");
        assert_eq!(crate::results::tightest_first(results)[at].1, 0);
        let words = crate::summary::render(&found);
        assert!(
            said(&words, "span").ends_with(
                "; ERROR at ss, over temperature: the lower bound's member gives no value"
            ),
            "{words}"
        );
        assert!(words.contains("): 0 of 1 expectations pass"), "{words}");
        assert!(row(&found, "span").contains(">✕ error<"));
    }

    #[test]
    fn an_each_members_groups_and_a_literal_labels_share_their_line_by_their_records() {
        // A grouped each({"span": ...}) labelled "{}" and a spread labelled
        // span: one line of both expectations, as the records name them.
        let spec: &'static str = Box::leak(
            spec(
                "",
                "                at_most(each({\"span\": spread}), q(\"3 dB\"), label = \"{}\"),\n                at_most(spread, q(\"2 dB\"), label = \"span\"),\n",
            )
            .replace(
                "            measures = [gain := bench().gain],\n",
                "            measures = [gain := bench().gain],\n            derived = [spread := greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\")],\n",
            )
            .into_boxed_str(),
        );
        let keyed = |corner: &str, conditions: &[i32], value: f64| {
            let mut m = spread("span", corner, 1.8, conditions, value, 3.0);
            m.group.as_option_mut().expect("a group").key = "span".into();
            m
        };
        let measurements = vec![
            keyed("tt", &[0, 1], 1.0),
            keyed("ss", &[2, 3], 1.5),
            of(spread("span", "tt", 1.8, &[0, 1], 1.0, 2.0), 1),
            of(spread("span", "ss", 1.8, &[2, 3], 1.5, 2.0), 1),
        ];
        let found = view(
            spec,
            measurements.clone(),
            vec![summary("span", &measurements)],
            Vec::new(),
            Vec::new(),
        );
        let (_, span) = line(&found, "span");
        assert_eq!(span.groups.len(), 4);
        assert!(span.groups.iter().all(|g| g.cell.measured));
        assert_eq!(span.evaluations, 4);
        // The worst, ss's against 2 dB, the second expectation's.
        assert_eq!(span.worst_group, Some(3));
        let words = crate::summary::render(&found);
        assert!(
            said(&words, "span").contains("worst 1.5 dB at ss, over temperature"),
            "{words}"
        );
    }

    #[test]
    fn a_label_of_two_groupings_says_each_by_its_own_count() {
        // The spread over temperature at each corner and over the corner at
        // each temperature, under one label: each grouping said apart.
        let spec = spec(
            "",
            "                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"span\"),\n                at_most(greatest(amplitude_db(gain.gain), over = \"corner\", per = \"temperature\"), q(\"3 dB\"), label = \"span\"),\n",
        );
        let across = |t: f64, conditions: &[i32], value: f64| {
            let mut m = of(spread("span", "tt", 1.8, conditions, value, 3.0), 1);
            let condition = m.condition.as_option_mut().expect("a condition");
            condition.corner = String::new();
            condition.temperature = MessageField::some(q(t, "degC"));
            let group = m.group.as_option_mut().expect("a group");
            group.kept = vec!["temperature".into()];
            group.reductions[0].over = vec!["corner".into()];
            group.reductions[0].per = vec!["temperature".into()];
            m
        };
        let measurements = vec![
            spread("span", "tt", 1.8, &[0, 1], 1.0, 3.0),
            spread("span", "ss", 1.8, &[2, 3], 1.5, 3.0),
            across(-40.0, &[0, 2], 0.5),
            across(125.0, &[1, 3], 0.7),
        ];
        let found = view(
            spec,
            measurements.clone(),
            vec![summary("span", &measurements)],
            Vec::new(),
            Vec::new(),
        );
        let (_, span) = line(&found, "span");
        assert_eq!(span.groups.len(), 4);
        assert_eq!(span.reduced[0], "several groupings");
        assert_eq!(span.reduced.len(), 3, "{:?}", span.reduced);
        assert!(
            span.reduced[1].starts_with("at each corner (2 groups)"),
            "{:?}",
            span.reduced
        );
        assert!(
            span.reduced[2].starts_with("at each temperature (2 groups)"),
            "{:?}",
            span.reduced
        );
    }

    #[test]
    fn a_label_that_the_run_refused_errs_its_own_line_alone() {
        // The run refused spread for measurements of two kinds, at a
        // condition and at a group: its line errs, the gain's doesn't.
        let spec = spec(
            "",
            "                at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\", doc = \"In dB.\"),\n                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"spread\"),\n",
        );
        let gains: Vec<Measurement> = [("tt", -40.0), ("tt", 125.0), ("ss", -40.0), ("ss", 125.0)]
            .into_iter()
            .map(|(corner, t)| measured("response", "gain", corner, t, 34.0, 30.0))
            .collect();
        let why = "test_response/spread is recorded at the test's conditions and at groups of them";
        let mut measurements = gains.clone();
        measurements.push(of(spread("spread", "tt", 1.8, &[0, 1], 1.0, 3.0), 1));
        measurements.push(measured("response", "spread", "ss", -40.0, 1.0, 0.0));
        let found = view(
            spec,
            measurements,
            vec![summary("gain", &gains)],
            vec![TestError {
                test: "test_response".into(),
                message: why.into(),
                label: "spread".into(),
                ..Default::default()
            }],
            Vec::new(),
        );
        let results = found.schematic.as_option().expect("results");
        let (at, spread) = line(&found, "spread");
        let (_, gain) = line(&found, "gain");
        // Its refusal, as the merge makes it again of the measurements.
        assert!(spread.refused.starts_with(why), "{}", spread.refused);
        assert!(spread.checked);
        assert!(crate::results::line_errors(results, gain).is_empty());
        assert_eq!(crate::results::tightest_first(results)[at].1, 0);
        let words = crate::summary::render(&found);
        assert!(
            said(&words, "spread").contains(&format!("; ERROR: {why}")),
            "{words}"
        );
        assert!(said(&words, "gain").ends_with("; pass"), "{words}");
        assert!(words.contains("): 1 of 2 expectations pass"), "{words}");
        assert!(row(&found, "spread").contains(">✕ error<"));
        assert!(!row(&found, "gain").contains("error"));
    }

    /// The tests' spec with `response`'s expectations `expect`, beside the
    /// derived values `derived`.
    fn derived_spec(derived: &str, expect: &str) -> &'static str {
        Box::leak(
            spec("", expect)
                .replace(
                    "            measures = [gain := bench().gain],\n",
                    &format!("            measures = [gain := bench().gain],\n            derived = [{derived}],\n"),
                )
                .into_boxed_str(),
        )
    }

    #[test]
    fn an_each_whose_every_group_erred_errs_a_row_of_each_declared_key() {
        // each({"span": ..., "idle": ...}) against the gain's greatest over
        // the whole test, whose one group erred: no measurement, one error
        // of its expectation; a row of each key, each errs, counted failed.
        let spec = derived_spec(
            "swing := greatest(amplitude_db(gain.gain), over = [\"corner\", \"temperature\"])",
            "                at_most(each({\"span\": q(\"1 dB\"), \"idle\": q(\"2 dB\")}), swing, label = \"{}\"),\n",
        );
        let found = view(
            spec,
            Vec::new(),
            Vec::new(),
            vec![erred(
                "{}",
                0,
                "tt",
                &[0, 1, 2, 3],
                "its member gives no value",
            )],
            Vec::new(),
        );
        let rows: Vec<(&str, &str, bool, usize)> = found
            .schematic
            .as_option()
            .expect("results")
            .lines
            .iter()
            .filter(|l| l.test == "response")
            .map(|l| {
                (
                    l.label.as_str(),
                    l.key.as_deref().unwrap_or(""),
                    l.checked,
                    crate::results::erred_groups(l).len(),
                )
            })
            .collect();
        assert_eq!(rows, [("span", "span", true, 1), ("idle", "idle", true, 1)]);
        let words = crate::summary::render(&found);
        assert!(said(&words, "span").contains("; ERROR at "), "{words}");
        assert!(said(&words, "idle").contains("; ERROR at "), "{words}");
        assert!(words.contains("): 0 of 2 expectations pass; "), "{words}");
    }

    #[test]
    fn two_expectations_of_one_template_keep_their_own_rows_and_metadata() {
        // Two grouped each({...}) of disjoint keys under "{}_budget": each
        // row is its expectation's and its key's, in the view and in the
        // page's data, and no template row stands beside them.
        let spec = derived_spec(
            "swing := greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\")",
            "                at_most(each({\"first\": q(\"1 dB\")}), swing, label = \"{}_budget\"),\n                at_most(each({\"second\": q(\"2 dB\")}), swing, label = \"{}_budget\"),\n",
        );
        let budget = |label: &str, expectation: i32, key: &str, value: f64| {
            let mut m = of(spread(label, "tt", 1.8, &[0, 1], value, 30.0), expectation);
            m.group.as_option_mut().expect("a group").key = key.into();
            m
        };
        let first = budget("first_budget", 0, "first", 1.0);
        let second = budget("second_budget", 1, "second", 2.0);
        let found = view(
            spec,
            vec![first.clone(), second.clone()],
            vec![
                summary("first_budget", &[first]),
                summary("second_budget", &[second]),
            ],
            Vec::new(),
            Vec::new(),
        );
        let rows: Vec<(&str, &str, &str)> = found
            .schematic
            .as_option()
            .expect("results")
            .lines
            .iter()
            .filter(|l| l.test == "response")
            .map(|l| {
                (
                    l.label.as_str(),
                    l.expectation.as_str(),
                    l.key.as_deref().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("first_budget", "#0", "first"),
                ("second_budget", "#1", "second"),
            ]
        );
        // Each row's own member: its value and claim.
        let test = found
            .tests
            .iter()
            .find(|t| t.name == "response")
            .expect("response");
        let results = found.schematic.as_option().expect("results");
        let values: Vec<String> = results
            .lines
            .iter()
            .filter(|l| l.test == "response")
            .map(|l| {
                crate::results::line_expectation(test, l)
                    .map(|e| e.value.clone())
                    .unwrap_or_default()
            })
            .collect();
        assert_eq!(values, ["q(\"1 dB\")", "q(\"2 dB\")"]);
        let mut data = String::new();
        crate::results_html::json(&found, &mut data, false);
        assert!(data.contains("\"#0\":{"), "two keys");
        assert!(data.contains("\"#1\":{"), "two keys");
        assert!(data.contains("\"lb\":\"{}_budget\""), "its label");
        assert!(!data.contains("\"l\":\"{}_budget\""), "no template row");
    }

    #[test]
    fn a_label_of_two_units_that_the_run_refused_is_one_row_that_errs_alone() {
        // Two grouped bounds of span, in uA and in mA: refused, of the label,
        // one row, which errs; the gain's row is none of it.
        let spec = spec(
            "",
            "                at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\", doc = \"In dB.\"),\n                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"span\"),\n                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"span\"),\n",
        );
        let gains: Vec<Measurement> = [("tt", -40.0), ("tt", 125.0), ("ss", -40.0), ("ss", 125.0)]
            .into_iter()
            .map(|(corner, t)| measured("response", "gain", corner, t, 34.0, 30.0))
            .collect();
        let mut in_ma = of(spread("span", "ss", 1.8, &[2, 3], 0.001, 0.003), 2);
        in_ma.unit = "mA".into();
        let mut in_ua = of(spread("span", "tt", 1.8, &[0, 1], 1.0, 3.0), 1);
        in_ua.unit = "uA".into();
        let mut measurements = gains.clone();
        measurements.extend([in_ua, in_ma]);
        let found = view(
            spec,
            measurements,
            vec![summary("gain", &gains)],
            Vec::new(),
            Vec::new(),
        );
        let results = found.schematic.as_option().expect("results");
        let spans: Vec<&proto::Line> = results.lines.iter().filter(|l| l.label == "span").collect();
        assert_eq!(spans.len(), 1, "{spans:?}");
        assert!(
            spans[0].refused.contains("is recorded in mA and in uA"),
            "{}",
            spans[0].refused
        );
        let (_, gain) = line(&found, "gain");
        assert!(crate::results::line_errors(results, gain).is_empty());
        let words = crate::summary::render(&found);
        assert!(said(&words, "gain").ends_with("; pass"), "{words}");
        assert!(said(&words, "span").contains("; ERROR: "), "{words}");
    }

    #[test]
    fn an_expectations_key_is_none_of_its_tests_labels() {
        // Two each({...}) of "{}_budget" and a third of "{}_budget-0":
        // three keys, none another's, as no label holds `#`.
        let spec = derived_spec(
            "swing := greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\")",
            "                at_most(each({\"first\": q(\"1 dB\")}), swing, label = \"{}_budget\"),\n                at_most(each({\"second\": q(\"2 dB\")}), swing, label = \"{}_budget\"),\n                at_most(each({\"third\": q(\"3 dB\")}), swing, label = \"{}_budget-0\"),\n",
        );
        let found = view(spec, Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let test = found
            .tests
            .iter()
            .find(|t| t.name == "response")
            .expect("response");
        let keys: Vec<String> = (0..3)
            .map(|i| crate::results::expectation_key(test, i))
            .collect();
        assert_eq!(keys, ["#0", "#1", "{}_budget-0"]);
        let mut data = String::new();
        crate::results_html::json(&found, &mut data, false);
        for key in &keys {
            assert_eq!(
                data.matches(&format!("\"{key}\":{{\"m\"")).count(),
                1,
                "{key}"
            );
        }
    }

    /// The tests' spec with a test `coupled` of two supplies, the given
    /// expectations, beside a bound of a farad's greatest over the supply,
    /// and its check after layout, whose block's `inp` has `aggressors`, of
    /// `measurements` and `errors`.
    fn coupled(
        expect: &str,
        aggressors: &[&str],
        measurements: Vec<Measurement>,
        errors: Vec<TestError>,
    ) -> proto::BenchView {
        coupled_reading(
            "            derived = [bound := greatest(q(\"1 fF\") * condition().supply_scale, over = \"supply\")],\n",
            expect,
            aggressors,
            measurements,
            errors,
        )
    }

    /// `coupled`, its test's measures and derived values `reads` in place
    /// of its bound's.
    fn coupled_reading(
        reads: &str,
        expect: &str,
        aggressors: &[&str],
        measurements: Vec<Measurement>,
        errors: Vec<TestError>,
    ) -> proto::BenchView {
        let spec: &'static str = Box::leak(
            SPEC.replace(
                "        \"area\": test(",
                &format!(
                    "        \"coupled\": test(\n            conditions = supplies(1.0, 1.1),\n{reads}            expect = [\n{expect}            ],\n        ),\n        \"area\": test("
                ),
            )
            .into_boxed_str(),
        );
        let mut after = check(Netlist::EXTRACTED, "amp_0_extracted", [33.5, 29.0, 32.0]);
        after.reports[0].measurements.extend(measurements);
        after.reports[0].errors.extend(errors);
        let mut block = spec_fixtures::BlockUnderTest::default();
        block.coupling.insert(
            "inp".into(),
            spec_fixtures::Coupling {
                aggressors: aggressors
                    .iter()
                    .map(|net| {
                        (
                            (*net).to_string(),
                            quantity_rust_proto::ledare::Quantity {
                                value: Some(1e-16),
                                unit: Some("F".into()),
                                ..Default::default()
                            },
                        )
                    })
                    .collect(),
                ..Default::default()
            },
        );
        after.block_under_test = Some(block);
        made_of(spec, None, Some(after)).expect("a view")
    }

    /// The group error of `coupled`'s expectation at `expectation`, its
    /// one group of both supplies.
    fn coupled_error(label: &str, expectation: i32) -> TestError {
        TestError {
            test: "test_coupled".into(),
            message: "its bound gives no value".into(),
            label: label.into(),
            group_conditions: vec![0, 1],
            expectation: Some(expectation),
            ..Default::default()
        }
    }

    /// `view`'s extracted lines of `coupled`, each its label, row id, key,
    /// whether a cell measured, and its groups that erred.
    fn coupled_rows(view: &proto::BenchView) -> Vec<(String, String, String, bool, usize)> {
        view.extracted
            .as_option()
            .expect("results")
            .lines
            .iter()
            .filter(|l| l.test == "coupled")
            .map(|l| {
                (
                    l.label.clone(),
                    l.row.clone(),
                    l.key.clone().unwrap_or_default(),
                    l.cells.iter().any(|c| c.measured),
                    crate::results::erred_groups(l).len(),
                )
            })
            .collect()
    }

    #[test]
    fn a_reader_of_a_grouped_each_s_limit_alone_opens_its_first_row() {
        // A grouped each over the aggressors into inp, whose bound alone
        // reads the gain, its one group erred: the gain's reader opens its
        // first row, coupling_clk, though every row's label is its own.
        let found = coupled_reading(
            "            measures = [gain := bench().gain],\n            derived = [highest := greatest(gain.high, over = \"supply\"), bound := highest * q(\"1 fF/V\")],\n",
            "                at_most(each(layout().coupling[\"inp\"]), bound, label = \"coupling_{}\"),\n",
            &["clk", "out"],
            Vec::new(),
            vec![coupled_error("coupling_{}", 0)],
        );
        let rows: Vec<(String, String)> = coupled_rows(&found)
            .into_iter()
            .map(|(label, row, ..)| (label, row))
            .collect();
        assert_eq!(
            rows,
            [
                ("coupling_clk".to_string(), String::new()),
                ("coupling_out".to_string(), String::new())
            ]
        );
        let test = found
            .tests
            .iter()
            .find(|t| t.name == "coupled")
            .expect("coupled");
        assert_eq!(test.expectations[0].limit_only, ["gain"]);
        let reader = found
            .measurements
            .iter()
            .flat_map(|m| m.readers.iter())
            .find(|r| r.test == "coupled" && r.measure == "gain")
            .expect("the gain's reader");
        assert_eq!(reader.expectations, ["coupling_{}"]);
        assert_eq!(reader.rows, ["coupling_clk"]);
    }

    #[test]
    fn a_grouped_errors_rows_are_its_own_beside_a_measured_line_of_one_label() {
        // A bound at each supply labelled coupling_clk, measured, beside a
        // grouped each over the aggressors into inp, coupling_{}, whose one
        // group erred: the measured line keeps its cells, and the grouped
        // expectation's rows, clk's and out's, err apart, each its own.
        let at = |vdd: f64, value: f64| {
            let mut m = crate::testing::measured("coupled", "coupling_clk", "tt", 27.0, value, 0.0);
            m.unit = "fF".into();
            m.condition.as_option_mut().expect("a condition").vdd = MessageField::some(q(vdd, "V"));
            m.limit = MessageField::some(Limit {
                kind: Some(limit::Kind::AtMost(2.0)),
                ..Default::default()
            });
            m.margin = 2.0 - value;
            m
        };
        let measured = vec![at(1.8, 1.0), at(1.8 * 1.1, 1.1)];
        let found = coupled(
            "                at_most(each(layout().coupling[\"inp\"]), bound, label = \"coupling_{}\"),\n                at_most(q(\"1 fF\") * condition().supply_scale, q(\"2 fF\"), label = \"coupling_clk\"),\n",
            &["clk", "out"],
            measured.clone(),
            vec![coupled_error("coupling_{}", 0)],
        );
        let rows = coupled_rows(&found);
        assert_eq!(
            rows,
            [
                (
                    "coupling_clk".into(),
                    "#0.3.clk".into(),
                    "clk".into(),
                    false,
                    1
                ),
                ("coupling_out".into(), String::new(), "out".into(), false, 1),
                ("coupling_clk".into(), "#1".into(), String::new(), true, 0),
            ]
        );
        let words = crate::summary::render(&found);
        let said: Vec<&str> = words
            .lines()
            .filter(|l| l.starts_with("  coupled/"))
            .collect();
        assert!(
            said.iter()
                .any(|l| l.starts_with("  coupled/coupling_clk:") && l.contains("ERROR")),
            "{words}"
        );
        assert!(
            said.iter()
                .any(|l| l.starts_with("  coupled/coupling_clk:") && l.ends_with("; pass")),
            "{words}"
        );
        let mut data = String::new();
        crate::results_html::json(&found, &mut data, false);
        assert!(data.contains("\"r\":\"#0.3.clk\""), "row ids in the data");
        assert!(data.contains("\"r\":\"#1\""), "row ids in the data");
    }

    #[test]
    fn a_grouped_each_of_no_keys_errs_its_template_row() {
        // The aggressors into inp, none: the run finds no key, and the
        // grouped each's error stands on its template's row.
        let found = coupled(
            "                at_most(each(layout().coupling[\"inp\"]), bound, label = \"coupling_{}\"),\n",
            &[],
            Vec::new(),
            vec![coupled_error("coupling_{}", 0)],
        );
        assert_eq!(
            coupled_rows(&found),
            [("coupling_{}".into(), String::new(), String::new(), false, 1)]
        );
        let words = crate::summary::render(&found);
        assert!(
            words
                .lines()
                .any(|l| l.starts_with("  coupled/coupling_{}:") && l.contains("ERROR")),
            "{words}"
        );
    }

    #[test]
    fn two_failed_expectations_of_one_template_keep_a_row_of_each_key_each() {
        // Two grouped each over the aggressors into inp, both coupling_{},
        // both erred: a row of each key of each, four, each its own id.
        let found = coupled(
            "                at_most(each(layout().coupling[\"inp\"]), bound, label = \"coupling_{}\"),\n                at_least(each(layout().coupling[\"inp\"]), bound * 0, label = \"coupling_{}\"),\n",
            &["clk", "out"],
            Vec::new(),
            vec![
                coupled_error("coupling_{}", 0),
                coupled_error("coupling_{}", 1),
            ],
        );
        let rows: Vec<(String, String, String)> = coupled_rows(&found)
            .into_iter()
            .map(|(label, row, key, _, erred)| {
                assert_eq!(erred, 1, "{label}");
                (label, row, key)
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("coupling_clk".into(), "#0.3.clk".into(), "clk".into()),
                ("coupling_out".into(), "#0.3.out".into(), "out".into()),
                ("coupling_clk".into(), "#1.3.clk".into(), "clk".into()),
                ("coupling_out".into(), "#1.3.out".into(), "out".into()),
            ]
        );
        let words = crate::summary::render(&found);
        assert_eq!(
            words.matches("  coupled/coupling_clk:").count(),
            2,
            "{words}"
        );
        let keys = crate::results_html::keys(&found);
        assert!(
            keys.contains(&"result:coupled/#1.3.clk".to_string()),
            "{keys:?}"
        );
    }

    #[test]
    fn a_view_without_results_names_a_shared_labels_rows_by_their_ids() {
        // Two spreads under one label, span, and the gain: without results,
        // the spreads' rows are named by their ids, the gain's by its label,
        // as the page's benchRows names them.
        let spec = spec(
            "",
            "                at_least(amplitude_db(gain.gain), r().min_gain, label = \"gain\", doc = \"In dB.\"),\n                at_most(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"3 dB\"), label = \"span\"),\n                at_least(greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\"), q(\"0.5 dB\"), label = \"span\"),\n",
        );
        let found = made_of(spec, None, None).expect("a view");
        let test = found
            .tests
            .iter()
            .find(|t| t.name == "response")
            .expect("response");
        let names: Vec<String> = crate::results_html::bench_rows(test)
            .into_iter()
            .map(|row| row.name)
            .collect();
        assert_eq!(names, ["gain", "#1", "#2"]);
        let keys = crate::results_html::keys(&found);
        assert!(keys.contains(&"result:response/#2".to_string()), "{keys:?}");
        // Their limits' accounts by their expectations' keys, apart from
        // rows' names, which a key that only the run knows may write so;
        // the gain's by its label, its row's name.
        let limits = crate::live::limits(&found).into_string();
        for found in [
            "data-limit=\"response/gain\"",
            "data-limit-of=\"response/#1\"",
            "data-limit-of=\"response/#2\"",
        ] {
            assert!(limits.contains(found), "{found} {limits}");
        }
        assert!(!limits.contains("data-limit=\"response/#"), "{limits}");
    }

    #[test]
    fn a_view_without_results_lists_its_rows_and_their_names_in_the_spec_order() {
        // Two spans and a label "1", which a script's object would order
        // first: the server lists the rows, the spans by their ids, "1" last
        // as the spec has it, and the selection names them alike.
        let spec = spec(
            "",
            "                at_least(amplitude_db(gain.gain), q(\"1 dB\"), label = \"span\"),\n                at_least(amplitude_db(gain.gain), q(\"2 dB\"), label = \"span\"),\n                at_least(amplitude_db(gain.gain), q(\"3 dB\"), label = \"1\"),\n",
        );
        let found = made_of(spec, None, None).expect("a view");
        let mut data = String::new();
        crate::results_html::json(&found, &mut data, false);
        assert!(
            data.contains("\"br\":[[\"#0\",\"#0\",-1],[\"#1\",\"#1\",-1],[\"1\",\"1\",-1]]"),
            "{}",
            &data[data.find("\"br\"").unwrap_or(0)..][..200.min(data.len())]
        );
        let keys = crate::results_html::keys(&found);
        let rows: Vec<&String> = keys
            .iter()
            .filter(|k| k.starts_with("result:response/") && !k.contains('@'))
            .collect();
        assert_eq!(
            rows,
            [
                "result:response/#0",
                "result:response/#1",
                "result:response/1"
            ]
        );
        // Only a test whose names or order need it lists its rows.
        assert_eq!(data.matches("\"br\":").count(), 1);
        // A measure's readers link each expectation's row by its name.
        let readers: Vec<(&[String], &[String])> = found
            .measurements
            .iter()
            .flat_map(|m| m.readers.iter())
            .filter(|r| r.test == "response")
            .map(|r| (r.expectations.as_slice(), r.rows.as_slice()))
            .collect();
        assert_eq!(
            readers,
            [(
                &["span".to_string(), "span".to_string(), "1".to_string()][..],
                &["#0".to_string(), "#1".to_string(), "1".to_string()][..]
            )]
        );
        // Of a test of no shared label, none, as before.
        assert!(
            found
                .measurements
                .iter()
                .flat_map(|m| m.readers.iter())
                .filter(|r| r.test != "response")
                .all(|r| r.rows.is_empty())
        );
    }

    /// The tests' spec with `response`'s expectations `expect`, beside its
    /// gain, measured from `bench().unread` as `alternate`, and of `spread`
    /// the spread of the gain over temperature at each corner.
    fn two_measures(spread: bool, expect: &str) -> &'static str {
        let derived = if spread {
            "            derived = [spread := greatest(amplitude_db(gain.gain), over = \"temperature\", per = \"corner\")],\n"
        } else {
            ""
        };
        Box::leak(
            spec("", expect)
                .replace(
                    "            measures = [gain := bench().gain],\n",
                    &format!("            measures = [gain := bench().gain, alternate := bench().unread],\n{derived}"),
                )
                .into_boxed_str(),
        )
    }

    /// The links of `view`'s readers of the measure `measure` of
    /// `response`: each expectation's label and the row that its link
    /// opens.
    fn links(view: &proto::BenchView, measure: &str) -> Vec<(String, String)> {
        let reader = view
            .measurements
            .iter()
            .flat_map(|m| m.readers.iter())
            .find(|r| r.test == "response" && r.measure == measure)
            .expect("the reader");
        reader
            .expectations
            .iter()
            .enumerate()
            .map(|(j, label)| (label.clone(), reader.rows.get(j).unwrap_or(label).clone()))
            .collect()
    }

    #[test]
    fn a_measure_that_a_limit_alone_reads_is_the_expectations_and_its_members() {
        // A floor of the gain's spread, which the limit alone reads, and
        // each({...}) of constants under the same limit: each, each member
        // too, reads the gain, and the gain's reader links each, the
        // template its first member, as its label names no row.
        let spec = two_measures(
            true,
            "                at_most(q(\"1 dB\"), spread, label = \"floor\"),\n                at_most(each({\"a\": q(\"1 dB\"), \"b\": q(\"2 dB\")}), spread, label = \"floor_{}\"),\n",
        );
        let found = made_of(spec, None, None).expect("a view");
        let test = found
            .tests
            .iter()
            .find(|t| t.name == "response")
            .expect("response");
        let floor = &test.expectations[0];
        assert_eq!(floor.measures, ["gain"]);
        let each = &test.expectations[1];
        assert_eq!(each.measures, ["gain"]);
        for member in &each.members {
            assert_eq!(member.measures, ["gain"], "{}", member.key);
        }
        assert_eq!(
            links(&found, "gain"),
            [
                ("floor".to_string(), "floor".to_string()),
                ("floor_{}".to_string(), "floor_a".to_string())
            ]
        );
    }

    #[test]
    fn a_label_of_other_expectations_in_the_two_checks_is_a_row_of_each() {
        // Two spreads of one member, span_a: the check before layout
        // measured the first's, the one after the second's, against another
        // limit. Each check has span_a once, yet they are two rows, each
        // its own id, never paired.
        let spec = two_measures(
            true,
            "                at_most(each({\"a\": spread}), q(\"3 dB\"), label = \"span_{}\"),\n                at_most(each({\"a\": spread}), q(\"2 dB\"), label = \"span_{}\"),\n",
        );
        let keyed = |expectation: i32, bound: f64| {
            let mut m = of(
                spread("span_a", "tt", 1.8, &[0, 1], 1.0, bound),
                expectation,
            );
            m.group.as_option_mut().expect("a group").key = "a".into();
            m
        };
        let mut before = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        before.reports[0].measurements = vec![keyed(0, 3.0)];
        before.reports[0].expectations = vec![summary("span_a", &[keyed(0, 3.0)])];
        let mut after = check(Netlist::EXTRACTED, "amp_0_extracted", [33.5, 29.0, 32.0]);
        after.reports[0].measurements = vec![keyed(1, 2.0)];
        after.reports[0].expectations = vec![summary("span_a", &[keyed(1, 2.0)])];
        let found = made_of(spec, Some(before), Some(after)).expect("a view");
        let rows = |results: &proto::Results| -> Vec<(String, String)> {
            results
                .lines
                .iter()
                .filter(|l| l.test == "response")
                .map(|l| (l.label.clone(), l.row.clone()))
                .collect()
        };
        let schematic = found.schematic.as_option().expect("results");
        let extracted = found.extracted.as_option().expect("results");
        assert_eq!(
            rows(schematic),
            [
                ("span_a".to_string(), "#0.1.a".to_string()),
                ("span_{}".to_string(), "#1".to_string())
            ]
        );
        assert_eq!(
            rows(extracted),
            [
                ("span_{}".to_string(), "#0".to_string()),
                ("span_a".to_string(), "#1.1.a".to_string())
            ]
        );
        for a in schematic.lines.iter().filter(|l| l.test == "response") {
            for b in extracted.lines.iter().filter(|l| l.test == "response") {
                assert!(!crate::results::same_row(a, b), "{} {}", a.row, b.row);
            }
        }
        let keys = crate::results_html::keys(&found);
        for key in ["result:response/#0.1.a", "result:response/#1.1.a"] {
            assert!(keys.contains(&key.to_string()), "{keys:?}");
        }
    }

    #[test]
    fn a_readers_link_opens_the_member_that_reads_its_measure() {
        // Two limit_{}, the first of a, of the gain, and b, of the
        // alternate gain, the second of c, of the gain: the alternate's
        // reader opens b, the gain's a and c.
        let spec = two_measures(
            false,
            "                at_least(each({\"a\": amplitude_db(gain.gain), \"b\": amplitude_db(alternate.gain)}), r().min_gain, label = \"limit_{}\"),\n                at_least(each({\"c\": amplitude_db(gain.gain)}), r().min_gain, label = \"limit_{}\"),\n",
        );
        let found = made_of(spec, None, None).expect("a view");
        assert_eq!(
            links(&found, "alternate"),
            [("limit_{}".to_string(), "limit_b".to_string())]
        );
        assert_eq!(
            links(&found, "gain"),
            [
                ("limit_{}".to_string(), "limit_a".to_string()),
                ("limit_{}".to_string(), "limit_c".to_string())
            ]
        );
        // Of a check that holds b's row alone of the first, the gain's
        // reader opens it, the first's one row there.
        let mut before = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        let b = measured("response", "limit_b", "tt", -40.0, 40.0, 10.0);
        before.reports[0].measurements = vec![b.clone()];
        before.reports[0].expectations = vec![summary("limit_b", &[b])];
        let found = made_of(spec, Some(before), None).expect("a view");
        assert_eq!(
            links(&found, "alternate"),
            [("limit_{}".to_string(), "limit_b".to_string())]
        );
        assert_eq!(
            links(&found, "gain"),
            [
                ("limit_{}".to_string(), "limit_b".to_string()),
                ("limit_{}".to_string(), "limit_{}".to_string())
            ]
        );
    }

    #[test]
    fn a_readers_link_opens_a_row_of_a_shared_label_by_its_id() {
        // A member v_a of the gain beside a scalar v_a of the alternate
        // gain: both rows are named by their ids, and each reader opens its
        // own.
        let spec = two_measures(
            false,
            "                at_least(each({\"a\": amplitude_db(gain.gain)}), r().min_gain, label = \"v_{}\"),\n                at_least(amplitude_db(alternate.gain), r().min_gain, label = \"v_a\"),\n",
        );
        let found = made_of(spec, None, None).expect("a view");
        assert_eq!(
            links(&found, "gain"),
            [("v_{}".to_string(), "#0.0".to_string())]
        );
        assert_eq!(
            links(&found, "alternate"),
            [("v_a".to_string(), "#1".to_string())]
        );
        // Of a test whose rows' labels are their own, its links stay its
        // labels, a template's naming none, as before.
        let spec = two_measures(
            false,
            "                at_least(each({\"a\": amplitude_db(gain.gain), \"b\": amplitude_db(alternate.gain)}), r().min_gain, label = \"w_{}\"),\n",
        );
        let found = made_of(spec, None, None).expect("a view");
        assert!(
            found
                .measurements
                .iter()
                .flat_map(|m| m.readers.iter())
                .all(|r| r.rows.is_empty())
        );
    }

    #[test]
    fn the_command_line_resolves_a_shared_labels_row_and_its_worst_as_the_page_does() {
        // coupling_clk's measured line, #1, beside the grouped error's rows:
        // @worst is its own worst, and its limit's account is its own
        // expectation's, by its key.
        let at = |vdd: f64, value: f64| {
            let mut m = crate::testing::measured("coupled", "coupling_clk", "tt", 27.0, value, 0.0);
            m.unit = "fF".into();
            m.condition.as_option_mut().expect("a condition").vdd = MessageField::some(q(vdd, "V"));
            m.limit = MessageField::some(Limit {
                kind: Some(limit::Kind::AtMost(2.0)),
                ..Default::default()
            });
            m.margin = 2.0 - value;
            m
        };
        let found = coupled(
            "                at_most(each(layout().coupling[\"inp\"]), bound, label = \"coupling_{}\"),\n                at_most(q(\"1 fF\") * condition().supply_scale, q(\"2 fF\"), label = \"coupling_clk\"),\n",
            &["clk", "out"],
            vec![at(1.8, 1.0), at(1.8 * 1.1, 1.1)],
            vec![coupled_error("coupling_{}", 0)],
        );
        let measured = found
            .extracted
            .as_option()
            .expect("results")
            .lines
            .iter()
            .find(|l| l.test == "coupled" && l.row == "#1")
            .expect("the measured line");
        let worst = measured.worst;
        assert!(worst >= 0);
        assert_eq!(
            crate::select::resolve(&found, "result:coupled/#1@worst"),
            Ok(format!("result:coupled/#1@{worst}"))
        );
        assert_eq!(
            crate::select::resolve(&found, "coupled/#0.3.clk"),
            Ok("result:coupled/#0.3.clk".to_string())
        );
        // Each row's account by its own name or its expectation's key.
        let limits = crate::live::limits(&found).into_string();
        assert!(
            limits.contains("data-limit=\"coupled/coupling_clk\""),
            "{limits}"
        );
        assert!(
            limits.contains("data-limit=\"coupled/coupling_{}\""),
            "{limits}"
        );
        assert_eq!(measured.expectation, "coupling_clk");
    }
}
