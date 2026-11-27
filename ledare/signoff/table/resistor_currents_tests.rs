//! The resistor currents' lines, ported from table_test.py's cases of them,
//! on reports made up for them; what only the report decides of their
//! items, held from a known report; and their structure held to their
//! words, each check by a mutation that leaves the words.

use listing::Taken;
use resistor_currents_reading::{CHECK, PREFERRED};
use signoff_table_rust_proto::ledare::signoff::table::{
    Rating, left_out::Whose, sentence::Of as Says,
};

use super::*;
use crate::pool_shared::testing::{as_listed, block, caught, listed};

const CONDITIONS: &str = "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V";

/// The toy block's report of `check` on sky130A, which passes
/// (`_reports`): the figure's, SkyWater's model validity, or the
/// preferred current's, a guideline.
fn report(check: &str) -> Report {
    let preferred = check == PREFERRED;
    Report {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: vec!["the DC state midway".into()],
        kind: (if preferred { 3 } else { 2 }).into(),
        source: if preferred {
            "SkyWater's res_high_po, its preferred use".into()
        } else {
            "SkyWater's res_high_po".into()
        },
        guideline: preferred,
        conditions: CONDITIONS.into(),
        states: vec!["midway".into()],
        ..Report::default()
    }
}

/// R1, a load at 0.3858 mA per µm, at its figure `limit`.
fn load(limit: f64, over: bool) -> Finding {
    Finding {
        item: "R1".into(),
        device_class: "poly_high".into(),
        width_um: 1.05,
        ma: 0.405,
        ma_per_um: 0.3858,
        state: "midway".into(),
        condition: "tt".into(),
        limit_ma_per_um: limit,
        ratio: 0.3858 / limit,
        over,
        ..Finding::default()
    }
}

fn line_of(found: &Report, known: &[&str], check: &str) -> Line {
    let line = resistor_currents_line(
        found,
        &block(),
        &listed(known, &[], Taken::default()),
        check,
    )
    .expect("a line");
    as_listed("sky130A", check, line)
}

/// The guideline beside the resistor current check's figure, on a line of
/// its own, marked a guideline: a load within the figure and over the
/// guideline, which the block accepts, Not followed; unlisted, its test's
/// failure (`LinesTest.test_a_resistor_over_the_current_that_the_pdk_
/// prefers`).
#[test]
fn a_resistor_over_the_current_that_the_pdk_prefers() {
    let mut figure = report(CHECK);
    figure.resistor_count = 1;
    figure.resistors.push(Finding {
        ratio: 0.7716,
        ..load(0.5, false)
    });
    let mut preferred = report(PREFERRED);
    preferred.resistor_count = 1;
    preferred.resistors.push(Finding {
        ratio: 3.858,
        ..load(0.1, true)
    });
    let known = ["preferred_resistor_currents|R1|3.9|steered, its whole tail"];
    let within = line_of(&figure, &known, CHECK);
    assert_eq!(
        (within.result.as_str(), within.rating.as_known()),
        ("Worst 0.77 of 0.5 mA per µm, `R1`", Some(Rating::OK))
    );
    let line = line_of(&preferred, &known, PREFERRED);
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        line.by.starts_with(
            "SkyWater's res_high_po, its preferred use, a guideline (a preference that the \
             source states without a reason, within the range where its models are valid): "
        ),
        "{}",
        line.by
    );
    assert_eq!(
        line.result,
        "Worst 3.9 of 0.1 mA per µm, `R1`. Accepts `R1` (at most 3.9): steered, its whole tail"
    );
    let failing = line_of(&preferred, &[], PREFERRED);
    assert_eq!(failing.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(
        failing.result.contains("R1 is over its figure"),
        "{}",
        failing.result
    );
    for made in [&within, &line, &failing] {
        assert_eq!(problems(made), Vec::<String>::new(), "{made:?}");
    }
    // Its purposes, which the hazard loop adds after what checked it, are
    // those of its structure.
    caught(&line, "what checked it isn't its structure's", |l| {
        l.checked_by.get_or_insert_default().purposes.pop();
    });
    // The accepted item carries its acceptance's reason and bound.
    assert_eq!(
        (line.items[0].accepted.as_str(), line.items[0].at_most),
        ("steered, its whole tail", Some(3.9))
    );
}

/// The resistor currents of a spec that refuses DC states, whose
/// activities no figure holds: Unchecked, as a DC state would hold them
/// (`LinesTest.test_a_line_unchecked_through_the_block_and_the_pdk`, its
/// resistor currents; its high-voltage wells are pool_shared_tests.rs's).
#[test]
fn a_line_unchecked_through_the_block() {
    let mut found = report(CHECK);
    found.states.clear();
    found.resistor_count = 1;
    found.declared = vec!["the activity cycling".into()];
    found.no_operating_point = "clocked".into();
    found.activities.push("cycling".into());
    found.transients_unchecked = "no figure holds them".into();
    found.transients.push(Finding {
        item: "R1".into(),
        ma: 0.1,
        ma_per_um: 0.1,
        state: "cycling".into(),
        unchecked: "no figure".into(),
        ..Finding::default()
    });
    let line = line_of(&found, &[], CHECK);
    assert_eq!(
        line.result,
        "Over the activity cycling, unchecked: no figure holds them. No DC state: \"clocked\", \
         as the spec says"
    );
    assert_eq!(line.rating.as_known(), Some(Rating::UNCHECKED));
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// A report of R1 over its figure and accepted, R2 within it, R3 that no
/// figure holds, for why, and R1's peak over an activity.
fn measured() -> Report {
    let mut found = report(CHECK);
    found.resistor_count = 3;
    found.activities = vec!["cycling".into()];
    found.transients_unchecked = "no figure holds the peaks".into();
    found.resistors = vec![
        Finding {
            ratio: 1.2,
            ..load(0.3215, true)
        },
        Finding {
            item: "R2".into(),
            ratio: 0.5,
            ..load(0.7716, false)
        },
        Finding {
            item: "R3".into(),
            limit_ma_per_um: 0.0,
            ratio: 0.0,
            unchecked: "SkyWater gives none for xhrpoly".into(),
            ..load(0.5, false)
        },
    ];
    found.transients = vec![Finding {
        state: "cycling".into(),
        limit_ma_per_um: 0.0,
        ratio: 0.0,
        ..load(0.5, false)
    }];
    found
}

/// What only the report decides of the items: each resistor's current,
/// figure, ratio, verdict, state, condition and width, at its device, with
/// what the block accepts of it; and its peak's, for the report's reason.
#[test]
fn the_items_are_the_report_s() {
    let line = line_of(&measured(), &["resistor_currents|R1|1.25|steered"], CHECK);
    assert_eq!(
        line.result,
        "Worst 1.2 of 0.3215 mA per µm, `R1`. Accepts `R1` (at most 1.25): steered. `R3` \
         unchecked: SkyWater gives none for xhrpoly. Over the activity cycling, unchecked: no \
         figure holds the peaks"
    );
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    let found: Vec<_> = line
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.role.as_str(),
                i.held,
                i.value,
                i.limit,
                i.over,
                i.state.as_str(),
                i.accepted.as_str(),
                i.at_most,
                i.unchecked.as_str(),
                i.detail.as_str(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "R1",
                STATE,
                true,
                0.3858,
                0.3215,
                true,
                "midway",
                "steered",
                Some(1.25),
                "",
                "1.05 µm wide"
            ),
            (
                "R2",
                STATE,
                true,
                0.3858,
                0.7716,
                false,
                "midway",
                "",
                None,
                "",
                "1.05 µm wide"
            ),
            (
                "R3",
                STATE,
                false,
                0.3858,
                0.0,
                false,
                "midway",
                "",
                None,
                "SkyWater gives none for xhrpoly",
                "1.05 µm wide"
            ),
            (
                "R1",
                PEAK,
                false,
                0.3858,
                0.0,
                false,
                "cycling",
                "",
                None,
                "no figure holds the peaks",
                "1.05 µm wide"
            ),
        ]
    );
    assert!(
        line.items
            .iter()
            .all(|i| i.unit == ITEM_UNIT && i.places == device(&i.item))
    );
    let by = line.checked_by.as_option().expect("checked");
    assert_eq!(
        (by.kind.as_str(), by.measured.as_str(), by.states.as_slice()),
        (
            "model validity, not a limit for a resistor's life",
            MEASURED,
            &["midway".to_string()][..]
        )
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// The test's opt-out, where the block's exceptions file names the check
/// in `unchecked` of a report that measured nothing: the block's reason,
/// which the test marks the report with, Unchecked.
#[test]
fn an_opt_out_is_the_block_s() {
    let mut found = report(CHECK);
    found.declared.clear();
    found.states.clear();
    found.resistor_count = 1;
    let line = resistor_currents_line(
        &found,
        &block(),
        &listed(&[], &["resistor_currents|a probe's"], Taken::default()),
        CHECK,
    )
    .expect("a line");
    assert_eq!(
        (
            line.result.as_str(),
            line.rating.as_known(),
            line.by.as_str()
        ),
        (
            "Unchecked, as its exceptions file lists: a probe's",
            Some(Rating::UNCHECKED),
            ""
        )
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// Where table.py raises: a check that isn't one of the two, where the
/// verdict names it (`NAMES[check]`'s KeyError).
#[test]
fn what_table_py_raises_is_refused() {
    let mut found = measured();
    found.resistors.truncate(1);
    let listing = listed(&["other_currents|R9||stale"], &[], Taken::default());
    assert_eq!(
        resistor_currents_line(&found, &block(), &listing, "other_currents"),
        Err("'other_currents'".to_string())
    );
}

/// Each check of `problems` caught by a mutation of a composed line's
/// structure that leaves its words.
#[test]
fn a_line_s_structure_is_its_words() {
    let line = line_of(&measured(), &["resistor_currents|R1|1.25|steered"], CHECK);
    // What accepts an item: the entry that names it, with its reason and
    // bound (`Item.accepted_by`), of its worst at the DC states; its peak,
    // which no figure holds, nothing.
    for item in &line.items {
        let by = if item.item == "R1" && item.role == STATE {
            KNOWN_VIOLATION
        } else {
            ""
        };
        assert_eq!(item.accepted_by, by, "{}", item.item);
    }
    assert_eq!(crate::gate::contract_of(&line), Vec::<String>::new());
    caught(
        &line,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| {
            for item in l.items.iter_mut().filter(|i| i.role == STATE) {
                item.accepted_by.clear();
            }
        },
    );
    caught(
        &line,
        "an item isn't a resistor's as the report gives it",
        |l| {
            l.items[2].held = true;
        },
    );
    caught(
        &line,
        "an item isn't a resistor's as the report gives it",
        |l| {
            l.items[3].accepted = "steered".into();
        },
    );
    caught(
        &line,
        "an item isn't a resistor's as the report gives it",
        |l| {
            l.items[0].unit = "mA".into();
        },
    );
    caught(
        &line,
        "an item isn't a resistor's as the report gives it",
        |l| {
            l.items[0].estimate = "orphan".into();
        },
    );
    caught(&line, "its worst isn't its items'", |l| {
        l.items[1].ratio = 1.3;
        l.items[1].over = true;
    });
    caught(&line, "its worst isn't its items'", |l| {
        l.items[0].limit = 0.5;
    });
    caught(
        &line,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| {
            l.items[0].at_most = Some(1.26);
        },
    );
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[1].accepted = "steered".into();
    });
    // A bound that no acceptance names, without a reason.
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[1].at_most = Some(1.0);
    });
    let left = "what it left out isn't its items' and activities'";
    caught(&line, left, |l| {
        l.items[2].unchecked = "another reason".into();
    });
    caught(&line, left, |l| {
        if let Some(Says::LeftOut(left)) = &mut l.sentences[3].of {
            left.what = vec!["slewing".into()];
        }
    });
    // The activities' omission's owner, and its presence where it read the
    // activities (the review of MR 12).
    caught(&line, left, |l| {
        if let Some(Says::LeftOut(left)) = &mut l.sentences[3].of {
            left.whose = Whose::LEDARE.into();
        }
    });
    caught(&line, left, |l| {
        l.checked_by.get_or_insert_default().activities.clear();
    });
    caught(
        &line,
        "it names an estimate, which the check holds none of",
        |l| {
            l.checked_by
                .get_or_insert_default()
                .estimates
                .push(Default::default());
        },
    );
    caught(&line, "its rating isn't its items'", |l| {
        l.rating = Rating::OK.into();
    });
    caught(&line, "what checked it isn't its structure's", |l| {
        l.checked_by.get_or_insert_default().conditions = "ff".into();
    });
    caught(&line, "what checked it isn't its structure's", |l| {
        l.checked_by.get_or_insert_default().sources[0].guideline = true;
    });
}

/// A peak over the activities is never over, which no figure holds, though
/// its report's record says so (the re-check of C1's fixes): composed so,
/// and its over flipped refused, through the whole gate.
#[test]
fn a_peak_is_never_over() {
    let mut report = measured();
    for f in &mut report.transients {
        f.over = true;
    }
    let line = line_of(&report, &["resistor_currents|R1|1.25|steered"], CHECK);
    let peaks: Vec<&Item> = line.items.iter().filter(|i| i.role == PEAK).collect();
    assert!(!peaks.is_empty());
    assert!(peaks.iter().all(|i| !i.over && !i.held));
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
    let at = line.items.iter().position(|i| i.role == PEAK).unwrap();
    let found = crate::gate::consistent_changed(&line, |l| l.items[at].over = true);
    assert!(
        found
            .iter()
            .any(|p| p.ends_with("an item isn't a resistor's as the report gives it")),
        "{found:?}"
    );
}

/// The pool's items' contract on entries at bounds of NaN, -0, 0 and
/// infinity, and of an empty reason (the re-check of C1's fixes): each
/// composed line passes the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    for bound in ["nan", "-0", "0", "inf"] {
        for why in ["steered", ""] {
            let entry = format!("resistor_currents|R1|{bound}|{why}");
            let line = line_of(&measured(), &[entry.as_str()], CHECK);
            assert_eq!(
                crate::gate::consistent_line(&line),
                Vec::<String>::new(),
                "{bound} {why:?}: {}",
                line.result
            );
        }
    }
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): resistors named so and of a name that begins with one, unchecked for such reasons, their peaks unchecked so; entries of them of such reasons.
/// Each composed line passes the whole gate.
#[test]
fn the_contract_on_hostile_names() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    for name in crate::gate::HOSTILE {
        for why in crate::gate::HOSTILE {
            let mut found = measured();
            found.transients_unchecked = why.into();
            found.resistors[0].item = name.into();
            found.resistors[1].item = format!("{name}1");
            found.resistors[2].unchecked = why.into();
            found.transients[0].item = name.into();
            let entry = format!("resistor_currents|{name}||{why}");
            for known in [Vec::new(), vec![entry.as_str()]] {
                let line = line_of(&found, &known, CHECK);
                holds(&line, &format!("{name:?} {why:?}"));
            }
        }
    }
}

/// The resistor currents' "What checked it", of which the gate strips at
/// most a guideline's purposes (`pool_shared::by_is`), and its hooks, of a
/// source, conditions and a state of any words, of the figure's check and
/// the guideline's (the gate-words review's audit): each composed line
/// passes the whole gate.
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
        for check in [CHECK, PREFERRED] {
            let mut found = measured();
            found.source = w.clone();
            found.conditions = w.clone();
            found.states = vec![w.clone()];
            found.declared = vec![format!("the DC state {w}")];
            let line = line_of(&found, &[], check);
            assert_eq!(
                crate::gate::consistent_line(&line),
                Vec::<String>::new(),
                "{check} {w:?}: {}",
                line.by
            );
        }
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, the source, the conditions and a state, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, holds_of_every_field};
    type R = Report;
    let fields: Vec<Field<R>> = vec![
        (
            "the source",
            Box::new(|r: &mut R, w: &str| r.source = w.into()),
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
    for check in [CHECK, PREFERRED] {
        let mut base = measured();
        if check == PREFERRED {
            base.guideline = true;
        }
        holds_of_every_field(&base, &fields, |report| {
            let line = resistor_currents_line(
                report,
                &block(),
                &listed(&[], &[], Taken::default()),
                check,
            )?;
            Ok(vec![as_listed("sky130A", check, line)])
        });
    }
}
