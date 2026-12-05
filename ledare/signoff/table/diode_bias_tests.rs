// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The diode bias line, a rule held to the voltage check's figure of each
//! diode's junction, here Ledare's estimate, ported from table_test.py's
//! DiodeBiasTest on its report made up for it; what only the report decides
//! of its items, held from that report; and its structure held to its
//! words, each check by a mutation that leaves them.

use diode_bias_report_rust_proto::ledare::DiodeFinding;
use listing::Taken;
use signoff_table_rust_proto::ledare::signoff::table::{Rating, held_estimate};

use super::*;
use crate::pool_shared::testing::{block, caught, listed, taking};

const CONDITIONS: &str = "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V";

/// gf180mcuD's words of Ledare's estimate of the core NMOS's forward bias,
/// holding one diode.
fn nmos() -> EstimatedFigure {
    EstimatedFigure {
        hazard: "voltages".into(),
        figure: "core: nmos".into(),
        field: "forward_bias".into(),
        estimate: "estimated_forward_bias".into(),
        phrase: "junctions' forward bias".into(),
        firmness: "Ledare's rough estimate".into(),
        estimated: "Ledare's roughly estimated".into(),
        basis: "a rule of thumb".into(),
        source: "GF180MCU's own junction model against its devices' body current in normal \
                 operation"
            .into(),
        missing: "GF180MCU's design manual gives no figure for a junction's bias".into(),
        held: 1,
        ..EstimatedFigure::default()
    }
}

/// D1, an N+ diode in the substrate, 0.45 V forward-biased in an activity
/// against gf180mcuD's estimate of the core NMOS's forward bias, 0.3 V, and
/// D2 reverse-biased, with its words of the estimate
/// (`_diode_bias_report`).
fn diode_bias_report() -> Report {
    let finding = |item: &str, volts: f64, time_s: f64, beyond_v: f64| DiodeFinding {
        item: item.into(),
        device_class: "ndiode".into(),
        junction: "core: nmos".into(),
        volts,
        state: "cycling".into(),
        condition: "tt".into(),
        time_s: Some(time_s),
        beyond_v,
        limit_v: 0.3,
        estimate: "estimated_forward_bias".into(),
        ..DiodeFinding::default()
    };
    Report {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the activity cycling".into()],
        rule: "ANT.16".into(),
        source: "GF180MCU design manual, ANT.16".into(),
        kind: 1.into(),
        figures_source: "GF180MCU design manual, 14.1".into(),
        diodes: 2,
        conditions: CONDITIONS.into(),
        activities: vec!["cycling".into()],
        findings: vec![
            DiodeFinding {
                ratio: 1.5,
                over: true,
                ..finding("D1", 0.45, 1e-9, 0.449)
            },
            finding("D2", -1.65, 0.0, -1e-6),
        ],
        estimated: vec![nmos()],
        ..Report::default()
    }
}

fn line_of(listed: &Listed) -> Line {
    diode_bias_line(&diode_bias_report(), &block(), listed).expect("a line")
}

#[test]
fn a_forward_biased_diode_fails() {
    let line = line_of(&listed(&[], &[], Taken::default()));
    assert_eq!(
        (line.check.as_str(), line.rating.as_known()),
        ("Diode bias", Some(Rating::NOT_OK))
    );
    for words in [
        "Fails: D1 is forward-biased beyond its junction's",
        "against ANT.16's reverse bias on gf180mcuD",
        "cycling at tt, 1 ns into its period",
    ] {
        assert!(line.result.contains(words), "{}", line.result);
    }
    assert!(
        line.by.contains(
            "each diode's anode at most its junction's forward bias above its cathode, by \
             the PDK package's rough estimate"
        ),
        "{}",
        line.by
    );
    assert!(line.by.contains("which no block may exceed (`ANT.16`)"));
    assert_eq!(line.resting, "against the PDK package's rough estimate");
    assert_eq!(problems(&line), Vec::<String>::new());
}

#[test]
fn a_listed_diode_still_fails() {
    let line = line_of(&listed(
        &["diode_bias|D1|2|a kick of the bench"],
        &[],
        Taken::default(),
    ));
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result.contains(
            "the target lists D1 for diode_bias, a rule whose shortfall no block accepts: \
             remove it"
        ),
        "{}",
        line.result
    );
    assert!(line.result.contains("D1 is forward-biased"));
    assert_eq!(problems(&line), Vec::<String>::new());
}

#[test]
fn a_declined_estimate_fails() {
    let line = line_of(&listed(
        &[],
        &[],
        taking(&["estimated_forward_bias|measured"], &[]),
    ));
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result.contains(
            "the target declines estimated_forward_bias on gf180mcuD, which holds 1 diode to \
             ANT.16's reverse bias, a rule that no block declines"
        ),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

fn own_figure() -> Line {
    line_of(&listed(
        &[],
        &[],
        taking(
            &[],
            &[(
                "estimated_forward_bias",
                "its diodes' leakage measured",
                &[("core: nmos", 0.5)],
            )],
        ),
    ))
}

#[test]
fn the_blocks_own_figure() {
    let line = own_figure();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(
        line.result.contains("Worst 0.90 of 0.5 V, `D1`"),
        "{}",
        line.result
    );
    assert!(
        line.result.contains(
            "Its exceptions file gives 0.5 V for core: nmos in place of the PDK package's rough \
             estimate, 0.3 V for core: nmos: its diodes' leakage measured"
        ),
        "{}",
        line.result
    );
    assert!(
        line.by
            .contains("by the block's own figure, in place of the PDK package's rough estimate")
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

#[test]
fn no_diode() {
    let found = Report {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: vec!["the DC state midway".into()],
        rule: "AntennaDiode".into(),
        source: "SkyWater's antenna rules".into(),
        kind: 2.into(),
        figures_source: "SkyWater's device details".into(),
        ..Report::default()
    };
    let line =
        diode_bias_line(&found, &block(), &listed(&[], &[], Taken::default())).expect("a line");
    assert_eq!(
        (
            line.rating.as_known(),
            line.result.as_str(),
            line.by.as_str()
        ),
        (Some(Rating::OK), "No diode", "Circuit inventory: no diode")
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// What only the report decides of the items, as the test held them: each
/// diode's forward bias, figure, ratio, verdict, state, condition, time,
/// estimate and junction, at the diode; and what checked the block, the
/// estimate, with Ledare's figure of each junction and the block's.
#[test]
fn the_items_are_the_report_s() {
    let line = own_figure();
    let found: Vec<_> = line
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.held,
                i.value,
                i.limit,
                i.over,
                i.time_s,
                i.estimate.as_str(),
                i.detail.as_str(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "D1",
                true,
                0.45,
                0.5,
                false,
                Some(1e-9),
                "estimated_forward_bias",
                "core: nmos"
            ),
            (
                "D2",
                true,
                -1.65,
                0.5,
                false,
                Some(0.0),
                "estimated_forward_bias",
                "core: nmos"
            ),
        ]
    );
    assert!(
        line.items
            .iter()
            .all(|i| i.places == device(&i.item) && i.unit == UNIT)
    );
    let by = line.checked_by.as_option().expect("checked");
    assert_eq!(by.sources.len(), 2);
    assert_eq!(by.kind, "limits for a device's life");
    let held = &by.estimates[0];
    assert_eq!(
        (
            held.taken.as_known(),
            held.ledares[0].name.as_str(),
            held.ledares[0].value,
            held.blocks[0].value,
            held.unit.as_str(),
            held.short
        ),
        (
            Some(held_estimate::Taken::OVERRIDDEN),
            "core: nmos",
            0.3,
            0.5,
            UNIT,
            false
        )
    );
    // A diode whose junction's figure the PDK leaves out, for why.
    let mut report = diode_bias_report();
    report.findings[1].unchecked = "no figure of core: pmos".into();
    report.findings[1].estimate.clear();
    report.findings[0].over = false;
    report.findings[0].ratio = 0.9;
    let line =
        diode_bias_line(&report, &block(), &listed(&[], &[], Taken::default())).expect("a line");
    assert_eq!(
        line.result,
        "Worst 0.90 of 0.3 V, `D1`. Unchecked: no figure of core: pmos"
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// Where table.py raises: the block's own figure without one (`_given`'s
/// KeyError).
#[test]
fn what_table_py_raises_is_refused() {
    let mut taken = Taken::default();
    taken
        .overridden
        .set("estimated_forward_bias", "measured".to_string());
    assert_eq!(
        diode_bias_line(&diode_bias_report(), &block(), &listed(&[], &[], taken)),
        Err("'estimated_forward_bias'".to_string())
    );
}

/// Each check of `problems` caught by a mutation of a composed line's
/// structure that leaves its words.
#[test]
fn a_line_s_structure_is_its_words() {
    let line = own_figure();
    caught(
        &line,
        "an item isn't a diode's as the report gives it",
        |l| {
            l.items[0].held = false;
        },
    );
    caught(
        &line,
        "an item isn't a diode's as the report gives it",
        |l| {
            l.items[1].places = device("D1");
        },
    );
    caught(&line, "its worst isn't its items'", |l| {
        l.items[1].ratio = 0.95;
    });
    caught(&line, "its rating isn't its items'", |l| {
        l.items[1].over = true;
        l.checked_by.get_or_insert_default().estimates[0].short = true;
    });
    caught(
        &line,
        "an estimate's shortfall or unit isn't its items'",
        |l| {
            l.checked_by.get_or_insert_default().estimates[0].short = true;
        },
    );
    caught(
        &line,
        "the block's figure isn't on its junction's items",
        |l| {
            l.checked_by.get_or_insert_default().estimates[0].blocks[0].value = 0.4;
        },
    );
    caught(&line, "a note isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].ledares[0].value = 0.25;
    });
    caught(&line, "what checked it isn't its structure's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].taken =
            held_estimate::Taken::AS_LEDARES.into();
    });
    caught(&line, "what checked it isn't its structure's", |l| {
        l.checked_by.get_or_insert_default().conditions = "ff".into();
    });
    let failing = line_of(&listed(&[], &[], Taken::default()));
    caught(&failing, "Ledare's figure isn't its junction's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].ledares[0].value = 0.25;
    });
    caught(&failing, "a clause isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].short = false;
        l.items[0].over = false;
    });
    let mut report = diode_bias_report();
    report.findings[1].unchecked = "no figure".into();
    report.findings[0].over = false;
    report.findings[0].ratio = 0.9;
    let left =
        diode_bias_line(&report, &block(), &listed(&[], &[], Taken::default())).expect("a line");
    caught(&left, "what it left out isn't its items'", |l| {
        l.items[1].unchecked = "another".into();
        l.items[1].held = false;
    });
}

/// What the review of MR 12 found the structure passing, each now a
/// problem: a reason or a bound on any item, which the rule accepts none
/// of; an item's estimate that the line didn't hold; and an estimate's
/// unit other than volts.
#[test]
fn the_review_s_mutations_are_problems() {
    let line = own_figure();
    let any = "an item carries a reason or a bound, which the rule accepts none of";
    caught(&line, any, |l| l.items[0].at_most = Some(1.5));
    caught(&line, any, |l| l.items[0].accepted = "orphan".into());
    let failing = line_of(&listed(&[], &[], Taken::default()));
    caught(&failing, any, |l| l.items[1].accepted = "orphan".into());
    caught(
        &line,
        "an item's estimate is none that the line held",
        |l| {
            l.items[0].estimate = "orphan".into();
        },
    );
    caught(&line, "an estimate's unit isn't what it holds'", |l| {
        l.checked_by.get_or_insert_default().estimates[0].unit = "mV".into();
    });
}

/// The diode bias's rule as its structure names it (`CheckedBy.rule`, the
/// gate-words review's finding 1): a rule's name of any words, the
/// delimiters of what follows it among them ("`); extra", "; at ..."), of
/// a report with and without conditions, composes as table.py words it and
/// passes the whole gate, which makes what checked it again whole; and a
/// rule renamed, its words left alone, or named on another line, is
/// refused.
#[test]
fn the_rule_of_any_name() {
    let names = crate::gate::HOSTILE.iter().map(|n| n.to_string()).chain([
        "ANT.16`); extra".to_string(),
        format!("ANT.16`); at the activity cycling, at {CONDITIONS}; extra"),
        "ANT.16`".to_string(),
    ]);
    for rule in names {
        for conditions in [true, false] {
            let mut report = diode_bias_report();
            report.rule = rule.clone();
            if !conditions {
                report.conditions.clear();
            }
            let line = diode_bias_line(&report, &block(), &listed(&[], &[], Taken::default()))
                .expect("a line");
            assert!(line.by.contains(&code(&rule)), "{}", line.by);
            assert_eq!(
                crate::gate::consistent_line(&line),
                Vec::<String>::new(),
                "{rule:?} {conditions}: {}",
                line.by
            );
        }
    }
    let line = diode_bias_line(
        &diode_bias_report(),
        &block(),
        &listed(&[], &[], Taken::default()),
    )
    .expect("a line");
    let found = crate::gate::consistent_changed(&line, |l| {
        l.checked_by.get_or_insert_default().rule = "ANT.17".into()
    });
    assert!(
        found
            .iter()
            .any(|p| p.ends_with("what checked it isn't its structure's")),
        "{found:?}"
    );
}

/// The diode bias's "What checked it" of a source, the figures' source,
/// conditions and a state of any words (the gate-words review's audit):
/// each composed line passes the whole gate, which makes it again whole.
#[test]
fn what_checked_it_of_any_words() {
    for w in crate::gate::HOSTILE.iter().map(|w| w.to_string()).chain(
        [
            "; at ",
            "; for x",
            "its limits at",
            " leading",
            "trailing ",
            "åäö 漢字",
        ]
        .map(String::from),
    ) {
        let mut report = diode_bias_report();
        report.source = w.clone();
        report.figures_source = w.clone();
        report.conditions = w.clone();
        report.states = vec![w.clone()];
        report.declared = vec![format!("the DC state {w}")];
        let line = diode_bias_line(&report, &block(), &listed(&[], &[], Taken::default()))
            .expect("a line");
        assert_eq!(
            crate::gate::consistent_line(&line),
            Vec::<String>::new(),
            "{w:?}: {}",
            line.by
        );
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, the rule, the source, the figures' source, the conditions, a state and the estimates' text, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, estimate_fields, holds_of_every_field};
    type R = Report;
    let mut fields: Vec<Field<R>> = vec![
        ("the rule", Box::new(|r: &mut R, w: &str| r.rule = w.into())),
        (
            "the source",
            Box::new(|r: &mut R, w: &str| r.source = w.into()),
        ),
        (
            "the figures' source",
            Box::new(|r: &mut R, w: &str| r.figures_source = w.into()),
        ),
        (
            "the conditions",
            Box::new(|r: &mut R, w: &str| r.conditions = w.into()),
        ),
        (
            "a state",
            Box::new(|r: &mut R, w: &str| {
                r.states = vec![w.into()];
                r.declared = vec![format!("the DC state {w}")];
            }),
        ),
    ];
    fields.extend(estimate_fields(|r: &mut R| &mut r.estimated));
    holds_of_every_field(&diode_bias_report(), &fields, |report| {
        Ok(vec![diode_bias_line(
            report,
            &block(),
            &listed(&[], &[], Taken::default()),
        )?])
    });
}

/// Every double of the diode bias's findings that the gate reads, each set alone to NaN, -0, 0
/// and both infinities (`gate::SPECIAL`): each line that the composer makes
/// passes the whole gate.
#[test]
fn the_lines_of_every_double() {
    use crate::gate::{Double, holds_of_every_double};
    type R = Report;
    fn each(r: &mut R, set: impl Fn(&mut DiodeFinding)) {
        for f in &mut r.findings {
            set(f);
        }
    }
    let fields: Vec<Double<R>> = vec![
        (
            "a finding's volts",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.volts = v)),
        ),
        (
            "a finding's figure",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.limit_v = v)),
        ),
        (
            "a finding's ratio",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.ratio = v)),
        ),
        (
            "a finding's beyond",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.beyond_v = v)),
        ),
        (
            "a finding's time",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.time_s = Some(v))),
        ),
    ];
    let composed = holds_of_every_double(&diode_bias_report(), &fields, |report| {
        Ok(vec![diode_bias_line(
            report,
            &block(),
            &listed(&[], &[], Taken::default()),
        )?])
    });
    assert!(composed.iter().any(|(_, n)| *n > 0), "{composed:?}");
}

/// An item flipped over its figure, accepted by nothing, on a line that its
/// test doesn't fail, which its test would fail: refused by the whole gate,
/// the words left alone (the bound branch's re-check, `pool_shared::
/// problems`). Of a line that fails, its failure's words are its test's,
/// of items that no structure names, and the flip passes.
#[test]
fn an_unaccepted_item_over_fails_its_line() {
    let refused = |line: &Line| {
        let fails = line.sentences.iter().any(|s| {
            matches!(
                s.of,
                Some(signoff_table_rust_proto::ledare::signoff::table::sentence::Of::Failure(_))
            )
        });
        assert_eq!(crate::gate::consistent_line(line), Vec::<String>::new());
        let mut flipped = 0;
        for (at, item) in line.items.iter().enumerate() {
            if item.over || !item.accepted_by.is_empty() {
                continue;
            }
            let found = crate::gate::consistent_changed(line, |l| l.items[at].over = true);
            assert_eq!(!found.is_empty(), !fails, "`{}`: {found:?}", item.item);
            flipped += 1;
        }
        flipped
    };
    let mut within = diode_bias_report();
    for f in &mut within.findings {
        f.over = false;
    }
    let line =
        diode_bias_line(&within, &block(), &listed(&[], &[], Taken::default())).expect("a line");
    assert!(!line.result.starts_with("Fails: "), "{}", line.result);
    assert!(refused(&line) > 0);
    let line = diode_bias_line(
        &diode_bias_report(),
        &block(),
        &listed(&[], &[], Taken::default()),
    )
    .expect("a line");
    assert!(refused(&line) > 0);
}
