//! A line's expectation, an `each` member's, and the tightness rule's order.

use measurement_rust_proto::ledare::Measurement;

use crate::curves::kept_conditions;
use crate::proto;
use crate::results::{decibel_percent, ratio_of, tightest, tightest_first, tightness};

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
    // The report's relative margin where it has one.
    assert_eq!(
        tightness(&measured("Hz", 5.0, Some(0.25)), "V/V"),
        Some((0.25, false))
    );
    // Of a gain, an amplitude's ratio: 20 log10; of a power's, 10 log10,
    // as the quantities' library converts a level.
    let (amplitude, db) = tightness(&measured("dB", 0.5656, None), "V/V").unwrap();
    assert!(db && (amplitude - (10f64.powf(0.5656 / 20.0) - 1.0)).abs() < 1e-12);
    let (power, _) = tightness(&measured("dB", 3.0, None), "W/W").unwrap();
    assert!((power - (10f64.powf(0.3) - 1.0)).abs() < 1e-12);
    // A level against a stated reference is of its reference's ratio;
    // plain dB of the field's, else of an amplitude's.
    assert_eq!(ratio_of("dBm", None), "W/W");
    assert_eq!(ratio_of("dBV", None), "V/V");
    assert_eq!(ratio_of("dB", Some("W/W")), "W/W");
    assert_eq!(ratio_of("dB", Some("Hz")), "V/V");
    assert_eq!(ratio_of("dB", None), "V/V");
    // Neither: no tightness, which ranks after those that have one.
    assert_eq!(tightness(&measured("V", 0.1, None), "V/V"), None);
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

// A Monte Carlo line's samples: which of the report's figures stand on
// their axis, and the samples of a member of a collection.
mod samples {
    use std::sync::Arc;

    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::reflect::{DynamicMessage, Value as Field};
    use spec_format::model::Expression;

    use crate::results::{member_path, sample_axis};
    use crate::testing::{descriptors, message, quantity};

    fn axis(text: &str) -> &'static str {
        let expression = Expression {
            text: text.into(),
            ..Default::default()
        };
        sample_axis(&spec_format::tree(&expression, true).expect("an expression"))
    }

    #[test]
    fn the_reports_figures_stand_on_the_samples_axis_only_of_four_forms() {
        // A bare mean and its magnitude stand on the axis; a spread, alone
        // or times a number, stands either side of the samples' mean.
        assert_eq!(axis("mean(offsets.offset)"), "mean");
        assert_eq!(axis("abs(mean(offsets.offset))"), "abs");
        assert_eq!(axis("sigma(offsets.offset)"), "spread");
        assert_eq!(axis("3 * sigma(offsets.offset)"), "spread");
        assert_eq!(axis("sigma(offsets.offset) * 3"), "spread");
        // Any other: no line, as a 3 mV limit of `mean(x) - 5 mV` belongs
        // at 8 mV of x, where the report's figures don't say so.
        assert_eq!(axis("mean(offsets.offset) - q(\"5 mV\")"), "");
        assert_eq!(axis("2 * mean(offsets.offset)"), "");
        assert_eq!(axis("abs(sigma(offsets.offset))"), "");
        assert_eq!(axis("-3 * sigma(offsets.offset)"), "");
        assert_eq!(axis("sigma(offsets.offset) / 2"), "");
        assert_eq!(axis("sigma(offsets.offset) + sigma(offsets.gain)"), "");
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
            of(1).error.starts_with("its result doesn't decode: "),
            "{}",
            of(1).error
        );
        // A type's error: what it raised, never its traceback.
        assert_eq!(of(2).error, "ValueError: no gain");
        assert_eq!(
            of(3).error,
            "no type's descriptors hold ledare.nothing.Unknown"
        );
        // The nominal test's call, which the pool didn't extract.
        let nominal = returned
            .iter()
            .find(|r| r.test == "nominal")
            .expect("its call");
        assert_eq!(nominal.error, "the pool extracted no result of it");
    }

    #[test]
    fn a_statistics_samples_are_each_samples_figure_and_a_failed_sample_says_which() {
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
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
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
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

    /// A check whose report holds `codes`' lines `labels`, and whose pool
    /// extracted each sample's three codes' linearity.
    fn codes_check(labels: &[(&str, f64)]) -> crate::results::Check {
        let mut found = check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]);
        for (label, value) in labels {
            let mut m = crate::testing::measured("codes", label, "tt", 27.0, *value, 0.0);
            m.unit = "1".into();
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
    fn judged_field_accepts_bare_each_and_every_and_refuses_expressions() {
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
            judged_field(&exp("every(curve.current_budget)", &["curve"])),
            Some(JudgedField::Every("curve", "current_budget".into()))
        );
        assert_eq!(
            judged_field(&exp("every(weights.dnl_magnitude[1:])", &["weights"])),
            Some(JudgedField::Every("weights", "dnl_magnitude".into()))
        );
        assert_eq!(
            judged_field(&exp("every(weights.dnl_magnitude[:16])", &["weights"])),
            Some(JudgedField::Every("weights", "dnl_magnitude".into()))
        );
        assert_eq!(
            judged_field(&exp("each(cycles.cycles[1:-1].energy)", &["cycles"])),
            Some(JudgedField::Each("cycles", "cycles.energy".into()))
        );
        // Expressions, bare slices, single-element indexing, stepped slices,
        // double slices, malformed paths, unknown measures and layout hooks are refused.
        for bad in [
            "each(3 * sigma(curves.linearity))",
            "each(threshold_sensitivity(cases.linearity))",
            "each(curve.a + curve.b)",
            "each(curve.a) + each(curve.b)",
            "each(curve.a[0])",
            "each(curve.outputs[\"outa\"].low)",
            "curve.a[0]",
            "weights.dnl_magnitude[1:]",
            "every(weights.dnl_magnitude[1:10:2])",
            "each(curve.a[1:].b[2:])",
            "each(curve.a[1:]x)",
            "each(curve..a)",
            "each(curve.a.)",
            "other.gain",
            "layout().area",
        ] {
            assert_eq!(
                judged_field(&exp(bad, &["curve", "curves", "cases", "weights"])),
                None,
                "{bad}"
            );
        }
    }
}
