//! That the runner's report of each of the OTA's twelve checks, of ota,
//! ota_fast and ota_low_offset on both PDKs, before layout and after it, is
//! the Python check's to the byte (proposals/measurements.md, step 5, MR
//! (c)): its measurements, their summaries and what it records beside them.
//! And that the comparison fails where the runner's report differs as a
//! runner that read its inputs wrong would write it: the low-offset OTA's
//! report on sky130A after layout, written in process from its check's
//! inputs as the report's action writes it, then from inputs with one figure
//! changed, one limit changed, one expectation dropped and two of a
//! population's cases swapped. And that a statistic divided by a quantity,
//! stated in its unit by `to(...)`, records there as Python's `.stated(...)`
//! does, and is refused without it.

use std::path::PathBuf;

use buffa::{EnumValue, Message, MessageField};
use expectations::recording::Expectation;
use expectations::statistics::sigma;
use expectations::values::Given;
use preparation_rust_proto::ledare::spec::Preparation;
use quantity_rust_proto::ledare::Quantity;
use spec_format::{FileDescriptorSet, MeasurementType};
use spec_report_rust_proto::ledare::SpecReport;
use spec_runner::BlockUnderTest;
use spec_runner::figures::Extracted;
use spec_runner::load::{Block, Loaded, Text, loaded};
use spec_runner::protocol;
use spec_runner::readback::Coefficients;
use spec_runner::report::{Check, report};
use spec_runner::results::Results;

/// The check whose report the tests write in process.
const CHECK: &str = "ota_low_offset_sky130A_postlayout";

fn runfile(path: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is in the runfiles"))
}

/// The file that the environment's `variable` names in the runfiles.
fn named(variable: &str) -> PathBuf {
    runfile(&std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set")))
}

fn read(path: PathBuf) -> Vec<u8> {
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The OTA's package's file `name` in the runfiles.
fn package_file(name: &str) -> PathBuf {
    runfile(&format!("_main/blocks/ota/{name}"))
}

/// Where the text of one report first differs from another's, the
/// runner's from the Python's, with the record of each in which it does:
/// a top-level field, and of a measurement or a summary its test and label;
/// none where they are the same bytes.
fn difference(runner: &str, python: &str) -> Option<String> {
    if runner == python {
        return None;
    }
    let (ours, theirs): (Vec<&str>, Vec<&str>) =
        (runner.lines().collect(), python.lines().collect());
    let line = ours
        .iter()
        .zip(&theirs)
        .position(|(a, b)| a != b)
        .unwrap_or(ours.len().min(theirs.len()));
    let shown = |lines: &[&str]| {
        lines
            .get(line)
            .map_or("its end".to_string(), |found| format!("{found:?}"))
    };
    Some(format!(
        "line {}: the runner writes {} in {}, the Python {} in {}",
        line + 1,
        shown(&ours),
        record(&ours, line),
        shown(&theirs),
        record(&theirs, line)
    ))
}

/// The top-level record of `lines` that holds its line `line`: its field,
/// and its first test and label.
fn record(lines: &[&str], line: usize) -> String {
    let line = line.min(lines.len().saturating_sub(1));
    let Some(start) = (0..=line).rev().find(|&at| !lines[at].starts_with(' ')) else {
        return "no record".to_string();
    };
    let field = lines[start].trim_end_matches(" {");
    let mut named = Vec::new();
    for found in lines[start + 1..]
        .iter()
        .take_while(|found| found.starts_with(' '))
    {
        for key in ["  test: ", "  label: "] {
            if let Some(value) = found.strip_prefix(key)
                && !named.iter().any(|(k, _)| *k == key)
            {
                named.push((key, value));
            }
        }
    }
    let named: Vec<String> = named
        .iter()
        .map(|(key, value)| format!("{}{value}", key.trim_start()))
        .collect();
    if named.is_empty() {
        field.to_string()
    } else {
        format!("{field} {{{}}}", named.join(" "))
    }
}

#[test]
fn every_report_is_the_python_checks_to_the_byte() {
    let checks = std::env::var("CHECKS").expect("CHECKS is set");
    let checks: Vec<&str> = checks.split_whitespace().collect();
    assert_eq!(checks.len(), 12, "the OTA's twelve checks");
    let mut differ = Vec::new();
    for check in checks {
        let runner = read(package_file(&format!("{check}_runner_report.txtpb")));
        let python = read(package_file(&format!("{check}_report_0.txtpb")));
        let runner = String::from_utf8(runner).expect("a report's text");
        let python = String::from_utf8(python).expect("a report's text");
        assert!(python.contains("measurements {"), "{check}: a report");
        if let Some(why) = difference(&runner, &python) {
            differ.push(format!("{check}: {why}"));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// What the report of `CHECK` is written from, as its action reads it.
struct Inputs {
    bench: String,
    spec: String,
    block: BlockUnderTest,
    descriptors: FileDescriptorSet,
    types: Vec<MeasurementType>,
    plan: Preparation,
    extracted: protocol::Responses,
}

fn decoded<M: Message>(variable: &str) -> M {
    M::decode_from_slice(&read(named(variable))).expect("a message")
}

fn inputs() -> Inputs {
    let types = [
        ("amplifier_offset", "AMPLIFIER_OFFSET"),
        ("amplifier_swing", "AMPLIFIER_SWING"),
        ("open_loop_response", "OPEN_LOOP_RESPONSE"),
        ("operating_point", "OPERATING_POINT"),
    ]
    .into_iter()
    .map(|(name, variable)| {
        MeasurementType::from_description(name, &read(named(variable))).expect("a description")
    })
    .collect();
    let text = |variable: &str| String::from_utf8(read(named(variable))).expect("a file's text");
    Inputs {
        bench: text("BENCH"),
        spec: text("SPEC"),
        block: decoded("BLOCK"),
        descriptors: decoded("DESCRIPTORS"),
        types,
        plan: decoded("PLAN"),
        extracted: decoded("EXTRACTED"),
    }
}

/// The bench and the spec of `inputs`, checked; or each diagnostic.
fn checked(inputs: &Inputs) -> Result<Loaded, Vec<String>> {
    loaded(
        Text {
            path: "ota.bench",
            text: &inputs.bench,
        },
        Text {
            path: "ota_low_offset.spec",
            text: &inputs.spec,
        },
        Block {
            block: inputs.block.clone(),
            descriptors: inputs.descriptors.clone(),
            parameters_type: "blocks.ota.OtaParameters".to_string(),
            requirements_type: "blocks.ota.OtaLowOffsetRequirements".to_string(),
            types: inputs.types.clone(),
        },
    )
}

/// The report of `inputs`, written in process as the report's action
/// writes it. Its check has no estimate of a finger's stress, so it reads
/// no session's result.
fn made(inputs: &Inputs) -> SpecReport {
    let checked = checked(inputs).expect("the bench and the spec check");
    let extracted = Extracted::new(checked.pool.clone(), &inputs.extracted).expect("extractions");
    let mut results = Results::new(Vec::new(), Vec::new(), &inputs.plan.combined);
    report(
        &Check {
            spec: &checked.spec,
            spec_file: &checked.spec_file,
            messages: &checked.messages,
            block: &checked.block,
            plan: &inputs.plan,
            extracted: &extracted,
            unsimulated: &[],
        },
        &mut results,
        &std::collections::BTreeMap::<String, Coefficients>::new(),
    )
    .expect("a report")
}

/// The report of `inputs` in the text format.
fn written(inputs: Inputs) -> String {
    reports::text_format::spec_report(&made(&inputs))
}

/// The Python check's report of `CHECK`.
fn python() -> String {
    String::from_utf8(read(package_file(&format!("{CHECK}_report_0.txtpb")))).expect("a report")
}

/// `inputs` with the extractions of the calls `a` and `b` swapped.
fn swapped(mut inputs: Inputs, a: &str, b: &str) -> Inputs {
    let at = |id: &str| {
        inputs
            .extracted
            .responses
            .iter()
            .position(|response| response.id == id)
            .unwrap_or_else(|| panic!("no call {id}"))
    };
    let (a, b) = (at(a), at(b));
    let outcome = inputs.extracted.responses[a].outcome.take();
    inputs.extracted.responses[a].outcome = inputs.extracted.responses[b].outcome.take();
    inputs.extracted.responses[b].outcome = outcome;
    inputs
}

/// `inputs` with `from` in the spec replaced by `to`, once.
fn edited(mut inputs: Inputs, from: &str, to: &str) -> Inputs {
    assert_eq!(
        inputs.spec.matches(from).count(),
        1,
        "{from:?} is in the spec once"
    );
    inputs.spec = inputs.spec.replace(from, to);
    inputs
}

/// Fails unless the report of `inputs` differs from the Python's in a
/// record that names each of `named`.
fn differs(inputs: Inputs, named: &[&str]) {
    let why = difference(&written(inputs), &python()).expect("the reports differ");
    for name in named {
        assert!(why.contains(name), "{why} names {name}");
    }
}

#[test]
fn the_report_written_in_process_is_the_actions() {
    let action = read(package_file(&format!("{CHECK}_runner_report.txtpb")));
    assert_eq!(
        written(inputs()),
        String::from_utf8(action).expect("a report")
    );
}

#[test]
fn a_changed_figure_is_found() {
    // The gain at the first condition, its type's result at the second's.
    let changed = swapped(
        inputs(),
        "frequency_response/0/dc_gain/0",
        "frequency_response/1/dc_gain/0",
    );
    differs(changed, &["test_frequency_response", "dc_gain"]);
}

#[test]
fn a_changed_limit_is_found() {
    let changed = edited(inputs(), "0.2,", "0.25,");
    differs(changed, &["test_operating_point", "supply_current"]);
}

#[test]
fn a_dropped_measurement_is_found() {
    let line =
        "at_least(loop.phase_margin, requirements.min_phase_margin, label = \"phase_margin\"),";
    differs(edited(inputs(), line, ""), &["phase_margin"]);
}

#[test]
fn two_swapped_cases_are_found() {
    // Two of the gradients' sixteen cases, a threshold's gradient along x of
    // the NMOS fingers and of the PMOS fingers, as a reader of the wrong
    // polarity's would give them. (Swapping a case with its opposite sign
    // negates the part odd in it, which the worst over the direction
    // doesn't see: the report is the same, as it should be.)
    let changed = swapped(inputs(), "gradient/0/offsets/0", "gradient/0/offsets/4");
    differs(changed, &["test_gradient", "offset_per_threshold_gradient"]);
    let negated = swapped(inputs(), "gradient/0/offsets/0", "gradient/0/offsets/1");
    assert_eq!(difference(&written(negated), &python()), None);
}

/// The expectation of the low-offset OTA's offset, its spread over a
/// volt, which `to(...)` states in V/V, or doesn't.
const RATIO: &str = r#"at_most(sigma(offsets.offset) / q("1 V"), q("1 V/V"), label = "ratio"),"#;

/// The spec's last expectation of its offset, after which `RATIO` is added.
const OFFSET_MEAN: &str = "label = \"offset_mean\",\n                ),";

#[test]
fn a_statistic_over_a_quantity_records_in_the_unit_that_to_states() {
    let stated = RATIO.replace(
        r#"sigma(offsets.offset) / q("1 V")"#,
        r#"to(sigma(offsets.offset) / q("1 V"), "V/V")"#,
    );
    let inputs = edited(
        inputs(),
        OFFSET_MEAN,
        &format!("{OFFSET_MEAN}\n                {stated}"),
    );
    let found = made(&inputs);
    let ratio = found
        .measurements
        .iter()
        .find(|m| m.label == "ratio")
        .expect("the ratio's measurement");
    // As Python's `(sigma(offsets) / Quantity(1 V)).stated("V/V")`.
    let loaded = checked(&inputs).expect("it checks");
    let extracted = Extracted::new(loaded.pool.clone(), &inputs.extracted).expect("extractions");
    let samples: Vec<Quantity> = (0..100)
        .map(|sample| {
            let path = ["offset".to_string()];
            let (value, _) = extracted
                .figure(&format!("offset/0/offsets/{sample}"), "offsets", &path)
                .expect("a sample's offset");
            Quantity {
                value: Some(value.value),
                unit: Some(value.unit),
                ..Default::default()
            }
        })
        .collect();
    let one = |value: f64, unit: &str| Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    };
    let estimate = sigma(&samples, None)
        .and_then(|s| s.divided(&one(1.0, "V")))
        .and_then(|s| s.stated("V/V"))
        .expect("an estimate");
    let expected = Expectation::new(
        "ratio",
        false,
        vec![(String::new(), Given::Statistic(estimate.0))],
        EnumValue::default(),
    )
    .and_then(|stated| stated.at_most(&one(1.0, "V/V")))
    .expect("a limit")
    .record()
    .expect("a measurement");
    let mut ratio = ratio.clone();
    assert_eq!(ratio.unit, "V/V");
    ratio.test.clear();
    ratio.condition = MessageField::none();
    assert_eq!(ratio, expected);
    // Without to(...), the checker refuses it, saying what to write.
    let unstated = edited(
        inputs,
        OFFSET_MEAN,
        &format!("{OFFSET_MEAN}\n                {RATIO}"),
    );
    let Err(refused) = checked(&unstated) else {
        panic!("a statistic over a quantity, unstated, is refused");
    };
    let first: Vec<&str> = refused
        .iter()
        .map(|error| error.lines().next().unwrap_or_default())
        .collect();
    assert_eq!(
        first,
        [
            "ota_low_offset.spec:112:25: a statistic divided by a quantity is an estimate of a number, whose unit the spec states: write the value as to(..., \"V/V\")"
        ]
    );
}
