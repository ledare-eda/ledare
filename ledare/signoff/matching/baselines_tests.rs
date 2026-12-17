// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::{EnumValue, MessageField};
use matching_evidence_rust_proto::ledare::{
    MatchingPart, MatchingProvenance, MatchingRuleEvidence,
};
use matching_scope::{Drawn, Given};

use super::*;

const PDK: &str = "gf180mcuD";

fn drawn(name: &str, fingerprint: &str) -> Option<Drawn> {
    Some(Drawn {
        name: name.to_string(),
        fingerprint: fingerprint.to_string(),
    })
}

fn indexed(target: &str, cell: Option<Drawn>, children: &[&str]) -> Given {
    let children: Vec<String> = children.iter().map(|c| format!("@@//b:{c}")).collect();
    Given {
        source: format!("{target}_index.binpb"),
        index: matching_scope::index(&format!("@@//b:{target}"), PDK, cell, &children),
    }
}

/// P -> H, P -> L -> G and P -> U, H and G drawn, L and U without a
/// layout.
fn scope() -> Scope {
    Scope::of(
        PDK,
        &indexed("p", drawn("p", "fp"), &["h", "l", "u"]),
        &[
            indexed("h", drawn("h", "fh"), &[]),
            indexed("l", None, &["g"]),
            indexed("g", drawn("g", "fg"), &[]),
            indexed("u", None, &[]),
        ],
    )
    .unwrap()
}

fn digests() -> Provenance {
    Provenance {
        circuit: "c".to_string(),
        descriptor: "d".to_string(),
        configuration: "k".to_string(),
        coverage: "v".to_string(),
    }
}

/// Evidence of `target`'s cell `cell`, measured, of no group.
fn evidence(target: &str, cell: &str) -> MatchingEvidence {
    let given = digests();
    MatchingEvidence {
        format: FORMAT,
        target: format!("@@//b:{target}"),
        pdk: PDK.to_string(),
        cell: cell.to_string(),
        fingerprint: format!("f{cell}"),
        provenance: MessageField::some(MatchingProvenance {
            circuit: given.circuit,
            descriptor: given.descriptor,
            configuration: given.configuration,
            coverage: given.coverage,
            ..Default::default()
        }),
        outcome: EnumValue::from(matching_evidence::Outcome::MEASURED),
        ..Default::default()
    }
}

fn imported(evidence: MatchingEvidence) -> Imported {
    Imported {
        source: format!("{}.binpb", evidence.target.trim_start_matches("@@//b:")),
        evidence,
    }
}

fn refusal(given: &[Imported]) -> String {
    bound(PDK, &scope(), "@@//b:p", given).unwrap_err()
}

#[test]
fn a_direct_child_s_evidence_is_bound_to_its_target() {
    let found = bound(PDK, &scope(), "@@//b:p", &[imported(evidence("h", "h"))]).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found["@@//b:h"].source, "h.binpb");
    // Given twice alike, it is one.
    let twice = [imported(evidence("h", "h")), imported(evidence("h", "h"))];
    assert_eq!(bound(PDK, &scope(), "@@//b:p", &twice).unwrap().len(), 1);
    assert!(bound(PDK, &scope(), "@@//b:p", &[]).unwrap().is_empty());
}

#[test]
fn what_isn_t_evidence_is_refused_before_it_is_bound() {
    type Change = Box<dyn Fn(&mut MatchingEvidence)>;
    let cases: Vec<(Change, &str)> = vec![
        (
            Box::new(|e| e.format = 0),
            "h.binpb is no matching evidence of format 2: its format is 0",
        ),
        (
            Box::new(|e| e.target.clear()),
            "h.binpb is matching evidence of no target",
        ),
        (
            Box::new(|e| e.fingerprint.clear()),
            "h.binpb gives @@//b:h's matching evidence without its cell's name or its \
             fingerprint",
        ),
        (
            Box::new(|e| e.cell.clear()),
            "h.binpb gives @@//b:h's matching evidence without its cell's name or its \
             fingerprint",
        ),
        (
            Box::new(|e| e.pdk = "sky130A".to_string()),
            "h.binpb is @@//b:h's matching evidence on sky130A, not on gf180mcuD",
        ),
        (
            Box::new(|e| {
                e.outcome = EnumValue::from(matching_evidence::Outcome::OUTCOME_UNSPECIFIED)
            }),
            "h.binpb is @@//b:h's matching evidence of no outcome: neither measured without an \
             error nor failed with one",
        ),
        (
            Box::new(|e| e.error = "broken".to_string()),
            "h.binpb is @@//b:h's matching evidence of no outcome: neither measured without an \
             error nor failed with one",
        ),
        (
            Box::new(|e| e.outcome = EnumValue::from(matching_evidence::Outcome::FAILED)),
            "h.binpb is @@//b:h's matching evidence of no outcome: neither measured without an \
             error nor failed with one",
        ),
        (
            Box::new(|e| e.provenance = MessageField::none()),
            "h.binpb gives @@//b:h's matching evidence without what it was measured of",
        ),
        (
            Box::new(|e| e.provenance.as_option_mut().unwrap().coverage.clear()),
            "h.binpb gives @@//b:h's matching evidence without what it was measured of",
        ),
    ];
    for (change, why) in cases {
        let mut found = evidence("h", "h");
        change(&mut found);
        let mut given = imported(evidence("h", "h"));
        given.evidence = found;
        // Refused as itself before a later file's binding is read.
        let later = imported(evidence("x", "x"));
        assert_eq!(refusal(&[given, later]), why);
    }
    // A failed measurement with its error is evidence.
    let mut failed_found = evidence("h", "h");
    failed_found.outcome = EnumValue::from(matching_evidence::Outcome::FAILED);
    failed_found.error = "broken".to_string();
    let found = bound(PDK, &scope(), "@@//b:p", &[imported(failed_found)]).unwrap();
    assert_eq!(failed(&found["@@//b:h"].evidence), Some("broken"));
    assert_eq!(failed(&evidence("h", "h")), None);
}

#[test]
fn evidence_is_bound_to_a_direct_child_whose_index_names_its_cell() {
    let mut other = imported(evidence("h", "h"));
    other.source = "elsewhere/h.binpb".to_string();
    other.evidence.provenance.as_option_mut().unwrap().circuit = "c2".to_string();
    assert_eq!(
        refusal(&[imported(evidence("h", "h")), other]),
        "h.binpb and elsewhere/h.binpb are two matching evidences of @@//b:h that disagree"
    );
    // Below a target without a layout: no child of the report's.
    assert_eq!(
        refusal(&[imported(evidence("g", "g"))]),
        "g.binpb is the matching evidence of @@//b:g, which isn't a direct child of @@//b:p"
    );
    assert_eq!(
        refusal(&[imported(evidence("x", "x"))]),
        "x.binpb is the matching evidence of @@//b:x, which isn't a direct child of @@//b:p"
    );
    assert_eq!(
        refusal(&[imported(evidence("u", "u"))]),
        "u.binpb is matching evidence of @@//b:u, whose matching index names no layout"
    );
    let mut stale = evidence("h", "h");
    stale.fingerprint = "f0".to_string();
    assert_eq!(
        refusal(&[imported(stale)]),
        "h.binpb is stale: @@//b:h's matching evidence is of the cell h drawn as f0, but its \
         matching index names h drawn as fh"
    );
}

#[test]
fn evidence_measured_of_other_inputs_is_stale() {
    let given = imported(evidence("h", "h"));
    assert_eq!(fresh(&given, &digests()), Ok(()));
    let named = [
        ("circuit", "circuit"),
        ("descriptor", "descriptor"),
        ("configuration", "matching configuration"),
        ("coverage", "coverage"),
    ];
    for (field, words) in named {
        let mut expected = digests();
        match field {
            "circuit" => expected.circuit = "other".to_string(),
            "descriptor" => expected.descriptor = "other".to_string(),
            "configuration" => expected.configuration = "other".to_string(),
            _ => expected.coverage = "other".to_string(),
        }
        assert_eq!(
            fresh(&given, &expected),
            Err(format!(
                "h.binpb is stale: @@//b:h's matching evidence was measured of another {words} \
                 than this report's"
            ))
        );
    }
}

fn part(name: &str, amount: Option<matching_part::Amount>) -> MatchingPart {
    MatchingPart {
        name: name.to_string(),
        amount,
        ..Default::default()
    }
}

fn float(name: &str, value: f64) -> MatchingPart {
    part(name, Some(matching_part::Amount::FloatValue(value)))
}

fn rule(word: &str, passed: bool, parts: Vec<MatchingPart>) -> MatchingRuleEvidence {
    MatchingRuleEvidence {
        rule: word.to_string(),
        passed,
        parts,
        ..Default::default()
    }
}

/// The child's measurement of two groups: its own pair, by two rules, and
/// a group of instances below, unchecked.
fn measured_groups() -> MatchingEvidence {
    let mut found = evidence("h", "h");
    found.groups = vec![
        MatchingGroupEvidence {
            path: String::new(),
            module: "h".to_string(),
            level: "moderate".to_string(),
            members: vec!["M1".to_string(), "M2".to_string()],
            rules: vec![
                rule("proximity", false, vec![float("value", 3.0)]),
                MatchingRuleEvidence {
                    estimate: "estimated_matched_sizes".to_string(),
                    limit: 2.0,
                    ..rule(NON_MINIMUM_WORD, true, vec![float("value", 1.0)])
                },
                rule(
                    "same_contact_positions",
                    false,
                    vec![
                        float("value", 0.5),
                        part("count", Some(matching_part::Amount::IntValue(2))),
                    ],
                ),
            ],
            ..Default::default()
        },
        MatchingGroupEvidence {
            path: "X1".to_string(),
            module: "g".to_string(),
            level: "minimal".to_string(),
            members: vec!["XA".to_string(), "XB".to_string()],
            unchecked: "its members are instances, which have no rules yet".to_string(),
            ..Default::default()
        },
    ];
    found
}

const NON_MINIMUM_WORD: &str = crate::NON_MINIMUM;

fn expected_groups<'a>(members: &'a [String], others: &'a [String]) -> Vec<Expected<'a>> {
    vec![
        Expected {
            path: String::new(),
            module: "h",
            level: "moderate",
            members,
            unchecked: "",
            rules: vec!["proximity", NON_MINIMUM_WORD, "same_contact_positions"],
            inapplicable: Vec::new(),
            estimate: "estimated_matched_sizes",
            size_limit: Some(2.0),
            frame: None,
        },
        Expected {
            path: "X1".to_string(),
            module: "g",
            level: "minimal",
            members: others,
            unchecked: "its members are instances, which have no rules yet",
            rules: vec!["unit_devices"],
            inapplicable: Vec::new(),
            estimate: "estimated_matched_sizes",
            size_limit: Some(2.0),
            frame: None,
        },
    ]
}

#[test]
fn a_measurement_by_itself_holds_the_groups_placed() {
    let members = ["M1".to_string(), "M2".to_string()];
    let others = ["XA".to_string(), "XB".to_string()];
    let found = baseline(
        "h.binpb",
        &measured_groups(),
        &expected_groups(&members, &others),
    )
    .unwrap();
    assert_eq!(found.len(), 2);
    let contacts = &found[0].rules["same_contact_positions"];
    assert!(!contacts.passed);
    assert_eq!(
        contacts.parts,
        vec![
            ("value".to_string(), Part::Float(0.5)),
            ("count".to_string(), Part::Int(2)),
        ]
    );
    assert!(found[1].rules.is_empty());
}

#[test]
fn a_measurement_by_itself_of_other_groups_is_refused() {
    let members = ["M1".to_string(), "M2".to_string()];
    let others = ["XA".to_string(), "XB".to_string()];
    let swapped = ["M2".to_string(), "M1".to_string()];
    let refused = |change: &dyn Fn(&mut MatchingEvidence), expected: &[Expected]| {
        let mut found = measured_groups();
        change(&mut found);
        baseline("h.binpb", &found, expected).unwrap_err()
    };
    let expected = expected_groups(&members, &others);
    assert!(refused(&|e| e.groups[0].rules[1].limit = 3.0, &expected).contains("size limit"));
    assert!(
        refused(&|e| e.groups[0].rules[2].parts.truncate(1), &expected)
            .contains("invalid comparison parts")
    );
    assert!(
        refused(
            &|e| e.groups[0].rules[2].parts[1] = float("count", 2.0),
            &expected
        )
        .contains("invalid comparison parts")
    );
    assert_eq!(
        refused(
            &|e| {
                e.groups.pop();
            },
            &expected
        ),
        "h.binpb holds 1 groups, where the cell placed holds 2"
    );
    assert_eq!(
        refused(&|_| {}, &expected_groups(&swapped, &others)),
        "h.binpb doesn't hold the groups of the cell placed: it has M1+M2 of h (moderate) \
         where the cell has M2+M1 of h (moderate)"
    );
    assert_eq!(
        refused(&|e| e.groups[1].unchecked.clear(), &expected),
        "h.binpb doesn't hold the groups of the cell placed: it has X1/XA+XB of g (minimal) \
         where the cell has X1/XA+XB of g (minimal, unchecked)"
    );
    assert_eq!(
        refused(&|e| e.groups[1].frame = "X2".to_string(), &expected),
        "h.binpb measures X1/XA+XB of g along the axes of X2, which doesn't hold it"
    );
    assert_eq!(
        refused(&|e| e.groups[0].rules.truncate(1), &expected),
        "h.binpb measures M1+M2 of h by the rules proximity, not by proximity, \
         non_minimum_size, same_contact_positions"
    );
    assert_eq!(
        refused(
            &|e| e.groups[0].rules[0].namespace = "X1".to_string(),
            &expected
        ),
        "h.binpb names M1+M2 of h's proximity in X1, which doesn't hold it"
    );
    assert_eq!(
        refused(&|e| e.groups[0].rules[1].estimate.clear(), &expected),
        "h.binpb holds M1+M2 of h's non_minimum_size to the estimate \"\", not \
         \"estimated_matched_sizes\""
    );
    assert_eq!(
        refused(
            &|e| e.groups[0].rules[0].inapplicable = "why".to_string(),
            &expected
        ),
        "h.binpb doesn't measure M1+M2 of h's proximity, which applies to its devices"
    );
    let mut inapplicable = expected_groups(&members, &others);
    inapplicable[0].inapplicable = vec!["proximity"];
    assert_eq!(
        refused(&|_| {}, &inapplicable),
        "h.binpb measures M1+M2 of h's proximity, which doesn't apply to its devices"
    );
    assert_eq!(
        refused(
            &|e| e.groups[0].rules[2].parts.push(float("count", 1.0)),
            &expected
        ),
        "h.binpb names a part of M1+M2 of h's same_contact_positions count twice"
    );
    assert_eq!(
        refused(
            &|e| e.groups[0].rules[0].parts.push(float("", 1.0)),
            &expected
        ),
        "h.binpb names a part of M1+M2 of h's proximity by nothing"
    );
    assert_eq!(
        refused(&|e| e.groups[0].rules[0].parts[0].amount = None, &expected),
        "h.binpb gives M1+M2 of h's proximity the part value of no amount"
    );
}

/// Of a scope, a group's frame is the one that the report derives, not any
/// that holds it.
#[test]
fn a_derived_frame_is_the_one_measured_along() {
    let members = ["M1".to_string(), "M2".to_string()];
    let others = ["XA".to_string(), "XB".to_string()];
    let mut expected = expected_groups(&members, &others);
    expected[0].frame = Some(String::new());
    expected[1].frame = Some("X1".to_string());
    let mut found = measured_groups();
    found.groups[1].frame = "X1".to_string();
    assert_eq!(
        baseline("h.binpb", &found, &expected).unwrap()[1].frame,
        "X1"
    );
    found.groups[1].frame.clear();
    assert_eq!(
        baseline("h.binpb", &found, &expected).unwrap_err(),
        "h.binpb measures X1/XA+XB of g along the axes of its cell, where its block's own \
         test measures it along those of X1"
    );
    expected[1].frame = Some(String::new());
    found.groups[1].frame = "X1".to_string();
    assert_eq!(
        baseline("h.binpb", &found, &expected).unwrap_err(),
        "h.binpb measures X1/XA+XB of g along the axes of X1, where its block's own test \
         measures it along those of its cell"
    );
}

#[test]
fn a_frame_or_a_namespace_holds_the_group_it_names() {
    assert!(holds("", "X1/X2"));
    assert!(holds("X1", "X1/X2"));
    assert!(holds("X1/X2", "X1/X2"));
    assert!(!holds("X", "X1/X2"));
    assert!(!holds("X1/X2/X3", "X1/X2"));
    assert!(!holds("X2", "X1/X2"));
}
