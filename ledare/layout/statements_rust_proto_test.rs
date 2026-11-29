// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! That statements_rust_proto decodes testdata/statements.txtpb, a statement
//! of every kind, which Python encoded in the build, and encodes it back to
//! the same bytes.

use buffa::Message;
use statements_rust_proto::ledare::{
    Statements, cut_choices, ordered, same_metal, statement, two_cuts,
};

const STATEMENTS: &[u8] = include_bytes!(env!("STATEMENTS"));

fn statements() -> Statements {
    Statements::decode_from_slice(STATEMENTS).expect("the statements decode")
}

#[test]
fn decodes_every_kind() {
    let stated = statements();
    let kinds: Vec<&str> = stated
        .statements
        .iter()
        .map(|s| match &s.kind {
            Some(statement::Kind::Shielded(_)) => "shielded",
            Some(statement::Kind::Cleared(_)) => "cleared",
            Some(statement::Kind::Alike(_)) => "alike",
            Some(statement::Kind::Spaced(_)) => "spaced",
            Some(statement::Kind::Widened(_)) => "widened",
            Some(statement::Kind::SameMetal(_)) => "same_metal",
            Some(statement::Kind::SingleCuts(_)) => "single_cuts",
            Some(statement::Kind::LeastWidths(_)) => "least_widths",
            Some(statement::Kind::NoEndPads(_)) => "no_end_pads",
            Some(statement::Kind::NoNotchFill(_)) => "no_notch_fill",
            Some(statement::Kind::LeastEndCaps(_)) => "least_end_caps",
            Some(statement::Kind::LeastEnclosures(_)) => "least_enclosures",
            Some(statement::Kind::LeastSpaces(_)) => "least_spaces",
            Some(statement::Kind::NoMatchedEnclosures(_)) => "no_matched_enclosures",
            Some(statement::Kind::AllowUnrelatedConductors(_)) => "allow_unrelated_conductors",
            Some(statement::Kind::Ordered(_)) => "ordered",
            Some(statement::Kind::TwoCuts(_)) => "two_cuts",
            Some(statement::Kind::CutChoices(_)) => "cut_choices",
            Some(statement::Kind::Sided(_)) => "sided",
            None => "none",
        })
        .collect();
    let mut distinct = kinds.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 19, "{kinds:?}");
}

#[test]
fn decodes_the_fields() {
    let stated = statements();
    let Some(statement::Kind::Alike(alike)) = &stated.statements[2].kind else {
        panic!("the third statement is not alike");
    };
    let gaps: Vec<(&str, &str)> = alike
        .gaps
        .iter()
        .map(|g| (g.upper.as_str(), g.lower.as_str()))
        .collect();
    assert_eq!(gaps, [("a", "b"), ("c", "d")]);
    let Some(statement::Kind::SameMetal(same)) = &stated.statements[7].kind else {
        panic!("the eighth statement is not a same metal");
    };
    assert_eq!(same.coverage.as_known(), Some(same_metal::Coverage::EQUAL));
    let Some(statement::Kind::SingleCuts(cuts)) = &stated.statements[9].kind else {
        panic!("the tenth statement is not single cuts");
    };
    assert_eq!(cuts.at, ["via.E.sink1+3"]);
    let Some(statement::Kind::Ordered(order)) = &stated.statements[19].kind else {
        panic!("the twentieth statement is not an order");
    };
    assert_eq!(order.relation.as_known(), Some(ordered::Relation::BELOW));
    assert_eq!(order.layers, ["m2"]);
    let Some(statement::Kind::TwoCuts(two)) = &stated.statements[23].kind else {
        panic!("the twenty-fourth statement is not two cuts");
    };
    assert_eq!(two.along.as_known(), Some(two_cuts::Axis::X));
    let Some(statement::Kind::CutChoices(choices)) = &stated.statements[26].kind else {
        panic!("the twenty-seventh statement is not cut choices");
    };
    assert_eq!(choices.mode.as_known(), Some(cut_choices::Mode::HEURISTIC));
    let Some(statement::Kind::Sided(side)) = &stated.statements[27].kind else {
        panic!("the twenty-eighth statement is not a side");
    };
    assert_eq!(side.shape, None);
    let Some(statement::Kind::Sided(placed)) = &stated.statements[28].kind else {
        panic!("the last statement is not a side");
    };
    assert_eq!(placed.shape, Some(2));
    assert_eq!(
        (
            side.via.as_str(),
            side.other.as_str(),
            side.relation.as_known(),
            side.layer.as_str()
        ),
        ("v", "w", Some(ordered::Relation::ABOVE), "m2")
    );
}

#[test]
fn encodes_the_same_bytes() {
    assert_eq!(statements().encode_to_vec(), STATEMENTS);
}
