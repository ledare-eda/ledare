// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The texts of a wiring ablation's figures (ablation_tables.rs), of calls and
//! figures written here.

use std::collections::BTreeMap;

use spec_fixtures::conditions::Condition;
use spec_runner::compile::WiringAblation;
use spec_wiring_cases::Case;

use super::super::{CallRow, FigureRow, calls_table};
use super::{MOST_ELEMENTS, file_name, texts};
use crate::calls::Call;
use waveforms_table::Values;

/// A case, its name and the capacitance that it takes out, in fF.
fn case(name: &str, femtofarads: Option<f64>) -> Case {
    Case {
        ablation: (name != "all wiring").then(|| WiringAblation {
            case: name.to_string(),
            ..Default::default()
        }),
        farads: femtofarads.map(|size| size * 1e-15),
    }
}

/// The cases of two classes of capacitance and two nets' resistance.
fn cases() -> Vec<Case> {
    vec![
        case("all wiring", None),
        case("no wiring", Some(8.6)),
        case("C", Some(8.6)),
        case("R", None),
        case("C vdd|vss", Some(6.0899)),
        case("C outn+outp|outn+outp", Some(2.51)),
        case("R clk", None),
        case("R outn+outp", None),
    ]
}

/// What a case gave of a figure.
#[derive(Clone, Copy)]
enum Gave {
    Is(f64, &'static str),
    Number(f64),
    Boolean(bool),
    Text(&'static str),
    /// A quantity that its type left unset.
    Unset,
    /// No row of the field, as of a shorter list.
    Nothing,
    /// Nothing, as the call was refused with these words.
    Refused(&'static str),
}
use Gave::{Boolean, Is, Nothing, Number, Refused, Text, Unset};

fn picoseconds(values: [f64; 8]) -> [Gave; 8] {
    values.map(|value| Is(value * 1e-12, "s"))
}

const SLOW: [f64; 8] = [927.3, 626.3, 628.8, 923.3, 927.31, 791.6, 927.3, 923.2];

/// The files of the measure `m`'s figures, each its field and what each case
/// gave of it at each condition, of `cases`, under `head`.
fn files(
    head: &[&str],
    cases: &[Case],
    figures: &[(&str, Vec<[Gave; 8]>)],
) -> BTreeMap<String, String> {
    let mut calls = Vec::new();
    let mut rows = Vec::new();
    for index in 0..figures[0].1.len() {
        for sample in 0..cases.len() {
            let id = format!("q/{index}/m/{sample}");
            let condition = Condition {
                temperature_c: [125.0, -40.0][index],
                corner: "ss".to_string(),
                passive_corner: "tt".to_string(),
                supply_scale: 1.0,
                ..Default::default()
            };
            let mut error = None;
            for (field, gave) in figures {
                let (kind, value, unit, text) = match gave[index][sample] {
                    Is(value, unit) => ("quantity", Some(value), Some(unit), None),
                    Number(value) => ("number", Some(value), None, None),
                    Boolean(value) => ("boolean", Some(f64::from(u8::from(value))), None, None),
                    Text(text) => ("string", None, None, Some(text)),
                    Unset => ("quantity", None, None, None),
                    Nothing => continue,
                    Refused(why) => {
                        error = Some(why.to_string());
                        continue;
                    }
                };
                rows.push(FigureRow {
                    query: "q".to_string(),
                    call: id.clone(),
                    field: field.to_string(),
                    kind,
                    value,
                    unit: unit.map(str::to_string),
                    text: text.map(str::to_string),
                });
            }
            let call = Call {
                id,
                test: "q".to_string(),
                index,
                measure: "m".to_string(),
                sample,
                written: condition.clone(),
                simulated: condition,
                seed: None,
            };
            calls.push((call, error, &cases[sample]));
        }
    }
    let calls: Vec<CallRow> = (calls.iter())
        .map(|(call, error, case)| CallRow {
            case: Some(*case),
            ..CallRow::of_call("q", call, true, true, error.clone())
        })
        .collect();
    let head: Vec<String> = head.iter().map(|line| line.to_string()).collect();
    texts(&head, &calls.iter().collect::<Vec<_>>(), &rows).expect("the texts")
}

/// The one file of a figure `delay` of one condition.
fn delay(gave: [Gave; 8]) -> String {
    let mut found = files(&[], &cases(), &[("delay", vec![gave])]);
    assert_eq!(found.keys().collect::<Vec<_>>(), ["delay.txt"]);
    found.remove("delay.txt").expect("the file")
}

#[test]
fn a_figures_table_has_each_kind_by_the_size_of_its_effect() {
    let found = files(
        &[
            "extracted wiring reduced, from 176 nodes to 35",
            "every case keeps the resistance of cm",
        ],
        &cases(),
        &[("cycles[1].decision_time", vec![picoseconds(SLOW)])],
    );
    assert_eq!(
        found["cycles.1.decision_time.txt"],
        "\
cycles[1].decision_time
extracted wiring reduced, from 176 nodes to 35
every case keeps the resistance of cm

corner ss, passive corner tt, 125 degC, supply 1 of the nominal
  case                    takes out     figure   change
  no wiring                  8.6 fF   626.3 ps   -301.0
  all wiring                          927.3 ps
taken out of all wiring:
  C                          8.6 fF   628.8 ps   -298.5
  C outn+outp|outn+outp     2.51 fF   791.6 ps   -135.7
  C vdd|vss                 6.09 fF   927.3 ps      0.0
  R                                   923.3 ps     -4.0
  R outn+outp                         923.2 ps     -4.1
  R clk                               927.3 ps      0.0
the classes add up to: C -135.7 of -298.5, R -4.1 of -4.0
"
    );
}

#[test]
fn a_case_that_failed_comes_last_with_why_and_its_kind_has_no_sum() {
    let mut gave = picoseconds(SLOW);
    // What a type's program answers of one that raises.
    gave[5] = Refused(
        r#"Traceback (most recent call last):
  File "_main/ledare/spec/measurements/program.py", line 318, in _respond
    result = measurement_type.extract(
             ^^^^^^^^^^^^^^^^^^^^^^^^^
  File "_main/ledare/spec/measurements/analysis.py", line 71, in crossing
    raise ValueError(f"the signal never crosses {level:g} ({direction})")
ValueError: the signal never crosses 0.2475 (rising)
"#,
    );
    let found = delay(gave);
    let (_, rows) = found.split_once("taken out of all wiring:").unwrap();
    assert_eq!(
        rows,
        "
  C                          8.6 fF   628.8 ps   -298.5
  C vdd|vss                 6.09 fF   927.3 ps      0.0
  R                                   923.3 ps     -4.0
  R outn+outp                         923.2 ps     -4.1
  R clk                               927.3 ps      0.0
couldn't be measured:
  C outn+outp|outn+outp     2.51 fF   refused: ValueError: the signal never crosses 0.2475 (rising)
the classes add up to: R -4.1 of -4.0
the classes of C have no sum, as C outn+outp|outn+outp has no figure
"
    );
}

#[test]
fn without_a_figure_of_all_wiring_there_are_values_and_no_differences() {
    let mut gave = picoseconds(SLOW);
    gave[0] = Refused("no decision");
    assert_eq!(
        delay(gave),
        "\
delay

corner ss, passive corner tt, 125 degC, supply 1 of the nominal
  case                    takes out     figure
  no wiring                  8.6 fF   626.3 ps
taken out of all wiring, which has no figure, so that there are no changes:
  C                          8.6 fF   628.8 ps
  C vdd|vss                 6.09 fF   927.3 ps
  C outn+outp|outn+outp     2.51 fF   791.6 ps
  R                                   923.3 ps
  R clk                               927.3 ps
  R outn+outp                         923.2 ps
couldn't be measured:
  all wiring                          refused: no decision
"
    );
    // Of one that was measured and left the figure unset, too.
    gave[0] = Unset;
    let found = delay(gave);
    assert!(found.contains("\n  all wiring                             unset\ntaken out of all wiring, which has no figure, "), "{found}");
    assert!(!found.contains("add up"), "{found}");
}

#[test]
fn an_unset_figure_says_so_and_its_kind_has_no_sum() {
    let mut gave = picoseconds(SLOW);
    gave[7] = Unset;
    let found = delay(gave);
    assert!(
        found.ends_with(
            "
  R                                   923.3 ps     -4.0
  R clk                               927.3 ps      0.0
  R outn+outp                            unset
the classes add up to: C -135.7 of -298.5
the classes of R have no sum, as R outn+outp has no figure
"
        ),
        "{found}"
    );
}

/// The rows of the one file of `gave`, from its headings on.
fn rows(gave: [Gave; 8]) -> String {
    let found = delay(gave);
    let (_, rows) = found.split_once("of the nominal").expect("a condition");
    rows.to_string()
}

#[test]
fn an_infinite_figure_beside_a_finite_one_is_the_largest_effect() {
    let mut gave = picoseconds(SLOW);
    gave[4] = Is(f64::INFINITY, "s");
    assert_eq!(
        rows(gave),
        "
  case                    takes out     figure   change
  no wiring                  8.6 fF   626.3 ps   -301.0
  all wiring                          927.3 ps
taken out of all wiring:
  C                          8.6 fF   628.8 ps   -298.5
  C vdd|vss                 6.09 fF     inf ps     +inf
  C outn+outp|outn+outp     2.51 fF   791.6 ps   -135.7
  R                                   923.3 ps     -4.0
  R outn+outp                         923.2 ps     -4.1
  R clk                               927.3 ps      0.0
the classes add up to: R -4.1 of -4.0
the classes of C have no sum, as C vdd|vss is infinite
"
    );
    gave[4] = Is(f64::NEG_INFINITY, "s");
    let found = rows(gave);
    assert!(
        found.contains("  C vdd|vss                 6.09 fF    -inf ps     -inf\n"),
        "{found}"
    );
}

#[test]
fn a_finite_figure_is_the_finding_where_all_wiring_is_infinite() {
    let mut gave = [Is(f64::INFINITY, "s"); 8];
    gave[1] = Is(1.157e-9, "s");
    gave[4] = Is(1.923e-9, "s");
    gave[5] = Is(1.814e-9, "s");
    assert_eq!(
        rows(gave),
        "
  case                    takes out     figure   change
  no wiring                  8.6 fF   1.157 ns     -inf
  all wiring                            inf ns
taken out of all wiring, whose figure is inf: a change of -inf takes it below inf, the lowest first, and no change leaves it inf:
  C                          8.6 fF     inf ns
  C outn+outp|outn+outp     2.51 fF   1.814 ns     -inf
  C vdd|vss                 6.09 fF   1.923 ns     -inf
  R                                     inf ns
  R clk                                 inf ns
  R outn+outp                           inf ns
the classes have no sum, as all wiring is infinite
"
    );
    // A level of 0, of which the highest are the farthest from it.
    let mut gave = [Is(f64::NEG_INFINITY, "dB"); 8];
    gave[4] = Is(-3.0, "dB");
    gave[5] = Is(2.0, "dB");
    let found = rows(gave);
    let (_, found) = found.split_once("whose figure is ").expect("the heading");
    let lines: Vec<&str> = found.lines().collect();
    assert_eq!(
        lines[0],
        "-inf: a change of +inf takes it above -inf, the highest first, and no change leaves it -inf:"
    );
    assert!(
        lines[2].starts_with("  C outn+outp|outn+outp") && lines[3].starts_with("  C vdd|vss"),
        "{found}"
    );
}

#[test]
fn a_nan_is_no_figure() {
    let mut gave = picoseconds(SLOW);
    gave[4] = Is(f64::NAN, "s");
    let found = rows(gave);
    assert!(
        found.contains("  C outn+outp|outn+outp     2.51 fF   791.6 ps   -135.7\n  C vdd|vss                 6.09 fF        nan\n")
            && found.ends_with("\nthe classes of C have no sum, as C vdd|vss has no figure\n"),
        "{found}"
    );
    gave[0] = Is(f64::NAN, "s");
    let found = rows(gave);
    assert!(
        found.contains("all wiring, which has no figure, so"),
        "{found}"
    );
    assert!(
        !found.contains("sum") && !found.contains("change\n"),
        "{found}"
    );
}

#[test]
fn a_list_of_more_than_a_hundred_elements_has_one_file() {
    let lists = |count: usize| {
        let mut figures: Vec<(String, Vec<[Gave; 8]>)> = Vec::new();
        for at in 0..count {
            for field in [
                format!("time[{at}]"),
                format!("traces[1].points[{at}].level"),
                format!("at[\"d[{at}]\"]"),
            ] {
                figures.push((field, vec![picoseconds(SLOW)]));
            }
        }
        let figures: Vec<_> = (figures.iter())
            .map(|(f, gave)| (&**f, gave.clone()))
            .collect();
        files(&["note"], &cases(), &figures)
    };
    assert_eq!(lists(MOST_ELEMENTS).len(), 300);
    let found = lists(101);
    // A map's keys that hold a bracket are no list's.
    assert_eq!(found.len(), 2 + 101);
    assert!(found.contains_key("at.d.100.txt"));
    let said = |field: &str| {
        format!(
            "{field}\n101 elements, too many for a table each: they are in figures.arrow, as the fields that start with {field}[\n"
        )
    };
    assert_eq!(found["time.txt"], said("time"));
    assert_eq!(found["traces.1.points.txt"], said("traces[1].points"));
}

#[test]
fn a_long_lists_count_is_of_each_case_that_was_measured() {
    // One whose list has no element has a figure beside it, and one that was refused
    // none.
    let counted = |last: Gave| {
        let fields: Vec<String> = (0..150).map(|at| format!("time[{at}]")).collect();
        let mut some = picoseconds(SLOW);
        some[7] = last;
        let mut figures = vec![("delay", vec![picoseconds(SLOW)])];
        if let Refused(_) = last {
            figures = vec![("delay", vec![some])];
        }
        figures.extend(fields.iter().map(|field| (&**field, vec![some])));
        let found = files(&[], &cases(), &figures);
        found["time.txt"]
            .lines()
            .nth(1)
            .expect("its count")
            .to_string()
    };
    assert!(counted(Nothing).starts_with("0 to 150 elements, "));
    assert!(counted(Refused("no decision")).starts_with("150 elements, "));
}

#[test]
fn a_figure_that_no_prefix_suits_has_an_exponent() {
    let mut gave = [Number(1.6169634e-11); 8];
    gave[4] = Number(1.5e-11);
    gave[5] = Number(f64::INFINITY);
    let found = rows(gave);
    for line in [
        "  all wiring                          1.6170e-11\n",
        "  C outn+outp|outn+outp     2.51 fF          inf          +inf\n",
        "  C vdd|vss                 6.09 fF   1.5000e-11   -0.1170e-11\n",
        "  R clk                               1.6170e-11    0.0000e-11\n",
    ] {
        assert!(found.contains(line), "{found}");
    }
    let found = rows([Number(2.5e12); 8]);
    assert!(
        found.contains("  all wiring                          2.500e+12\n"),
        "{found}"
    );
    // Digits that can be read stay.
    let found = rows([Number(0.00012345); 8]);
    assert!(
        found.contains("  all wiring                          0.0001234\n"),
        "{found}"
    );
}

#[test]
fn a_figure_that_is_no_number_has_values_alone() {
    let mut decided = [Boolean(true); 8];
    decided[1] = Boolean(false);
    assert_eq!(
        delay(decided),
        "\
delay

corner ss, passive corner tt, 125 degC, supply 1 of the nominal
  case                    takes out   figure
  no wiring                  8.6 fF    false
  all wiring                            true
taken out of all wiring:
  C                          8.6 fF     true
  C vdd|vss                 6.09 fF     true
  C outn+outp|outn+outp     2.51 fF     true
  R                                     true
  R clk                                 true
  R outn+outp                           true
"
    );
    let found = delay([Text("latched"); 8]);
    assert!(
        found.contains(
            "\n  all wiring                          latched\ntaken out of all wiring:\n"
        ),
        "{found}"
    );
}

#[test]
fn each_condition_has_its_table() {
    let cold = picoseconds([500.0, 400.0, 410.0, 499.0, 500.0, 450.0, 500.0, 499.0]);
    let found = files(&[], &cases(), &[("delay", vec![picoseconds(SLOW), cold])]);
    let tables: Vec<&str> = found["delay.txt"].split("\n\n").collect();
    assert_eq!(tables.len(), 3);
    assert_eq!(tables[0], "delay");
    for (table, starts, ends) in [
        (
            tables[1],
            "corner ss, passive corner tt, 125 degC, ",
            "C -135.7 of -298.5, R -4.1 of -4.0",
        ),
        (
            tables[2],
            "corner ss, passive corner tt, -40 degC, ",
            "C -50 of -90, R -1 of -1\n",
        ),
    ] {
        assert!(
            table.starts_with(starts) && table.ends_with(ends),
            "{table}"
        );
    }
}

#[test]
fn a_tables_decimals_show_its_effects() {
    // A small effect of a large figure.
    let mut gave = [Is(10.02963e-6, "A"); 8];
    gave[1] = Is(10.02881e-6, "A");
    gave[7] = Is(10.029629e-6, "A");
    let found = delay(gave);
    assert!(found.contains("10.0288100 uA   -0.0008200\n"), "{found}");
    assert!(found.contains("10.0296290 uA   -0.0000010\n"), "{found}");
    // Counts have none, and a figure that nothing changes few.
    let found = delay([1.0, 1.0, 1.0, 1.0, 1.0, 12.0, 1.0, 1.0].map(Number));
    assert!(found.contains("2.51 fF       12      +11\n"), "{found}");
    let mut gave = [Is(0.123456, "V"); 8];
    // The solver's noise.
    gave[3] = Is(0.123456 + 1e-12, "V");
    let found = delay(gave);
    assert!(
        found.contains("  all wiring                          123.5 mV\n"),
        "{found}"
    );
    assert!(
        found.contains("add up to: C 0.0 of 0.0, R 0.0 of 0.0\n"),
        "{found}"
    );
}

#[test]
fn a_file_is_named_by_its_field_and_fields_of_one_name_share_it() {
    assert_eq!(
        file_name("cycles[1].decision_time"),
        "cycles.1.decision_time.txt"
    );
    assert_eq!(file_name("voltages[\"X1/mid\"]"), "voltages.X1.mid.txt");
    assert_eq!(file_name("at[\"outn+outp\"]"), "at.outn+outp.txt");
    let gave = || vec![picoseconds(SLOW)];
    let found = files(
        &["note"],
        &cases(),
        &[("at[\"X1/mid\"]", gave()), ("at[\"X1.mid\"]", gave())],
    );
    assert_eq!(found.len(), 1);
    let text = &found["at.X1.mid.txt"];
    assert!(
        text.starts_with("at[\"X1.mid\"]\nnote\n\ncorner ss, "),
        "{text}"
    );
    assert!(
        text.contains(" of -4.0\n\nat[\"X1/mid\"]\nnote\n\ncorner ss, "),
        "{text}"
    );
}

#[test]
fn a_calls_row_has_its_case_only_in_a_look_with_an_ablation() {
    let call = Call {
        id: "q/0/m/0".to_string(),
        test: "q".to_string(),
        index: 0,
        measure: "m".to_string(),
        sample: 0,
        written: Condition::default(),
        simulated: Condition::default(),
        seed: None,
    };
    let row = |case| CallRow {
        case,
        ..CallRow::of_call("q", &call, true, true, None)
    };
    let columns = |rows: &[CallRow]| {
        let table = calls_table(rows).expect("calls.arrow");
        let of_ablation = |name: &str| name.starts_with("wiring_ablation");
        (table.columns.into_iter())
            .filter(|column| of_ablation(&column.name))
            .collect::<Vec<_>>()
    };
    assert_eq!(columns(&[row(None)]), []);
    let (whole, resistance) = (case("C", Some(8.6)), case("R clk", None));
    let [name, size] = &columns(&[row(None), row(Some(&whole)), row(Some(&resistance))])[..] else {
        panic!("two columns");
    };
    assert_eq!(name.name, "wiring_ablation");
    let named = [None, Some("C"), Some("R clk")].map(|name| name.map(str::to_string));
    assert_eq!(name.values, Values::Strings(named.to_vec()));
    assert_eq!(size.name, "wiring_ablation_capacitance");
    assert_eq!(size.values, Values::Numbers(vec![None, whole.farads, None]));
    assert_eq!(
        size.metadata,
        [("ledare.waveforms.unit".to_string(), "F".to_string())]
    );
}
