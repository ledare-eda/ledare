// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The block's electromigration configuration of made-up limits, as
//! sky130A's are: a 90 °C column of a metal and a via, its licon
//! unlimited, and estimates of a 125 °C column, which the pool's planning
//! reads, and of licon's figures. fill_electromigration_parity_test.py
//! holds the program to answers.py's file of the PDKs' own.

use super::*;

use std::path::Path;

use buffa::{EnumValue, Inline};
use estimate_part_rust_proto::ledare::estimate_part::Fills;
use estimate_part_rust_proto::ledare::{Basis, Firmness};
use exceptions_rust_proto::ledare::TakenEstimates;
use pdk_rust_proto::ledare::electromigration::Answer;
use pdk_rust_proto::ledare::{
    CurrentLimit, CurrentLimits, DescriptorSignoff, ElectromigrationRules,
};
use quantity_rust_proto::ledare::Quantity;

fn amps(value: f64, unit: &str) -> MessageField<Quantity, Inline<Quantity>> {
    MessageField::some(Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    })
}

fn limit(layer: &str, unidirectional: f64, unit: &str) -> CurrentLimit {
    CurrentLimit {
        layer: layer.to_string(),
        unidirectional: amps(unidirectional, unit),
        ..Default::default()
    }
}

fn column(celsius: f64, limits: Vec<CurrentLimit>) -> CurrentLimits {
    CurrentLimits {
        temperature: amps(celsius, "degC"),
        limits,
        ..Default::default()
    }
}

fn limits(columns: Vec<CurrentLimits>, unlimited: &[&str]) -> Electromigration {
    Electromigration {
        answer: Some(Answer::Limits(Box::new(ElectromigrationRules {
            columns,
            unlimited: unlimited.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The PDK's limits: m1 and via at 90 °C, licon unlimited.
fn own() -> Electromigration {
    let mut found = limits(
        vec![column(
            90.0,
            vec![limit("m1", 1.0, "mA/um"), limit("via", 0.2, "mA")],
        )],
        &["licon"],
    );
    found.source = "a tech LEF".to_string();
    found
}

fn estimate(name: &str, electromigration: Electromigration) -> EstimatePart {
    EstimatePart {
        name: name.to_string(),
        phrase: "a phrase".to_string(),
        missing: "what is missing".to_string(),
        basis: EnumValue::from(Basis::OTHER_PDK_FORMULA),
        firmness: EnumValue::from(Firmness::ROUGH),
        source: "a source".to_string(),
        fills: Some(Fills::Signoff(Box::new(DescriptorSignoff {
            electromigration: MessageField::some(electromigration),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Ledare's 125 °C column, 0.374 of the hottest's.
fn at_125c() -> EstimatePart {
    estimate(
        "estimated_electromigration_at_125c",
        limits(
            vec![column(
                125.0,
                vec![limit("m1", 0.374, "mA/um"), limit("via", 0.0748, "mA")],
            )],
            &[],
        ),
    )
}

/// licon's figures at 90 °C and 125 °C.
fn licon() -> EstimatePart {
    estimate(
        "estimated_licon_electromigration",
        limits(
            vec![
                column(90.0, vec![limit("licon", 0.1, "mA")]),
                column(125.0, vec![limit("licon", 0.05, "mA")]),
            ],
            &[],
        ),
    )
}

fn columns(found: &Electromigration) -> Vec<(f64, Vec<String>)> {
    columns_of(found)
        .iter()
        .map(|c| {
            (
                celsius(c).unwrap(),
                c.limits.iter().map(|l| l.layer.clone()).collect(),
            )
        })
        .collect()
}

fn none() -> (BTreeSet<String>, BTreeMap<String, f64>) {
    (BTreeSet::new(), BTreeMap::new())
}

#[test]
fn no_estimate_leaves_the_limits_as_they_are() {
    let (declined, overrides) = none();
    let found = take("p", &own(), &[], &[], &declined, &overrides).unwrap();
    assert_eq!(found.own.as_option(), Some(&own()));
    assert_eq!(found.answers.as_option(), Some(&own()));
    assert!(found.fills.is_empty());
    assert!(found.planned.is_empty());
}

#[test]
fn a_taken_column_and_licons_figures_fill_the_limits() {
    let (declined, overrides) = none();
    let found = take("p", &own(), &[at_125c()], &[licon()], &declined, &overrides).unwrap();
    assert_eq!(
        columns(&found.answers),
        vec![
            (90.0, vec!["m1".into(), "via".into(), "licon".into()]),
            (125.0, vec!["m1".into(), "via".into(), "licon".into()]),
        ]
    );
    let Some(Answer::Limits(rules)) = &found.answers.answer else {
        panic!("limits");
    };
    assert!(rules.unlimited.is_empty());
    assert_eq!(
        found
            .fills
            .iter()
            .map(|f| (f.estimate.as_str(), f.figure.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("estimated_electromigration_at_125c", "125 °C"),
            ("estimated_licon_electromigration", "90 °C: licon"),
            ("estimated_licon_electromigration", "125 °C: licon"),
        ]
    );
    assert_eq!(found.planned.len(), 1);
    let column = &found.planned[0];
    assert_eq!(column.estimate, "estimated_electromigration_at_125c");
    assert!(!column.declined);
    assert_eq!(
        column.derating.as_option().and_then(|q| q.value),
        Some(0.374)
    );
    assert!(column.uncovered.is_empty());
}

#[test]
fn a_declined_column_fills_nothing_and_its_licon_figure_holds_nothing() {
    let declined: BTreeSet<String> = ["estimated_electromigration_at_125c".to_string()].into();
    let found = take(
        "p",
        &own(),
        &[at_125c()],
        &[licon()],
        &declined,
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(
        columns(&found.answers),
        vec![(90.0, vec!["m1".into(), "via".into(), "licon".into()])]
    );
    assert!(found.planned[0].declined);
    assert!(!found.planned[0].derating.is_set());
    assert_eq!(
        found.planned[0]
            .uncovered
            .iter()
            .map(|q| q.value)
            .collect::<Vec<_>>(),
        vec![Some(125.0)]
    );
}

#[test]
fn a_blocks_own_figure_derates_the_hottest_column() {
    let overrides: BTreeMap<String, f64> =
        [("estimated_electromigration_at_125c".to_string(), 0.5)].into();
    let found = take("p", &own(), &[at_125c()], &[], &BTreeSet::new(), &overrides).unwrap();
    let hot = &columns_of(&found.answers)[1];
    assert_eq!(
        hot.limits[0]
            .unidirectional
            .as_option()
            .and_then(|q| q.value),
        Some(0.5)
    );
    assert_eq!(
        hot.limits[1]
            .unidirectional
            .as_option()
            .and_then(|q| q.value),
        Some(0.1)
    );
    // Ledare's derating, whatever the block's own figure.
    assert_eq!(
        found.planned[0].derating.as_option().and_then(|q| q.value),
        Some(0.374)
    );
}

#[test]
fn refuses_a_hotter_figure_looser_than_a_cooler_ones() {
    let loose = estimate(
        "estimated_licon_electromigration",
        limits(
            vec![
                column(90.0, vec![limit("licon", 0.1, "mA")]),
                column(125.0, vec![limit("licon", 0.2, "mA")]),
            ],
            &[],
        ),
    );
    let (declined, overrides) = none();
    let err = take("p", &own(), &[at_125c()], &[loose], &declined, &overrides).unwrap_err();
    assert_eq!(
        err,
        "estimated_licon_electromigration gives electromigration: 125 °C: licon a \
         unidirectional of 0.2, looser than its 0.1 at 90 °C: a limit falls with temperature, \
         so a hotter column holds no wire or cut more loosely than a cooler one"
    );
}

#[test]
fn refuses_a_figure_that_the_pdk_gives_and_a_declined_or_overridden_stranger() {
    let mine = estimate(
        "estimated_m1",
        limits(vec![column(90.0, vec![limit("m1", 2.0, "mA/um")])], &[]),
    );
    let (declined, overrides) = none();
    let err = take("p", &own(), &[], &[mine], &declined, &overrides).unwrap_err();
    assert_eq!(
        err,
        "estimated_m1 gives electromigration: 90 °C: m1, a layer that the PDK limits: an \
         estimate fills only figures that it leaves out, and the PDK's own figure always wins"
    );
    let declined: BTreeSet<String> = ["estimated_other".to_string()].into();
    let err = take("p", &own(), &[at_125c()], &[], &declined, &BTreeMap::new()).unwrap_err();
    assert!(
        err.starts_with("estimated_other is no estimate that the run loaded"),
        "{err}"
    );
}

#[test]
fn reads_a_taken_files_declines_and_figures_once_each() {
    let taken = TakenEstimates {
        declined: vec!["a".to_string()],
        overridden: vec![exceptions_rust_proto::ledare::TakenEstimate {
            estimate: "b".to_string(),
            value: 0.5,
            ..Default::default()
        }],
        ..Default::default()
    };
    let path = Path::new("t.binpb");
    let (declined, overrides) = taken_of(Some(path), Some(&taken.encode_to_vec())).unwrap();
    assert_eq!(declined, ["a".to_string()].into());
    assert_eq!(overrides, [("b".to_string(), 0.5)].into());
    let twice = TakenEstimates {
        declined: vec!["a".to_string(), "a".to_string()],
        ..Default::default()
    };
    assert_eq!(
        taken_of(Some(path), Some(&twice.encode_to_vec())).unwrap_err(),
        "t.binpb takes a more than once"
    );
    assert_eq!(taken_of(None, None).unwrap(), none());
}
