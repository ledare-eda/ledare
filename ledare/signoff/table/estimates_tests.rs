// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use listing::Dict;
use signoff_table_rust_proto::ledare::signoff::table::sentence::Of;

use super::*;
use crate::arguments::Estimate;

fn found(estimate: &str, held: i32) -> EstimatedFigure {
    EstimatedFigure {
        estimate: estimate.into(),
        firmness: "Ledare's rough estimate".into(),
        basis: "another PDK's rule".into(),
        source: "GF180MCU's LU.9 and LU.10".into(),
        missing: "SkyWater's latch-up rules are under NDA".into(),
        held,
        ..EstimatedFigure::default()
    }
}

/// The block declines `declined` and gives its own figures for
/// `overridden`, each with its reason.
fn taken(declined: &[&str], overridden: &[(&str, &[(&str, f64)])]) -> Taken {
    let mut taken = Taken::default();
    for name in declined {
        taken.declined.set(name, "too rough".to_string());
    }
    for (name, figures) in overridden {
        taken.overridden.set(name, "measured".to_string());
        let mut own = Dict::new();
        for (figure, value) in *figures {
            own.set(figure, *value);
        }
        taken.figures.set(name, own);
    }
    taken
}

#[test]
fn what_checked_it_by_an_estimate() {
    assert_eq!(
        estimate(&found("tap", 1)),
        "the PDK package's rough estimate, from another PDK's rule, GF180MCU's LU.9 and LU.10, \
         as SkyWater's latch-up rules are under NDA"
    );
    let taken = taken(&["tap"], &[("well", &[("", 2.0)])]);
    let held_ = held(&found("well", 1), "V_GB", &taken);
    assert_eq!(held_.taken, held_estimate::Taken::OVERRIDDEN);
    assert_eq!(held_.why, "measured");
    assert_eq!(held_.holds, "V_GB");
    assert_eq!(held_.blocks.len(), 1);
    assert_eq!(
        held(&found("tap", 1), "", &taken).taken,
        held_estimate::Taken::DECLINED
    );
    assert_eq!(
        held(&found("x", 1), "", &taken).taken,
        held_estimate::Taken::AS_LEDARES
    );
}

/// table_test.py's estimates cases' words of the rating: against Ledare's
/// estimate, against the block's own figure, nothing of a declined one or
/// one that held nothing, and of a Not OK line only those of which an item
/// falls short.
#[test]
fn what_a_rating_rests_on() {
    let taken = taken(&["declined"], &[("given", &[("", 2.0)])]);
    let (rough, given_, declined_, empty) = (
        found("rough", 3),
        found("given", 1),
        found("declined", 1),
        found("empty", 0),
    );
    assert_eq!(
        against(&rough, &taken),
        "against the PDK package's rough estimate"
    );
    assert_eq!(
        against(&given_, &taken),
        "against the block's own figure, in place of the PDK package's estimate"
    );
    assert_eq!(against(&declined_, &taken), "");
    assert_eq!(against(&empty, &taken), "");
    let held = [
        ("V_GB", &rough),
        ("", &given_),
        ("V_DS", &declined_),
        ("V_GS", &empty),
    ];
    let (words, clauses) = rests_on(&held, &taken, Rating::OK, &[]);
    assert_eq!(
        words,
        "V_GB against the PDK package's rough estimate; against the block's own figure, in \
         place of the PDK package's estimate"
    );
    assert_eq!(clauses[0].kind, resting::Kind::AGAINST_ESTIMATE);
    assert_eq!(clauses[0].holds, "V_GB");
    assert_eq!(clauses[1].kind, resting::Kind::AGAINST_OWN_FIGURE);
    assert_eq!(clauses[1].holds, "");
    let (words, _) = rests_on(&held, &taken, Rating::NOT_OK, &["given"]);
    assert_eq!(
        words,
        "against the block's own figure, in place of the PDK package's estimate"
    );
    assert_eq!(rests_on(&held, &taken, Rating::NOT_OK, &[]).0, "");
}

#[test]
fn an_estimate_met_declined_or_given() {
    let sentence = meeting(&found("well", 1), "`V_GB`", "item");
    assert_eq!(
        sentence.words,
        "`V_GB` by the PDK package's rough estimate, which every item that it holds meets"
    );
    assert_eq!(
        sentence.of,
        Some(Of::from(EstimateNote {
            estimate: "well".into(),
            kind: estimate_note::Kind::MET.into(),
            ..EstimateNote::default()
        }))
    );
    let taken = taken(
        &["tap"],
        &[
            ("mismatch", &[("res", 2.0), ("cap", 0.5)]),
            ("one", &[("", 2.0)]),
        ],
    );
    assert_eq!(
        declined(&found("tap", 1), &taken).unwrap().words,
        "The PDK package's rough estimate declined, as its exceptions file lists: too rough"
    );
    assert_eq!(declined(&found("one", 1), &taken), Err("'one'".to_string()));
    let mut blank = found("tap", 1);
    blank.firmness.clear();
    assert_eq!(
        declined(&blank, &taken),
        Err("string index out of range".to_string())
    );
    assert_eq!(
        given(&found("one", 1), &taken, &[("", 3.0)], "%")
            .unwrap()
            .words,
        "Its exceptions file gives 2 % in place of the PDK package's rough estimate, 3 %: measured"
    );
    assert_eq!(
        given(
            &found("mismatch", 1),
            &taken,
            &[("res", 3.0), ("cap", 1.0)],
            ""
        )
        .unwrap()
        .words,
        "Its exceptions file gives 0.5 for cap and 2 for res in place of the PDK package's rough \
         estimate, 1 for cap and 3 for res: measured"
    );
    assert_eq!(
        given(&found("tap", 1), &taken, &[], ""),
        Err("'tap'".to_string())
    );
}

/// What the block takes of a reader's estimates on a process, of a hazard
/// alone where one is given.
#[test]
fn what_the_block_takes_of_a_reader_s_estimates() {
    let estimate = |name: &str, pdks: &[&str], answers: &str| Estimate {
        name: name.into(),
        pdks: pdks.iter().map(|p| p.to_string()).collect(),
        answers: answers.into(),
        unit: String::new(),
    };
    let block = Block {
        estimates: vec![
            estimate("a", &["sky130A"], "tap_distance"),
            estimate("b", &["gf180mcuD"], "tap_distance"),
            estimate("c", &["sky130A"], "well_bias"),
            estimate("d", &["sky130A"], "voltages"),
        ],
        readers: vec![(
            "signoff".into(),
            vec!["tap_distance".into(), "well_bias".into()],
        )],
        ..Block::default()
    };
    let listed = Listed {
        taken: self::taken(&["a", "b", "c", "d"], &[]),
        ..Listed::default()
    };
    let names = |taken: Taken| -> Vec<String> {
        taken
            .declined
            .items
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    };
    assert_eq!(
        names(super::taken(&listed, &block, "signoff", "sky130A", "")),
        ["a", "c"]
    );
    assert_eq!(
        names(super::taken(
            &listed,
            &block,
            "signoff",
            "sky130A",
            "well_bias"
        )),
        ["c"]
    );
    assert_eq!(
        names(super::taken(&listed, &block, "voltages", "sky130A", "")),
        Vec::<String>::new()
    );
}

/// When `listed.estimate_entries` is populated from `PdkList.estimates`,
/// `taken` scopes estimates by reader and hazard from the PDK list alone,
/// ignoring simulator (`mismatch`/`stress`) estimates.
#[test]
fn what_the_block_takes_from_pdk_list_estimates() {
    use list_rust_proto::ledare::{EstimateEntry, EstimateFills};

    let entry = |name: &str, fills: EstimateFills, readers: &[&str], answers: &str| EstimateEntry {
        name: name.into(),
        fills: fills.into(),
        readers: readers.iter().map(|r| (*r).to_string()).collect(),
        answers: answers.into(),
        ..EstimateEntry::default()
    };
    let listed = Listed {
        taken: self::taken(
            &[
                "estimated_well_bias",
                "estimated_forward_bias",
                "estimated_resistor_mismatch",
            ],
            &[],
        ),
        estimate_entries: vec![
            entry(
                "estimated_well_bias",
                EstimateFills::ESTIMATE_FILLS_SIGNOFF,
                &["well_bias"],
                "well_bias",
            ),
            entry(
                "estimated_forward_bias",
                EstimateFills::ESTIMATE_FILLS_SIGNOFF,
                &["diode_bias", "voltages"],
                "voltages",
            ),
            entry(
                "estimated_resistor_mismatch",
                EstimateFills::ESTIMATE_FILLS_MISMATCH,
                &["simulator"],
                "",
            ),
        ],
        ..Listed::default()
    };
    let names = |taken: Taken| -> Vec<String> {
        taken
            .declined
            .items
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    };
    let empty_block = Block::default();
    assert_eq!(
        names(super::taken(
            &listed,
            &empty_block,
            "signoff",
            "gf180mcuD",
            "well_bias"
        )),
        ["estimated_well_bias"]
    );
    assert_eq!(
        names(super::taken(
            &listed,
            &empty_block,
            "voltages",
            "gf180mcuD",
            ""
        )),
        ["estimated_forward_bias"]
    );
    assert_eq!(
        names(super::taken(
            &listed,
            &empty_block,
            "diode_bias",
            "gf180mcuD",
            ""
        )),
        ["estimated_forward_bias"]
    );
    assert_eq!(
        names(super::taken(
            &listed,
            &empty_block,
            "simulator",
            "gf180mcuD",
            ""
        )),
        Vec::<String>::new()
    );
}

/// What `held` keeps of an estimate and what the block takes of it, read
/// back (`figure_of`, `taken_of_held`): its words, and the block's decline
/// or override of it with why and its own figures, nothing of Ledare's
/// taken as it is, nor of another estimate's taking.
#[test]
fn an_estimate_read_back_from_what_checked_it() {
    let taken = taken(&["tap"], &[("well", &[("M1", 2.0), ("M2", 3.0)])]);
    for name in ["tap", "well", "x"] {
        let (figure, back) = figure_of(&held(&found(name, 1), "V_GB", &taken));
        assert_eq!(
            figure,
            EstimatedFigure {
                firmness: "the PDK package's rough estimate".into(),
                held: 0,
                ..found(name, 1)
            }
        );
        let mut own = Taken::default();
        if let Some(why) = taken.declined.get(name) {
            own.declined.set(name, why.clone());
        }
        if let Some(why) = taken.overridden.get(name) {
            own.overridden.set(name, why.clone());
            let figures = taken.figures.get(name).unwrap().clone();
            own.figures.set(name, figures);
        }
        assert_eq!(back, own, "{name}");
    }
}
