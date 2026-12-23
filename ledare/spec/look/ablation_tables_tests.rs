// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The texts of a wiring ablation's figures (ablation_tables.rs), of calls and
//! figures written here.

use std::collections::BTreeMap;

use spec_fixtures::conditions::Condition;
use spec_runner::compile::WiringAblation;
use spec_wiring_cases::Case;

use super::super::{CallRow, FigureRow, calls_table};
use super::{file_name, texts};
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
    /// Nothing, as the call was refused with these words.
    Refused(&'static str),
}
use Gave::{Boolean, Is, Number, Refused, Text, Unset};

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
  no wiring                8.6 fF   626.3 ps   -301.0
  all wiring                        927.3 ps
taken out of all wiring:
  C                        8.6 fF   628.8 ps   -298.5
  C outn+outp|outn+outp   2.51 fF   791.6 ps   -135.7
  C vdd|vss               6.09 fF   927.3 ps      0.0
  R                                 923.3 ps     -4.0
  R outn+outp                       923.2 ps     -4.1
  R clk                             927.3 ps      0.0
the classes add up to: C -135.7 of -298.5, R -4.1 of -4.0
"
    );
}

#[test]
fn a_case_that_failed_comes_last_with_why_and_its_kind_has_no_sum() {
    let mut gave = picoseconds(SLOW);
    gave[5] = Refused("no decision\n  within the period");
    let found = delay(gave);
    let (_, rows) = found.split_once("taken out of all wiring:").unwrap();
    assert_eq!(
        rows,
        "
  C                        8.6 fF   628.8 ps   -298.5
  C vdd|vss               6.09 fF   927.3 ps      0.0
  R                                 923.3 ps     -4.0
  R outn+outp                       923.2 ps     -4.1
  R clk                             927.3 ps      0.0
couldn't be measured:
  C outn+outp|outn+outp   2.51 fF   refused: no decision within the period
the classes add up to: R -4.1 of -4.0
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
  no wiring                8.6 fF   626.3 ps
taken out of all wiring, which has no figure, so that there are no differences:
  C                        8.6 fF   628.8 ps
  C vdd|vss               6.09 fF   927.3 ps
  C outn+outp|outn+outp   2.51 fF   791.6 ps
  R                                 923.3 ps
  R clk                             927.3 ps
  R outn+outp                       923.2 ps
couldn't be measured:
  all wiring                        refused: no decision
"
    );
    // Of one that was measured and left the figure unset, too.
    gave[0] = Unset;
    let found = delay(gave);
    assert!(found.contains("\n  all wiring                           unset\ntaken out of all wiring, which has no figure, "), "{found}");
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
  R                                 923.3 ps     -4.0
  R clk                             927.3 ps      0.0
  R outn+outp                          unset
the classes add up to: C -135.7 of -298.5
"
        ),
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
  no wiring                8.6 fF   false
  all wiring                         true
taken out of all wiring:
  C                        8.6 fF    true
  C vdd|vss               6.09 fF    true
  C outn+outp|outn+outp   2.51 fF    true
  R                                  true
  R clk                              true
  R outn+outp                        true
"
    );
    let found = delay([Text("latched"); 8]);
    assert!(
        found.contains("\n  all wiring                        latched\ntaken out of all wiring:\n"),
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
    assert!(found.contains("2.51 fF   12   +11\n"), "{found}");
    let mut gave = [Is(0.123456, "V"); 8];
    // The solver's noise.
    gave[3] = Is(0.123456 + 1e-12, "V");
    let found = delay(gave);
    assert!(
        found.contains("  all wiring                        123.5 mV\n"),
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
