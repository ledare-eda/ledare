// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltages' holding held to voltages_reading.py's words and marks,
//! which the parity probe held to base's; voltages_reading_test.py held the
//! binding to them until 16i-15j deleted both.

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use voltages_report_rust_proto::ledare::TimePast;

use super::*;

fn finding(item: &str, quantity: &str, volts: f64, over: bool) -> Finding {
    Finding {
        item: item.into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        quantity: quantity.into(),
        volts,
        beyond_v: volts - 0.01,
        limit_v: 1.0,
        ratio: volts,
        over,
        estimate: "e".into(),
        ..Default::default()
    }
}

fn report() -> Report {
    let mut transient = finding("M2: V_GS", "V_GS", 1.2, true);
    *transient.past.get_or_insert_default() = TimePast {
        fraction: 0.02,
        ..Default::default()
    };
    Report {
        cell: "block".into(),
        pdk: "gf180mcuD".into(),
        terminals: vec![finding("M1: V_GS", "V_GS", 1.5, true)],
        transients: vec![transient],
        estimated: vec![EstimatedFigure {
            estimate: "e".into(),
            figure: "core: nmos".into(),
            firmness: "ledare's rough estimate".into(),
            held: 2,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn own(figure: &str, value: f64) -> Taken {
    let mut taken = Taken::default();
    taken.overridden.set("e", "why".to_string());
    let mut given = Dict::new();
    given.set(figure, value);
    taken.figures.set("e", given);
    taken
}

#[test]
fn a_decline_leaves_each_finding_unchecked() {
    let mut taken = Taken::default();
    taken.declined.set("e", "for speed".to_string());
    let held = hold(&report(), &taken, &Dict::new());
    let why =
        "Ledare's rough estimate declined, as its exceptions file lists: for speed".to_string();
    assert_eq!(
        held.events,
        [
            Event::Declined {
                list: List::Terminals,
                at: 0,
                why: why.clone(),
            },
            Event::Declined {
                list: List::Transients,
                at: 0,
                why,
            },
            Event::StaleCleared,
        ]
    );
    assert!(held.issues.is_empty(), "{:?}", held.issues);
}

#[test]
fn an_own_figure_holds_each_finding_again() {
    let held = hold(&report(), &own("core: nmos", 2.0), &Dict::new());
    assert_eq!(
        held.events[0],
        Event::Held {
            list: List::Terminals,
            at: 0,
            limit: 2.0,
            ratio: 1.5 / 2.0,
            over: false,
        }
    );
    // The estimate's own figure is refused; a figure that held no item too.
    let mut taken = own("core: nmos", 1.0 * (1.0 + 1e-10));
    taken.figures.get_mut("e").unwrap().set("core: pmos", 1.0);
    let held = hold(&report(), &taken, &Dict::new());
    let messages: Vec<&str> = held.issues.iter().map(|i| i.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "the target gives its own figure of e's 'core: pmos' on gf180mcuD, which held no \
             item: remove it",
            "the target gives e's own figure of 'core: nmos', 1 V, on gf180mcuD: a block \
             overrides an estimate with a figure of its own, or takes it",
        ]
    );
    // Each once, though two findings give the same words.
    assert_eq!(held.issues[1].quantity, "V_GS");
}

#[test]
fn a_refused_own_figure_leaves_the_transients_figure_holding() {
    let mut figures = Dict::new();
    figures.set(
        "core",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: "brief".to_string(),
        },
    );
    let transient_met = |held: &Held| {
        held.events
            .iter()
            .any(|e| matches!(e, Event::Transient { met: true, .. }))
    };
    // The estimate's own figure, refused, holds nothing: the finding stays
    // the estimate's, which the class's figure for its transients holds, as
    // without the override.
    let held = hold(&report(), &own("core: nmos", 1.0), &figures);
    let messages: Vec<&str> = held.issues.iter().map(|i| i.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "the target gives e's own figure of 'core: nmos', 1 V, on gf180mcuD: a block \
             overrides an estimate with a figure of its own, or takes it"
        ]
    );
    assert!(
        !held.events.iter().any(|e| matches!(e, Event::Held { .. })),
        "{:?}",
        held.events
    );
    assert!(transient_met(&held), "{:?}", held.events);
    assert_eq!(held.figure_problems, Vec::<String>::new());
    assert_eq!(
        hold(&report(), &Taken::default(), &figures).events,
        held.events
    );
    // A figure of the block's own that holds it leaves the transients'
    // figure none of it.
    let held = hold(&report(), &own("core: nmos", 1.1), &figures);
    assert!(held.issues.is_empty(), "{:?}", held.issues);
    assert!(!transient_met(&held), "{:?}", held.events);
}

#[test]
fn a_transient_meets_its_class_s_own_figure() {
    let mut figures = Dict::new();
    figures.set(
        "core",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: "brief".to_string(),
        },
    );
    figures.set(
        "thick",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: "none".to_string(),
        },
    );
    let held = hold(&report(), &Taken::default(), &figures);
    assert_eq!(
        held.events[0],
        Event::Transient {
            at: 0,
            peak: 1.3,
            duty: 0.05,
            why: "brief".to_string(),
            met: true,
        }
    );
    assert_eq!(
        held.figure_problems,
        [
            "the target gives its own figure for thick's transients on gf180mcuD, but no item of \
          the class is over its DC figure over the activities' periods: remove it"
        ]
    );
    // Beyond its duty, none that it holds meets it.
    figures.get_mut("core").unwrap().duty = 0.01;
    figures = {
        let mut only = Dict::new();
        only.set("core", figures.get("core").unwrap().clone());
        only
    };
    let held = hold(&report(), &Taken::default(), &figures);
    assert_eq!(
        held.figure_problems,
        [
            "the target gives its own figure for core's transients on gf180mcuD, which none of the \
          1 item that it holds meets: raise it, with why, or remove it and list them"
        ]
    );
}

#[test]
fn a_statement_holds_its_junction_or_is_stale() {
    let mut stated = report();
    stated.forward_biased = vec![
        ForwardBiasStatement {
            item: "M1: V_GS".into(),
            why: "a pump".into(),
            ..Default::default()
        },
        ForwardBiasStatement {
            item: "M9: forward V_DB".into(),
            why: "gone".into(),
            ..Default::default()
        },
    ];
    let held = hold(&stated, &Taken::default(), &Dict::new());
    assert_eq!(
        held.events,
        [
            Event::StaleCleared,
            Event::Stated {
                list: List::Terminals,
                at: 0,
                why: "a pump".into(),
            },
            Event::Stale {
                item: "M9: forward V_DB".into(),
                why: "gone".into(),
            },
        ]
    );
}

#[test]
fn a_forward_bias_of_another_kind_raises_after_the_marks_before_it() {
    let mut odd = report();
    let transient = &mut odd.transients[0];
    transient.quantity = "forward V_DB".into();
    transient.kind = "res".into();
    let mut taken = Taken::default();
    taken.declined.set("x", "none".to_string());
    let mut figures = Dict::new();
    figures.set(
        "core",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: String::new(),
        },
    );
    let held = hold(&odd, &own("core: nmos", 2.0), &figures);
    // The terminal held again by the own figure; the transient, a resistor's
    // now, holds no figure of the estimate's and raises.
    assert_eq!(held.events.len(), 1);
    assert_eq!(held.refused.as_deref(), Some("res"));
}

/// A statement whose junction an earlier statement holds is no stale one.
#[test]
fn a_junction_already_stated_is_no_stale_statement() {
    let mut stated = report();
    stated.terminals[0].over = false;
    stated.terminals[0].stated = "earlier".into();
    stated.forward_biased = vec![ForwardBiasStatement {
        item: "M1: V_GS".into(),
        why: "a pump".into(),
        ..Default::default()
    }];
    let held = hold(&stated, &Taken::default(), &Dict::new());
    assert_eq!(held.events, [Event::StaleCleared]);
}

/// A quantity that starts with "forward", space or not, is a forward
/// bias's, which no figure for transients holds.
#[test]
fn a_forward_bias_without_a_space_is_no_overshoot() {
    let mut forward = report();
    forward.transients[0].quantity = "forwardx".into();
    let mut figures = Dict::new();
    figures.set(
        "core",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: String::new(),
        },
    );
    let held = hold(&forward, &Taken::default(), &figures);
    assert_eq!(held.events, [Event::StaleCleared]);
}

/// An override of an estimate that held nothing is stale, as a decline is.
#[test]
fn an_override_of_what_held_nothing_is_stale() {
    let mut taken = Taken::default();
    taken.overridden.set("gone", "why".to_string());
    let held = hold(&report(), &taken, &Dict::new());
    let messages: Vec<&str> = held.issues.iter().map(|i| i.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "the target overrides gone on gf180mcuD, which the voltages check didn't hold: remove \
          it"
        ]
    );
}

// The verdict's words (voltages_words.rs).

#[test]
fn a_fraction_and_a_time_for_people() {
    assert_eq!(percent(0.027), "2.7 %");
    assert_eq!(percent(0.0041), "0.41 %");
    assert_eq!(percent(0.29), "29 %");
    // 9.95 % and up to no decimal, as the Python's `>= 9.95` put it: of
    // exactly 9.95, "10" where two figures write "9.9".
    assert_eq!(percent(0.0995), "10 %");
    assert_eq!(percent(0.099_499_999_999_999_99), "10 %");
    assert_eq!(percent(f64::NAN), "nan %");
    assert_eq!(duration(382e-12), "382 ps");
    assert_eq!(duration(1e-9), "1 ns");
    assert_eq!(duration(13.5e-9), "13.5 ns");
    // 999.9 ps rounds to 1e+03 ps, which reads 1000: the next unit. 999.5
    // ps is a hair below 999.5 in binary, and stays.
    assert_eq!(duration(999.9e-12), "1 ns");
    assert_eq!(duration(999.5e-12), "999 ps");
}

#[test]
fn an_item_by_its_worst() {
    let mut found = report();
    let mut worse = found.terminals[0].clone();
    worse.ratio = 9.0;
    found.transients.push(worse);
    let mut later = found.terminals[0].clone();
    later.ratio = f64::NAN;
    found.transients.push(later);
    // 9 is worse, and takes the item's first place; a NaN ratio after it is
    // no worse.
    assert_eq!(
        judged(&found),
        [(List::Transients, 1), (List::Transients, 0)]
    );
}

fn cause_of(node: &str, beyond_v: f64, volts: f64) -> VoltageCause {
    VoltageCause {
        node: node.into(),
        beyond_v,
        volts,
        ..Default::default()
    }
}

use voltages_report_rust_proto::ledare::VoltageCause;

/// A node covers an item where its cause reaches as far as the furthest,
/// within both's tolerances; each node by its furthest cause, by name.
#[test]
fn the_nodes_that_cover_an_item() {
    let mut found = report();
    found.supply_v = 1.8;
    found.terminals[0].causes = vec![
        cause_of("y", 0.2, 2.0),
        // Short of y's by more than its tolerance, 3 uV, but within both's.
        cause_of("x", 0.2 - 4e-6, 2.0),
        cause_of("z", 0.1, 1.9),
        cause_of("y", 0.19, 2.0),
    ];
    let covered = coverage(&found);
    let (item, causes) = &covered[0];
    assert_eq!(item, "M1: V_GS");
    assert_eq!(causes, &[(List::Terminals, 0, 1), (List::Terminals, 0, 0)]);
}

fn entries_of(names: &[(&str, &str, Option<f64>)]) -> Vec<(String, pool_reading::Listed)> {
    names
        .iter()
        .map(|(name, why, at_most)| {
            (
                (*name).to_string(),
                pool_reading::Listed {
                    why: (*why).to_string(),
                    at_most: *at_most,
                },
            )
        })
        .collect()
}

/// A node's entry accepts what it puts over its figure; an item's entry of
/// an item that a node puts there is refused, naming the node.
#[test]
fn a_node_s_entry_accepts_its_items() {
    let mut found = report();
    found.terminals[0].causes = vec![cause_of("y", 0.5, 2.0)];
    found.transients.clear();
    let mut marks = Vec::new();
    let issues = known_issues(
        &mut found,
        &entries_of(&[("y: overshoot", "kicked", Some(1.6))]),
        &mut marks,
    )
    .unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(
        marks,
        [
            Mark::Cleared,
            Mark::Known {
                at: (List::Terminals, 0),
                why: "kicked".to_string(),
                at_most: 1.6,
                by: "y: overshoot".to_string(),
            },
        ]
    );
    let mut marks = Vec::new();
    let issues = known_issues(
        &mut found,
        &entries_of(&[("M1: V_GS", "why", Some(1.6))]),
        &mut marks,
    )
    .unwrap();
    assert_eq!(
        issues[0].1,
        "known_violations lists M1: V_GS, which y puts over its figure: list the node and its \
         cause, y: overshoot, not the item"
    );
}

/// A forward bias of a device of neither polarity raises its KeyError,
/// after the marks before it.
#[test]
fn a_verdict_s_key_error_follows_its_marks() {
    let mut found = report();
    found.terminals[0].causes = vec![cause_of("y", 0.5, 2.0)];
    found.terminals[0].quantity = "forward V_DB".into();
    found.terminals[0].kind = "res".into();
    let mut marks = Vec::new();
    assert_eq!(
        known_issues(&mut found, &entries_of(&[]), &mut marks),
        Err(Raised::Key("res".into()))
    );
    assert_eq!(marks, [Mark::Cleared]);
}

#[test]
fn a_hundredth_up_and_its_refusals() {
    assert_eq!(at_most(1.653, 0.0033), Ok(1.66));
    assert_eq!(at_most(145.000_000_51 / 100.0, 0.0), Ok(1.46));
    assert_eq!(at_most(145.000_000_49 / 100.0, 0.0), Ok(1.45));
    assert_eq!(at_most(-0.003, 0.0).map(f64::to_bits), Ok(0.0f64.to_bits()));
    assert_eq!(
        at_most(f64::NAN, 0.0),
        Err(Raised::Value("cannot convert float NaN to integer"))
    );
    assert_eq!(
        at_most(f64::INFINITY, 0.0),
        Err(Raised::Overflow("cannot convert float infinity to integer"))
    );
    let mut zero = report().terminals[0].clone();
    zero.limit_v = 0.0;
    assert_eq!(margin(&zero, 1.8, 1e-6), Err(Raised::ZeroDivision));
    assert_eq!(
        entry_at_most(&report(), "gone"),
        Err(Raised::Value("max() iterable argument is empty"))
    );
}

/// The summary groups the items over their figures by the nodes that cover
/// them, then by where they are worst, worst first.
#[test]
fn the_summary_groups_by_node_and_place() {
    let mut found = report();
    found.device_count = 2;
    found.source = "s".into();
    found.terminals[0].causes = vec![cause_of("y", 0.5, 2.0)];
    found.terminals[0].state = "typical".into();
    found.terminals[0].condition = "tt".into();
    let words = summary(&found);
    assert!(
        words.contains(
            "  1 item over their figures, from 1 node\n    y, 1 item:\n      typical at tt:\n        \
             M1: V_GS, 1.5 V, 1.5 of 1 V, y at 2 V"
        ),
        "{words}"
    );
}

/// An entry accepts a ratio at its pin.
#[test]
fn an_entry_accepts_a_ratio_at_its_pin() {
    let mut found = report();
    found.terminals[0].causes = vec![cause_of("y", 0.5, 2.0)];
    found.transients.clear();
    let mut marks = Vec::new();
    let issues = known_issues(
        &mut found,
        &entries_of(&[("y: overshoot", "kicked", Some(1.5))]),
        &mut marks,
    )
    .unwrap();
    assert!(issues.is_empty(), "{issues:?}");
}

/// Items of a node that share a why say it once; the items that the block's
/// own figure for their class's transients holds are listed worst first;
/// of two findings of a quantity alike in ratio, the higher's volts are its
/// worst.
#[test]
fn the_summary_s_shared_why_order_and_worst() {
    let mut found = report();
    found.device_count = 2;
    found.source = "s".into();
    found.activities = vec!["cycling".into()];
    found.terminals[0].causes = vec![cause_of("y", 0.5, 2.0)];
    let mut second = found.terminals[0].clone();
    second.item = "M3: V_GS".into();
    second.volts = 1.6;
    found.terminals.push(second);
    for f in &mut found.terminals {
        f.known = "kicked".into();
    }
    let figure = OwnTransientFigure {
        peak: 2.0,
        duty: 0.5,
        why: "brief".into(),
        met: true,
        ..Default::default()
    };
    found.transients[0].ratio = 1.1;
    *found.transients[0].transient_figure.get_or_insert_default() = figure.clone();
    let mut worse = found.transients[0].clone();
    worse.item = "M4: V_GS".into();
    worse.ratio = 1.4;
    found.transients.push(worse);
    let words = summary(&found);
    assert!(
        words.contains("    y, 2 items:\n      each known: kicked\n"),
        "{words}"
    );
    assert!(
        words.contains(
            "At the DC states, none, as its spec declares none, the worst of each quantity:\n    \
             M3: V_GS, 1.6 V,"
        ),
        "{words}"
    );
    let own = words
        .split("core's transients by the block's own figure")
        .nth(1)
        .expect("the own figure's lines");
    assert!(
        own.find("M4: V_GS").unwrap() < own.find("M2: V_GS").unwrap(),
        "{words}"
    );
}

/// Each refusal's class and words by `python`, as voltages_reading.py
/// raises it: a KeyError's words its key's `repr`, as
/// `str(KeyError(key))` gives them; a ValueError's, an OverflowError's and
/// a ZeroDivisionError's words.
#[test]
fn a_refusal_gives_its_python_class_and_words() {
    for (raised, class, words) in [
        (Raised::Key("pdiode".into()), "KeyError", "'pdiode'"),
        (Raised::Key("it's".into()), "KeyError", "'it\\'s'"),
        (
            Raised::Value("max() iterable argument is empty"),
            "ValueError",
            "max() iterable argument is empty",
        ),
        (
            Raised::Overflow("cannot convert float infinity to integer"),
            "OverflowError",
            "cannot convert float infinity to integer",
        ),
        (
            Raised::ZeroDivision,
            "ZeroDivisionError",
            "float division by zero",
        ),
    ] {
        assert_eq!(raised.python(), (class, words.to_string()));
    }
}

// What a Rust caller reads of the Python's marks (the sign-off table's,
// proposals/done/signoff_table_in_rust.md, MRs 10 and 11).

/// `hold`'s copy, as `as_taken` and `own_figures` mark it in `hold`.
fn held_copy(report: &Report, taken: &Taken, figures: &Dict<TransientFigure>) -> Report {
    let mut copy = report.clone();
    let mut events = Vec::new();
    as_taken(&mut copy, taken, &mut events);
    let _ = own_figures(&mut copy, figures, taken, &mut events);
    copy
}

fn figure(peak: f64, duty: f64, why: &str) -> Dict<TransientFigure> {
    let mut figures = Dict::new();
    figures.set(
        "core",
        TransientFigure {
            peak,
            duty,
            why: why.to_string(),
        },
    );
    figures
}

/// `hold`'s events made on a copy of the report are the copy that `hold`
/// held, as voltages_reading.py's `_held` makes them on the Python's: of a
/// decline, an own figure of an estimate's, a class's own figure for its
/// transients met and not, statements that hold a junction or are stale,
/// and a refusal after the marks before it.
#[test]
fn hold_s_events_made_on_a_copy_are_its_copy() {
    let mut declined = Taken::default();
    declined.declined.set("e", "for speed".to_string());
    let mut stated = report();
    stated.stale_forward_bias = vec![ForwardBiasStatement {
        item: "an earlier judging's".into(),
        ..Default::default()
    }];
    stated.forward_biased = vec![
        ForwardBiasStatement {
            item: "M1: V_GS".into(),
            why: "a pump".into(),
            ..Default::default()
        },
        ForwardBiasStatement {
            item: "M9: forward V_DB".into(),
            why: "gone".into(),
            ..Default::default()
        },
    ];
    let mut odd = report();
    odd.transients[0].quantity = "forward V_DB".into();
    odd.transients[0].kind = "res".into();
    let cases: [(Report, Taken, Dict<TransientFigure>); 6] = [
        (report(), declined, Dict::new()),
        (report(), own("core: nmos", 2.0), Dict::new()),
        (report(), Taken::default(), figure(1.3, 0.05, "brief")),
        (report(), Taken::default(), figure(1.3, 0.01, "brief")),
        (stated, own("core: nmos", 1.2), figure(1.3, 0.05, "")),
        (odd, own("core: nmos", 2.0), figure(1.3, 0.05, "")),
    ];
    for (report, taken, figures) in cases {
        let held = hold(&report, &taken, &figures);
        let mut copy = report.clone();
        apply_held(&mut copy, &held.events);
        assert_eq!(copy, held_copy(&report, &taken, &figures), "{held:?}");
        assert_ne!(copy, report, "{held:?}");
    }
}

/// Makes `marks` on `report` as voltages_reading.py's `_marked` makes them.
fn replay(report: &mut Report, marks: &[Mark]) {
    for mark in marks {
        match mark {
            Mark::Unchecked(why) => report.unchecked = why.clone(),
            Mark::Cleared => {
                for finding in report
                    .supplies
                    .iter_mut()
                    .chain(&mut report.terminals)
                    .chain(&mut report.transients)
                {
                    finding.known.clear();
                    finding.at_most = 0.0;
                    finding.known_by.clear();
                }
                for statement in &mut report.stale_forward_bias {
                    statement.known.clear();
                }
            }
            Mark::StaleKnown { at, why } => {
                report.stale_forward_bias[*at].known = why.clone();
            }
            Mark::Known {
                at,
                why,
                at_most,
                by,
            } => {
                let marked = &mut list_mut(report, at.0)[at.1];
                marked.known = why.clone();
                marked.at_most = *at_most;
                marked.known_by = by.clone();
            }
        }
    }
}

/// `known_issues` marks the report that it judges as voltages_reading.py's
/// `_marked` makes its marks on the Python's, so that a Rust caller reads
/// it marked: of a node's entry, an item's, a stale statement's, an earlier
/// judging's marks cleared, and a refusal after the marks before it.
#[test]
fn known_issues_marks_its_report_as_the_python_makes_its_marks() {
    let mut covered = report();
    covered.terminals[0].causes = vec![cause_of("y", 0.5, 2.0)];
    covered.transients[0].known = "an earlier judging's".into();
    covered.transients[0].known_by = "M2: V_GS".into();
    covered.transients[0].at_most = 1.3;
    let mut stale = report();
    stale.stale_forward_bias = vec![ForwardBiasStatement {
        item: "M9: forward V_DB".into(),
        why: "gone".into(),
        known: "earlier".into(),
        ..Default::default()
    }];
    let mut odd = covered.clone();
    odd.terminals[0].quantity = "forward V_DB".into();
    odd.terminals[0].kind = "res".into();
    let cases = [
        (
            covered.clone(),
            entries_of(&[("y: overshoot", "kicked", Some(1.6))]),
        ),
        (covered, entries_of(&[("M2: V_GS", "why", Some(1.25))])),
        (
            stale,
            entries_of(&[
                ("M9: forward V_DB", "no bench", None),
                ("M1: V_GS", "w", None),
            ]),
        ),
        (odd, entries_of(&[])),
    ];
    for (report, known) in cases {
        let mut marked = report.clone();
        let mut marks = Vec::new();
        let _ = known_issues(&mut marked, &known, &mut marks);
        let mut replayed = report.clone();
        replay(&mut replayed, &marks);
        assert_eq!(marked, replayed, "{marks:?}");
    }
}

/// The kinds of figures in words, as voltages_reading.py's `KINDS` gives
/// them and the sign-off table reads them, "figures" of another.
#[test]
fn a_kind_of_figures_in_words() {
    assert_eq!(kind(1), "limits for a device's life");
    assert_eq!(kind(2), "model validity, not limits for a device's life");
    assert_eq!(kind(0), "figures");
    assert_eq!(kind(3), "figures");
}

// The reading test's verdicts, words and counts (voltages_reading_test.py).

const TARGET: &str = "//t:block";
const MODEL_VALIDITY: pdk_rust_proto::ledare::voltage_figures::Kind =
    pdk_rust_proto::ledare::voltage_figures::Kind::MODEL_VALIDITY;

fn split_item(item: &str) -> (&str, &str) {
    item.split_once(": ").expect("item with ': '")
}

/// A block on sky130A whose use's supply is within its core class's figures,
/// with one gate over its figure, and its gate to body unchecked.
fn sky130_report() -> Report {
    Report {
        cell: "block".into(),
        pdk: "sky130A".into(),
        device_count: 2,
        declared: vec!["the DC state typical".into()],
        no_activity: "biased at DC".into(),
        kind: MODEL_VALIDITY.into(),
        source: "SkyWater's device details".into(),
        conditions: "tt, 90 °C, vdd 1.949 V".into(),
        supply_v: 1.9494,
        states: vec!["typical".into()],
        supplies: vec![Finding {
            item: "core: supply".into(),
            device: "core".into(),
            device_class: "core".into(),
            quantity: "supply".into(),
            volts: 1.9494,
            limit_v: 1.95,
            ratio: 0.9997,
            bound: vec!["V_GS".into()],
            ..Default::default()
        }],
        terminals: vec![
            Finding {
                item: "M1: V_GS".into(),
                device: "M1".into(),
                quantity: "V_GS".into(),
                volts: 2.1,
                limit_v: 1.95,
                ratio: 2.1 / 1.95,
                over: true,
                state: "typical".into(),
                condition: "tt, 90 °C, vdd 1.949 V".into(),
                ..Default::default()
            },
            Finding {
                item: "M1: V_DS".into(),
                device: "M1".into(),
                quantity: "V_DS".into(),
                volts: 1.0,
                limit_v: 1.95,
                ratio: 1.0 / 1.95,
                ..Default::default()
            },
            Finding {
                item: "M1: V_GB".into(),
                device: "M1".into(),
                quantity: "V_GB".into(),
                volts: 1.9,
                unchecked: "SkyWater's ranges give none".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// `sky130_report`'s block, which also switches.
fn switching() -> Report {
    let mut report = sky130_report();
    report.activities.push("cycling".into());
    for (item, volts) in [("M1: V_GS", 1.9), ("M1: V_DS", 2.2), ("M2: V_DS", 2.0)] {
        let (device, quantity) = split_item(item);
        report.transients.push(Finding {
            item: item.into(),
            device: device.into(),
            quantity: quantity.into(),
            volts,
            limit_v: 1.95,
            ratio: volts / 1.95,
            over: volts > 1.95,
            state: "cycling".into(),
            condition: "ss, 90 °C, vdd 1.949 V".into(),
            time_s: Some(0.25e-9),
            ..Default::default()
        });
    }
    report
}

/// `sky130_report`'s block on a PDK that marks a forward-biased diffusion,
/// its one finding M1's drain junction's forward bias against 0.3 V.
fn forward(volts: f64, stated: bool) -> Report {
    let mut report = sky130_report();
    report.terminals.clear();
    report.latchup_marked = true;
    report.latchup_mark_source = "GF180MCU's 14.3".into();
    report.terminals.push(Finding {
        item: "M1: forward V_DB".into(),
        device: "M1".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        quantity: "forward V_DB".into(),
        volts,
        state: "typical".into(),
        condition: "tt".into(),
        limit_v: 0.3,
        ratio: volts / 0.3,
        over: volts > 0.3,
        beyond_v: volts,
        estimate: "estimated_forward_bias".into(),
        ..Default::default()
    });
    report.estimated.push(EstimatedFigure {
        hazard: "voltages".into(),
        figure: "core: nmos".into(),
        field: "forward_bias".into(),
        estimate: "estimated_forward_bias".into(),
        firmness: "Ledare's estimate".into(),
        held: 1,
        ..Default::default()
    });
    if stated {
        report.forward_biased.push(ForwardBiasStatement {
            item: "M1: forward V_DB".into(),
            why: "a pad's".into(),
            ..Default::default()
        });
    }
    report
}

/// A block on sky130A that switches alone, whose activity's period puts five
/// items over their figures.
fn kicked() -> Report {
    let mut report = Report {
        cell: "block".into(),
        pdk: "sky130A".into(),
        device_count: 2,
        declared: vec!["the activity cycling".into()],
        no_operating_point: "clocked".into(),
        kind: MODEL_VALIDITY.into(),
        source: "SkyWater's device details".into(),
        conditions: "ss and ff, 90 °C, vdd 1.949 V".into(),
        supply_v: 1.9494,
        activities: vec!["cycling".into()],
        ..Default::default()
    };
    let rows = [
        (
            "M1: V_GS",
            2.2,
            1.95,
            "ss",
            0.25e-9,
            vec![cause_of("y", 0.25, 2.199)],
        ),
        (
            "M1: V_GD",
            2.1,
            1.95,
            "ff",
            1e-9,
            vec![cause_of("x", 0.15, 2.099), cause_of("y", 0.151, 2.099)],
        ),
        (
            "M2: V_DS",
            2.0,
            1.95,
            "ss",
            0.25e-9,
            vec![cause_of("x", 0.05, 1.999), cause_of("z", 0.3, -0.3)],
        ),
        (
            "M3: forward V_DB",
            0.15,
            0.1,
            "ss",
            0.5e-9,
            vec![cause_of("y", 0.2, 2.149)],
        ),
        ("M4: V_GS", 1.0, 1.95, "ss", 0.25e-9, vec![]),
        ("M5: V_DS", 2.05, 1.95, "ss", 0.25e-9, vec![]),
    ];
    for (item, volts, limit, condition, time_s, causes) in rows {
        let (device, quantity) = split_item(item);
        report.transients.push(Finding {
            item: item.into(),
            device: device.into(),
            kind: if device == "M3" { "pmos" } else { "nmos" }.into(),
            quantity: quantity.into(),
            volts,
            limit_v: limit,
            ratio: volts / limit,
            over: volts > limit,
            state: "cycling".into(),
            condition: format!("{condition}, 90 °C, vdd 1.949 V"),
            time_s: Some(time_s),
            causes,
            ..Default::default()
        });
    }
    report
}

/// What `kicked`'s block lists.
fn nodes_known() -> Vec<(String, pool_reading::Listed)> {
    entries_of(&[
        ("x: overshoot", "an output", Some(1.08)),
        ("y: PMOS forward bias", "a forward bias", Some(1.6)),
        ("y: overshoot", "a kick", Some(1.14)),
        ("z: overshoot", "a tail", Some(1.03)),
        ("M5: V_DS", "why", Some(1.06)),
    ])
}

/// `sky130_report` with its gate to body held by Ledare's estimate of 1.95 V.
fn estimated() -> Report {
    let mut report = sky130_report();
    let gate_body = report
        .terminals
        .iter_mut()
        .find(|f| f.quantity == "V_GB")
        .expect("V_GB");
    gate_body.unchecked.clear();
    gate_body.device_class = "core".into();
    gate_body.kind = "nmos".into();
    gate_body.limit_v = 1.95;
    gate_body.ratio = 1.9 / 1.95;
    gate_body.beyond_v = 1.898;
    gate_body.estimate = "estimated_gate_body_voltage".into();
    report.estimated.push(EstimatedFigure {
        hazard: "voltages".into(),
        figure: "core: nmos".into(),
        field: "gate_body".into(),
        estimate: "estimated_gate_body_voltage".into(),
        firmness: "Ledare's rough estimate".into(),
        held: 1,
        ..Default::default()
    });
    report.estimated.push(EstimatedFigure {
        hazard: "voltages".into(),
        figure: "core: pmos".into(),
        field: "gate_body".into(),
        estimate: "estimated_gate_body_voltage".into(),
        firmness: "Ledare's rough estimate".into(),
        held: 0,
        ..Default::default()
    });
    report
}

/// A block on sky130A that switches alone, whose activity's period puts five
/// items of its core devices over their figures, each with `beyond_v` and
/// `past`.
fn owned() -> Report {
    let mut report = Report {
        cell: "block".into(),
        pdk: "sky130A".into(),
        device_count: 2,
        declared: vec!["the activity cycling".into()],
        no_operating_point: "clocked".into(),
        kind: MODEL_VALIDITY.into(),
        source: "SkyWater's device details".into(),
        conditions: "ss, 90 °C, vdd 1.949 V".into(),
        supply_v: 1.9494,
        activities: vec!["cycling".into()],
        ..Default::default()
    };
    for (item, volts, limit, fraction, node) in [
        ("M1: V_GS", 2.1, 1.95, 0.03, "y"),
        ("M1: V_GD", 2.2, 1.95, 0.02, "x"),
        ("M2: V_DS", 2.0, 1.95, 0.08, "z"),
        ("M3: forward V_DB", 0.15, 0.1, 0.04, "y"),
        ("M4: forward V_SB", 0.35, 0.3, 0.04, "w"),
    ] {
        let (device, quantity) = split_item(item);
        let mut finding = Finding {
            item: item.into(),
            device: device.into(),
            device_class: "core".into(),
            kind: if device == "M3" { "pmos" } else { "nmos" }.into(),
            quantity: quantity.into(),
            volts,
            beyond_v: volts - 0.004,
            limit_v: limit,
            ratio: volts / limit,
            over: true,
            state: "cycling".into(),
            condition: "ss, 90 °C, vdd 1.949 V".into(),
            time_s: Some(0.25e-9),
            causes: vec![cause_of(node, volts - 1.9494, volts)],
            ..Default::default()
        };
        *finding.past.get_or_insert_default() = TimePast {
            fraction,
            seconds: fraction * 2e-9,
            state: "cycling".into(),
            condition: "ss, 90 °C, vdd 1.949 V".into(),
            ..Default::default()
        };
        report.transients.push(finding);
    }
    report
}

fn core_figure(peak: f64, duty: f64) -> Dict<TransientFigure> {
    figure(peak, duty, "the models a little past them")
}

/// `owned`'s report with a gate to body held by an overridden estimate.
fn overridden() -> (Report, Taken) {
    let mut report = owned();
    let mut gate_body = report.transients[0].clone();
    gate_body.item = "M1: V_GB".into();
    gate_body.quantity = "V_GB".into();
    gate_body.estimate = "estimated_gate_body_voltage".into();
    gate_body.volts = 2.4;
    gate_body.beyond_v = 2.396;
    gate_body.ratio = 2.4 / 1.95;
    gate_body.past.get_or_insert_default().fraction = 0.5;
    report.transients.push(gate_body);
    report.estimated.push(EstimatedFigure {
        hazard: "voltages".into(),
        figure: "core: nmos".into(),
        field: "gate_body".into(),
        estimate: "estimated_gate_body_voltage".into(),
        firmness: "Ledare's rough estimate".into(),
        held: 1,
        ..Default::default()
    });
    let mut taken = Taken::default();
    taken
        .overridden
        .set("estimated_gate_body_voltage", "a test's".to_string());
    let mut given = Dict::new();
    given.set("core: nmos", 2.0);
    taken.figures.set("estimated_gate_body_voltage", given);
    (report, taken)
}

fn held_report(report: &Report, taken: &Taken, figures: &Dict<TransientFigure>) -> (Report, Held) {
    let held = hold(report, taken, figures);
    assert_eq!(held.refused, None, "unexpected refusal: {:?}", held.refused);
    let mut copy = report.clone();
    apply_held(&mut copy, &held.events);
    (copy, held)
}

fn held_problems(held: &Held) -> Vec<String> {
    assert_eq!(held.refused, None, "unexpected refusal: {:?}", held.refused);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for issue in &held.issues {
        if seen.insert(issue.message.clone()) {
            out.push(issue.message.clone());
        }
    }
    out.extend(held.figure_problems.iter().cloned());
    out
}

fn judged_words(
    report: &mut Report,
    no_check: &str,
    known: &[(String, pool_reading::Listed)],
) -> Vec<String> {
    let mut marks = Vec::new();
    judge(report, TARGET, no_check, known, &mut marks).unwrap()
}

fn to_list_text(
    report: &Report,
    known: &[(String, pool_reading::Listed)],
    taken: &Taken,
    target: &str,
) -> String {
    to_list(report, known, taken, target).unwrap()
}

fn override_taken(estimate: &str, why: &str, fig: &str, value: f64) -> Taken {
    let mut taken = Taken::default();
    taken.overridden.set(estimate, why.to_string());
    let mut given = Dict::new();
    given.set(fig, value);
    taken.figures.set(estimate, given);
    taken
}

// JudgeTest

#[test]
fn an_item_over_its_figure_that_isnt_listed() {
    let mut report = sky130_report();
    assert_eq!(
        judged_words(&mut report, "", &[]),
        [
            "M1: V_GS is over its figure, which no node puts there and known_violations doesn't \
             list on sky130A: M1: V_GS, 2.1 V, 1.08 of 1.95 V; typical at tt, 90 °C, vdd 1.949 V"
        ]
    );
}

#[test]
fn listed_and_accepted() {
    let mut report = sky130_report();
    let known = entries_of(&[("M1: V_GS", "a switch", Some(1.1))]);
    assert_eq!(judged_words(&mut report, "", &known), Vec::<String>::new());
    assert_eq!(report.terminals[0].known, "a switch");
    assert!(report.terminals[0].at_most.is_finite());
    assert_eq!(report.terminals[0].at_most, 1.1);
    assert_eq!(report.terminals[0].known_by, "M1: V_GS");
}

#[test]
fn listed_beyond_what_it_accepts() {
    let mut report = sky130_report();
    let known = entries_of(&[("M1: V_GS", "why", Some(1.05))]);
    assert_eq!(
        judged_words(&mut report, "", &known),
        [
            "M1: V_GS is 1.077 of its figure, more than the 1.05 that known_violations accepts: \
             M1: V_GS, 2.1 V, 1.08 of 1.95 V; typical at tt, 90 °C, vdd 1.949 V"
        ]
    );
}

#[test]
fn stale_entries() {
    let mut report = sky130_report();
    let known = entries_of(&[
        ("M1: V_GS", "why", Some(1.1)),
        ("M1: V_DS", "why", Some(1.1)),
        ("M1: V_GB", "why", Some(1.1)),
        ("M9: V_GS", "why", Some(1.1)),
    ]);
    assert_eq!(
        judged_words(&mut report, "", &known),
        [
            "known_violations lists M1: V_DS, which is 0.5128 of its figure: remove it from the \
             list",
            "known_violations lists M1: V_GB, which no figure holds: SkyWater's ranges give none",
            "known_violations lists M9: V_GS, which the voltage check doesn't measure in block on \
             sky130A",
        ]
    );
}

#[test]
fn the_opt_out() {
    let mut report = sky130_report();
    assert_eq!(
        judged_words(&mut report, "logic", &[]),
        [
            "//t:block's unchecked names electromigration ('logic'), which the voltages check \
             follows, but its spec declares the DC state typical, at which the voltages check \
             reads its devices' terminals' voltages: remove it from its exceptions file, or, \
             where the file's other targets keep it, narrow its entry's `target` to them"
        ]
    );
}

#[test]
fn an_error_fails_it() {
    let mut report = sky130_report();
    report.error = "//t:block on sky130A: its requirements don't set lifetime".into();
    let expected = report.error.clone();
    assert_eq!(judged_words(&mut report, "", &[]), [expected]);
}

// ForwardBiasTest

#[test]
fn a_stated_junction_past_its_figure_is_the_block_s() {
    let (mut report, held) = held_report(&forward(0.4, true), &Taken::default(), &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    assert_eq!(report.terminals.len(), 1);
    assert_eq!(
        (
            report.terminals[0].over,
            report.terminals[0].stated.as_str()
        ),
        (false, "a pad's")
    );
    assert_eq!(judged_words(&mut report, "", &[]), Vec::<String>::new());
    let text = summary(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[lines.len() - 2..],
        [
            "  Stated forward-biased, marked and ringed (ForwardBiased):",
            "    M1: forward V_DB, 0.4 V, 1.33 of 0.3 V; typical at tt: a pad's",
        ]
    );
}

#[test]
fn an_override_keeps_the_statement_held() {
    for (volts, fig) in [(0.4, 0.35), (0.25, 0.2)] {
        let taken = override_taken("estimated_forward_bias", "a test's", "core: nmos", fig);
        let (mut report, held) = held_report(&forward(volts, true), &taken, &Dict::new());
        assert_eq!(held_problems(&held), Vec::<String>::new(), "{volts} {fig}");
        assert_eq!(report.terminals.len(), 1);
        assert_eq!(
            (
                report.terminals[0].over,
                report.terminals[0].stated.as_str()
            ),
            (false, "a pad's"),
            "{volts} {fig}"
        );
        assert!(report.stale_forward_bias.is_empty(), "{volts} {fig}");
        assert_eq!(judged_words(&mut report, "", &[]), Vec::<String>::new());
    }
}

#[test]
fn an_item_s_entry_of_a_stated_junction_is_refused_unmarked() {
    // As a block that listed the junction, was refused, and then stated it:
    // the entry that stays is refused, whatever its at_most, and marks
    // nothing known.
    for most in [1.2, 1.5] {
        let (mut report, held) = held_report(&forward(0.4, true), &Taken::default(), &Dict::new());
        assert_eq!(held_problems(&held), Vec::<String>::new());
        let listed = entries_of(&[("M1: forward V_DB", "a test's", Some(most))]);
        let mut marks = Vec::new();
        let words = judge(&mut report, TARGET, "", &listed, &mut marks).unwrap();
        assert_eq!(
            words,
            [
                "known_violations lists M1: forward V_DB, which the block states \
                 forward-biased (ForwardBiased), so that its forward bias past its figure is \
                 the block's and needs no entry on sky130A: remove it from the list"
            ],
            "{most}"
        );
        assert!(
            !marks.iter().any(|m| matches!(m, Mark::Known { .. })),
            "{marks:?}"
        );
        assert!(report.terminals[0].known.is_empty());
        assert_eq!(report.terminals[0].stated, "a pad's");
    }
}

#[test]
fn an_item_s_entry_of_a_stated_junction_is_refused_by_any_of_its_findings() {
    // The junction's DC finding is over its figure, which the statement
    // makes the block's; its transient is further, within its tolerance, so
    // not over and not marked by the statement, and is the item's worst.
    let mut measured = forward(0.301, true);
    measured.terminals[0].beyond_v = 0.301;
    let mut transient = measured.terminals[0].clone();
    transient.volts = 0.305;
    transient.ratio = 0.305 / 0.3;
    transient.beyond_v = 0.295;
    transient.over = false;
    measured.transients.push(transient);
    let (mut report, held) = held_report(&measured, &Taken::default(), &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    assert_eq!(report.terminals[0].stated, "a pad's");
    assert_eq!(report.transients.last().unwrap().stated, "");
    let listed = entries_of(&[("M1: forward V_DB", "a test's", Some(1.5))]);
    let mut marks = Vec::new();
    let words = judge(&mut report, TARGET, "", &listed, &mut marks).unwrap();
    assert_eq!(
        words,
        [
            "known_violations lists M1: forward V_DB, which the block states forward-biased \
             (ForwardBiased), so that its forward bias past its figure is the block's and \
             needs no entry on sky130A: remove it from the list"
        ]
    );
    assert!(
        !marks.iter().any(|m| matches!(m, Mark::Known { .. })),
        "{marks:?}"
    );
    assert!(report.terminals[0].known.is_empty());
    assert!(report.transients.last().unwrap().known.is_empty());
}

#[test]
fn an_override_of_the_estimate_s_own_figure_leaves_it_the_estimate_s() {
    // The override is refused, and the finding stays held by the estimate,
    // which its failure names: not the block's own figure.
    let taken = override_taken("estimated_forward_bias", "a test's", "core: nmos", 0.3);
    let measured = forward(0.4, false);
    let (mut report, held) = held_report(&measured, &taken, &Dict::new());
    let problems = held_problems(&held);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("gives estimated_forward_bias's own figure of 'core: nmos'"),
        "{problems:?}"
    );
    assert!(!report.terminals[0].own_figure);
    assert_eq!(
        (report.terminals[0].limit_v, report.terminals[0].over),
        (measured.terminals[0].limit_v, true)
    );
    let words = judged_words(&mut report, "", &[]);
    assert!(
        words.iter().any(|w| w.starts_with(
            "M1: forward V_DB is forward-biased past its figure, which is the PDK package's \
             estimate (estimated_forward_bias);"
        )),
        "{words:?}"
    );
    // A decline clears the mark of a report that an own figure held before.
    let mut again = measured.clone();
    again.terminals[0].own_figure = true;
    let mut declined = Taken::default();
    declined
        .declined
        .set("estimated_forward_bias", "a test's".to_string());
    let (after, _) = held_report(&again, &declined, &Dict::new());
    assert!(!after.terminals[0].own_figure);
}

#[test]
fn a_stale_statement_fails_unless_listed() {
    let (mut report, held) = held_report(&forward(0.2, true), &Taken::default(), &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    let stale: Vec<&str> = report
        .stale_forward_bias
        .iter()
        .map(|s| s.item.as_str())
        .collect();
    assert_eq!(stale, ["M1: forward V_DB"]);
    assert_eq!(
        judged_words(&mut report, "", &[]),
        [
            "M1: forward V_DB is stated forward-biased (a pad's), but no condition of the bench \
             forward-biases it past its figure in block on sky130A: list the item in the \
             exceptions file with the evidence that the bench lacks, or remove the statement \
             (ForwardBiased)"
        ]
    );
    let keys: Vec<String> = entries(&report)
        .unwrap()
        .into_iter()
        .map(|e| e.key)
        .collect();
    assert_eq!(keys, ["M1: forward V_DB"]);
    let known = entries_of(&[(
        "M1: forward V_DB",
        "the pad's use, which no bench drives",
        None,
    )]);
    assert_eq!(judged_words(&mut report, "", &known), Vec::<String>::new());
    assert_eq!(
        report.stale_forward_bias[0].known,
        "the pad's use, which no bench drives"
    );
    let text = summary(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[lines.len() - 2..],
        [
            "  Stated forward-biased, for which the bench gives no evidence:",
            "    M1: forward V_DB: a pad's; known: the pad's use, which no bench drives",
        ]
    );
}

const ESTIMATE_WAY: &str = "give the block's own figure in an estimate_override of \
                            estimated_forward_bias, with why";

/// What an unstated junction past its figure fails with, by what its figure
/// is: the PDK package's estimate, the PDK's own figure, or the block's own
/// in place of the estimate.
#[test]
fn an_unstated_junction_past_its_figure_needs_the_statement() {
    let (report, held) = held_report(&forward(0.4, false), &Taken::default(), &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    let described = "M1: forward V_DB, 0.4 V, 1.33 of 0.3 V; typical at tt";
    let estimate = format!(
        "M1: forward V_DB is forward-biased past its figure, which is the PDK package's \
         estimate (estimated_forward_bias); GF180MCU's 14.3 asks a block to state such a \
         junction (ForwardBiased), marking its diffusion and ringing it, and on sky130A no \
         known_violations entry can accept it, so state it, or {ESTIMATE_WAY}: {described}"
    );
    let refusal = format!(
        "known_violations lists M1: forward V_DB, which can't accept it on sky130A: it is \
         forward-biased past its figure, and GF180MCU's 14.3 asks a block to state such a \
         junction (ForwardBiased): remove it from the list, and state it, or {ESTIMATE_WAY}"
    );
    // An item's entry accepts nothing of it, whatever its at_most, and marks
    // nothing known.
    for most in [0.5, 1.5, 100.0] {
        let known = entries_of(&[("M1: forward V_DB", "a test's", Some(most))]);
        let mut judged = report.clone();
        let mut marks = Vec::new();
        assert_eq!(
            judge(&mut judged, TARGET, "", &known, &mut marks).unwrap(),
            [estimate.clone(), refusal.clone()],
            "{most}"
        );
        assert_eq!(marks, [Mark::Cleared], "{most}");
        assert!(judged.terminals[0].known.is_empty(), "{most}");
        assert!(judged.terminals[0].known_by.is_empty(), "{most}");
    }
    let mut judged = report.clone();
    assert_eq!(
        judged_words(&mut judged, "", &[]),
        std::slice::from_ref(&estimate)
    );
    // Where the PDK's own figure holds it, there is no estimate to override.
    let mut pdk = report.clone();
    pdk.terminals[0].estimate.clear();
    pdk.estimated.clear();
    assert_eq!(
        judged_words(&mut pdk, "", &[]),
        [format!(
            "M1: forward V_DB is forward-biased past its figure; GF180MCU's 14.3 asks a block \
             to state such a junction (ForwardBiased), marking its diffusion and ringing it, \
             and on sky130A no known_violations entry can accept it, so state it: {described}"
        )]
    );
    // Where the block's own figure holds it, it is that figure to change.
    let taken = override_taken(
        "estimated_forward_bias",
        "a test's",
        "core: nmos",
        0.3 - 1e-3,
    );
    let (mut own, held) = held_report(&forward(0.4, false), &taken, &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    assert!(own.terminals[0].own_figure);
    let words = judged_words(&mut own, "", &[]);
    assert_eq!(words.len(), 1);
    assert!(
        words[0].starts_with(
            "M1: forward V_DB is forward-biased past its figure, which is the block's own \
             figure of estimated_forward_bias; GF180MCU's 14.3 asks a block to state such a \
             junction (ForwardBiased), marking its diffusion and ringing it, and on sky130A no \
             known_violations entry can accept it, so state it, or change the block's own \
             figure in its estimate_override of estimated_forward_bias, with why: "
        ),
        "{words:?}"
    );
    // Without a latchup_mark_source on the report, fall back to neutral wording.
    let mut without_source = forward(0.4, false);
    without_source.latchup_mark_source.clear();
    let (mut neutral, _) = held_report(&without_source, &Taken::default(), &Dict::new());
    assert_eq!(
        judged_words(&mut neutral, "", &[]),
        [estimate.replace("GF180MCU's 14.3", "the PDK's latch-up rule")]
    );
}

/// `kicked`'s block on a PDK that marks a forward-biased diffusion, whose M3
/// is forward-biased past its figure, which y puts there, unstated.
fn kicked_unstated() -> Report {
    let mut report = kicked();
    report.latchup_marked = true;
    report.latchup_mark_source = "GF180MCU's 14.3".into();
    report
}

/// The refusals among a verdict's words.
fn refusals(words: Vec<String>) -> Vec<String> {
    words
        .into_iter()
        .filter(|word| word.starts_with("known_violations lists"))
        .collect()
}

#[test]
fn a_node_s_entry_can_t_accept_an_unstated_junction() {
    let state = ": remove it from the list, and state it";
    let listed = entries_of(&[("y: PMOS forward bias", "a forward bias", Some(1.6))]);
    let mut report = kicked_unstated();
    let words = judged_words(&mut report, "", &listed);
    assert!(
        words
            .iter()
            .any(|w| w.starts_with("M3: forward V_DB is forward-biased past its figure;")),
        "{words:?}"
    );
    assert_eq!(
        refusals(words),
        [format!(
            "known_violations lists y: PMOS forward bias, which can't accept M3: forward V_DB on \
             sky130A: y puts it past its figure, and GF180MCU's 14.3 asks a block to state such \
             a junction (ForwardBiased){state}"
        )]
    );
    assert_eq!(report.transients[3].known, "");
    // The estimate that holds it can be given a figure of the block's own.
    let mut estimated = kicked_unstated();
    estimated.transients[3].estimate = "estimated_forward_bias".into();
    estimated.estimated.push(EstimatedFigure {
        hazard: "voltages".into(),
        figure: "core: pmos".into(),
        field: "forward_bias".into(),
        estimate: "estimated_forward_bias".into(),
        firmness: "Ledare's rough estimate".into(),
        held: 1,
        ..Default::default()
    });
    let words = judged_words(&mut estimated, "", &listed);
    assert!(
        words.iter().any(|w| w.starts_with(
            "M3: forward V_DB is forward-biased past its figure, which is the PDK package's \
             rough estimate (estimated_forward_bias);"
        )),
        "{words:?}"
    );
    assert_eq!(
        refusals(words),
        [format!(
            "known_violations lists y: PMOS forward bias, which can't accept M3: forward V_DB on \
             sky130A: y puts it past its figure, and GF180MCU's 14.3 asks a block to state such \
             a junction (ForwardBiased){state}, or {ESTIMATE_WAY}"
        )]
    );
    // A node that puts no item over its figure keeps its own refusal, and a
    // node that puts one that needs no statement there accepts it.
    let mut report = kicked_unstated();
    let listed = entries_of(&[
        ("z: PMOS forward bias", "why", Some(1.6)),
        ("y: overshoot", "a kick", Some(1.14)),
    ]);
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [
            "known_violations lists z: PMOS forward bias, but z puts no item over its figure by \
             PMOS forward bias in block on sky130A: remove it from the list"
        ]
    );
}

/// `kicked_unstated` with a thick-oxide M6 beside the core M3, both
/// forward-biased past the estimate's figure by y.
fn kicked_unstated_of_two_classes() -> Report {
    let mut report = kicked_unstated();
    report.transients[3].device_class = "core".into();
    report.transients[3].estimate = "estimated_forward_bias".into();
    report.transients[3].beyond_v = 0.149;
    let mut other = report.transients[3].clone();
    other.item = "M6: forward V_DB".into();
    other.device = "M6".into();
    other.device_class = "thick_oxide".into();
    report.transients.push(other);
    for figure in ["core: pmos", "thick_oxide: pmos"] {
        report.estimated.push(EstimatedFigure {
            hazard: "voltages".into(),
            figure: figure.into(),
            field: "forward_bias".into(),
            estimate: "estimated_forward_bias".into(),
            firmness: "Ledare's rough estimate".into(),
            held: 1,
            ..Default::default()
        });
    }
    report
}

#[test]
fn a_node_s_entry_over_junctions_on_both_kinds_of_figure_asks_for_both_steps() {
    let listed = entries_of(&[("y: PMOS forward bias", "a forward bias", Some(1.6))]);
    let refusal = |ways: &str| {
        format!(
            "known_violations lists y: PMOS forward bias, which can't accept M3: forward V_DB, \
             M6: forward V_DB on sky130A: y puts them past their figure, and GF180MCU's 14.3 \
             asks a block to state such a junction (ForwardBiased): remove it from the list, \
             and state them, or {ways}"
        )
    };
    // The block's own figure for the thick-oxide class, which M6 is still
    // past, beside the estimate's for the core class: the one entry of the
    // estimate takes both steps.
    let taken = override_taken(
        "estimated_forward_bias",
        "a test's",
        "thick_oxide: pmos",
        0.12,
    );
    let (mut report, _) = held_report(&kicked_unstated_of_two_classes(), &taken, &Dict::new());
    let m6 = report.transients.len() - 1;
    assert!(!report.transients[3].own_figure && report.transients[m6].own_figure);
    assert!(report.transients[m6].over);
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [refusal(
            "in the block's estimate_override of estimated_forward_bias give its own figure for \
             core: pmos and change that for thick_oxide: pmos, with why"
        )]
    );
    // Either kind alone names no class.
    let mut report = kicked_unstated_of_two_classes();
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [refusal(
            "give the block's own figure in an estimate_override of estimated_forward_bias, with why"
        )]
    );
    // Two estimates, one of each kind: a step for each, with its figure.
    let mut report = kicked_unstated_of_two_classes();
    report.transients[m6].estimate = "estimated_other_forward_bias".into();
    report.transients[m6].own_figure = true;
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [refusal(
            "give the block's own figure for core: pmos in an estimate_override of \
             estimated_forward_bias, and change the block's own figure for thick_oxide: pmos in \
             its estimate_override of estimated_other_forward_bias, each with why"
        )]
    );
}

#[test]
fn a_block_that_overrides_another_class_of_the_estimate_gives_the_figure_in_its_entry() {
    let listed = entries_of(&[("y: PMOS forward bias", "a forward bias", Some(1.6))]);
    // The block's own figure for the thick-oxide class holds M6 within its
    // figure; M3 of the core class is still past the estimate's.
    let taken = override_taken(
        "estimated_forward_bias",
        "a test's",
        "thick_oxide: pmos",
        0.2,
    );
    let (mut report, _) = held_report(&kicked_unstated_of_two_classes(), &taken, &Dict::new());
    let m6 = report.transients.len() - 1;
    assert!(report.transients[m6].own_figure && !report.transients[m6].over);
    assert!(report.transients[3].over && !report.transients[3].own_figure);
    let words = judged_words(&mut report, "", &listed);
    // The junction's failure line asks for the figure in the block's entry.
    assert!(
        words.iter().any(|w| w.starts_with("M3: forward V_DB is forward-biased past its figure, which is the PDK package's rough estimate (estimated_forward_bias);")
            && w.contains(
                "so state it, or give the block's own figure for core: pmos in its \
                 estimate_override of estimated_forward_bias, with why: "
            )),
        "{words:?}"
    );
    // The node's entry now covers M3 alone.
    assert_eq!(
        refusals(words),
        [
            "known_violations lists y: PMOS forward bias, which can't accept M3: forward V_DB on \
             sky130A: y puts it past its figure, and GF180MCU's 14.3 asks a block to state such \
             a junction (ForwardBiased): remove it from the list, and state it, or give the \
             block's own figure for core: pmos in its estimate_override of \
             estimated_forward_bias, with why"
        ]
    );
    // The entry gives the estimate's own figure for the core class too,
    // which the reader refuses: M3 stays the estimate's, and the words still
    // tell the figure in the entry, not a second figure of the class.
    let mut taken = taken;
    let figure = kicked_unstated_of_two_classes().transients[3].limit_v;
    taken
        .figures
        .get_mut("estimated_forward_bias")
        .unwrap()
        .set("core: pmos", figure);
    let unheld = kicked_unstated_of_two_classes();
    let held = hold(&unheld, &taken, &Dict::new());
    assert_eq!(held.issues.len(), 1, "{:?}", held.issues);
    let mut report = unheld.clone();
    apply_held(&mut report, &held.events);
    assert!(report.transients[3].over && !report.transients[3].own_figure);
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [
            "known_violations lists y: PMOS forward bias, which can't accept M3: forward V_DB on \
             sky130A: y puts it past its figure, and GF180MCU's 14.3 asks a block to state such \
             a junction (ForwardBiased): remove it from the list, and state it, or give the \
             block's own figure for core: pmos in its estimate_override of \
             estimated_forward_bias, with why"
        ]
    );
}

#[test]
fn a_step_of_several_classes_asks_for_a_figure_of_each() {
    let listed = entries_of(&[("y: PMOS forward bias", "a forward bias", Some(1.6))]);
    // Two classes on the estimate, which the block overrides for a third.
    let mut report = kicked_unstated_of_two_classes();
    let mut held = report.transients[3].clone();
    held.item = "M7: forward V_DB".into();
    held.device = "M7".into();
    held.device_class = "low_vt".into();
    held.own_figure = true;
    held.over = false;
    held.causes.clear();
    report.transients.push(held);
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [
            "known_violations lists y: PMOS forward bias, which can't accept M3: forward V_DB, \
             M6: forward V_DB on sky130A: y puts them past their figure, and GF180MCU's 14.3 \
             asks a block to state such a junction (ForwardBiased): remove it from the list, \
             and state them, or give the block's own figures for core: pmos and thick_oxide: \
             pmos in its estimate_override of estimated_forward_bias, with why"
        ]
    );
}

#[test]
fn a_node_s_entry_over_junctions_on_several_estimates_asks_for_a_step_each() {
    let listed = entries_of(&[("y: PMOS forward bias", "a forward bias", Some(1.6))]);
    // Both on an estimate, but not the same one: each needs its override.
    let mut report = kicked_unstated_of_two_classes();
    let m6 = report.transients.len() - 1;
    report.transients[m6].estimate = "estimated_other_forward_bias".into();
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [
            "known_violations lists y: PMOS forward bias, which can't accept M3: forward V_DB, \
             M6: forward V_DB on sky130A: y puts them past their figure, and GF180MCU's 14.3 \
             asks a block to state such a junction (ForwardBiased): remove it from the list, \
             and state them, or give the block's own figure for core: pmos in an \
             estimate_override of estimated_forward_bias, and give the block's own figure for \
             thick_oxide: pmos in an estimate_override of estimated_other_forward_bias, each \
             with why"
        ]
    );
}

#[test]
fn a_node_s_entry_over_a_junction_on_the_pdk_s_figure_asks_for_its_statement() {
    let listed = entries_of(&[("y: PMOS forward bias", "a forward bias", Some(1.6))]);
    let refusal = |ways: &str| {
        format!(
            "known_violations lists y: PMOS forward bias, which can't accept M3: forward V_DB, \
             M6: forward V_DB on sky130A: y puts them past their figure, and GF180MCU's 14.3 \
             asks a block to state such a junction (ForwardBiased): remove it from the list, \
             and {ways}"
        )
    };
    // M3 on the PDK's own figure, M6 on the estimate: the override settles
    // only M6.
    let mut report = kicked_unstated_of_two_classes();
    report.transients[3].estimate.clear();
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [refusal(
            "state M3: forward V_DB, which the PDK's own figure holds, and either state the \
             other or give the block's own figure in an estimate_override of \
             estimated_forward_bias, with why"
        )]
    );
    // Every junction on the PDK's own figure: the statement alone.
    let mut report = kicked_unstated_of_two_classes();
    let m6 = report.transients.len() - 1;
    report.transients[3].estimate.clear();
    report.transients[m6].estimate.clear();
    assert_eq!(
        refusals(judged_words(&mut report, "", &listed)),
        [refusal("state them")]
    );
}

#[test]
fn an_item_s_entry_can_t_accept_an_unstated_junction() {
    for most in [1.2, 1.6] {
        let listed = entries_of(&[("M3: forward V_DB", "why", Some(most))]);
        let mut report = kicked_unstated();
        let mut marks = Vec::new();
        let words = judge(&mut report, TARGET, "", &listed, &mut marks).unwrap();
        assert_eq!(
            refusals(words),
            [
                "known_violations lists M3: forward V_DB, which can't accept it on sky130A: it \
                 is forward-biased past its figure, and GF180MCU's 14.3 asks a block to state \
                 such a junction (ForwardBiased): remove it from the list, and state it"
            ],
            "{most}"
        );
        assert!(
            !marks.iter().any(|m| matches!(m, Mark::Known { .. })),
            "{marks:?}"
        );
        assert!(report.transients[3].known.is_empty());
    }
}

#[test]
fn what_to_list_names_the_statement() {
    let mut report = forward(0.4, false);
    report.terminals[0].causes.push(cause_of("a", 0.4, -0.4));
    report.terminals.push(Finding {
        item: "M2: V_GD".into(),
        device: "M2".into(),
        device_class: "core".into(),
        kind: "pmos".into(),
        quantity: "V_GD".into(),
        volts: 2.35,
        limit_v: 1.95,
        ratio: 2.35 / 1.95,
        over: true,
        state: "typical".into(),
        condition: "tt".into(),
        causes: vec![cause_of("a", 0.4, -0.4)],
        ..Default::default()
    });
    assert_eq!(cover(&report).unwrap(), [("a".into(), vec!["overshoot"])]);
    let keys: Vec<String> = entries(&report)
        .unwrap()
        .into_iter()
        .map(|e| e.key)
        .collect();
    assert_eq!(keys, ["a: overshoot", "M1: forward V_DB"]);
    let expected = "\
For voltages on sky130A, the new known_violation items for the target's exceptions file would be:
known_violation {
  check: \"voltages\"
  pdk: \"sky130A\"
  why: \"<why>\"
  item { name: \"a: overshoot\" at_most: 1.21 }
}
For voltages on sky130A, which marks a forward-biased diffusion and where no known_violations \
entry can accept a junction past its figure, the block's schematic would state each junction \
forward-biased, in its intents, with why, which marks its diffusion and rings its row:
    forward_biased(term(\"M1.d\"), why = \"<why>\"),  # M1: forward V_DB, 0.4 V, 1.33 of 0.3 V; typical at tt
Or, where the figure is the PDK package's estimate, an estimate_override of \
estimated_forward_bias in the target's exceptions file, with the block's own figure and why.";
    for known in [
        vec![],
        entries_of(&[("M1: forward V_DB", "a test's", Some(1.5))]),
    ] {
        let text = to_list_text(&report, &known, &Taken::default(), "");
        assert_eq!(text, expected);
    }
}

#[test]
fn a_placed_block_s_statement_is_in_its_module() {
    let mut report = forward(0.4, false);
    report.terminals[0].item = "X1/M1: forward V_SB".into();
    report.terminals[0].quantity = "forward V_SB".into();
    let text = to_list_text(&report, &[], &Taken::default(), "");
    let statements: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("forward_biased("))
        .collect();
    assert_eq!(
        statements,
        [
            "    forward_biased(term(\"M1.s\"), why = \"<why>\"),  # X1/M1: forward V_SB, 0.4 V, 1.33 of \
             0.3 V; typical at tt in X1's module"
        ]
    );
}

#[test]
fn a_stale_statement_beside_an_item_to_list() {
    let mut report = forward(0.2, true);
    report.terminals.push(Finding {
        item: "M2: V_GS".into(),
        device: "M2".into(),
        quantity: "V_GS".into(),
        volts: 2.1,
        limit_v: 1.95,
        ratio: 2.1 / 1.95,
        over: true,
        state: "typical".into(),
        condition: "tt".into(),
        ..Default::default()
    });
    let (report, held) = held_report(&report, &Taken::default(), &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    let keys: Vec<String> = entries(&report)
        .unwrap()
        .into_iter()
        .map(|e| e.key)
        .collect();
    assert_eq!(keys, ["M2: V_GS", "M1: forward V_DB"]);
    assert_eq!(
        to_list_text(&report, &[], &Taken::default(), ""),
        "\
For voltages on sky130A, the new known_violation items for the target's exceptions file would be:
known_violation {
  check: \"voltages\"
  pdk: \"sky130A\"
  why: \"<why>\"
  item { name: \"M2: V_GS\" at_most: 1.08 }  # no node puts it over its figure
}"
    );
}

#[test]
fn the_forward_bias_estimate_cant_be_declined() {
    let mut taken = Taken::default();
    taken
        .declined
        .set("estimated_forward_bias", "a test's".to_string());
    let held = hold(&forward(0.4, false), &taken, &Dict::new());
    assert_eq!(held.refused, None);
    assert_eq!(
        held.issues,
        [Issue {
            estimate: "estimated_forward_bias".to_string(),
            message: "the target declines estimated_forward_bias on sky130A, whose figure tells \
                      which junctions are forward-biased, which GF180MCU's 14.3 asks a block to \
                      state: give the figure of the block's own, with why, in its place"
                .to_string(),
            figure: "core: nmos".to_string(),
            quantity: "forward V_DB".into(),
        }]
    );
    let mut without_source = forward(0.4, false);
    without_source.latchup_mark_source.clear();
    let neutral = hold(&without_source, &taken, &Dict::new());
    assert_eq!(
        neutral.issues,
        [Issue {
            estimate: "estimated_forward_bias".to_string(),
            message: "the target declines estimated_forward_bias on sky130A, whose figure tells \
                      which junctions are forward-biased, which the PDK's latch-up rule asks a \
                      block to state: give the figure of the block's own, with why, in its place"
                .to_string(),
            figure: "core: nmos".to_string(),
            quantity: "forward V_DB".into(),
        }]
    );
}

#[test]
fn elsewhere_the_figure_s_concessions_hold() {
    let mut raw = forward(0.4, false);
    raw.latchup_marked = false;
    let (mut report, held) = held_report(&raw, &Taken::default(), &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    let known = entries_of(&[("M1: forward V_DB", "a test's", Some(1.5))]);
    assert_eq!(judged_words(&mut report, "", &known), Vec::<String>::new());
}

// TransientsTest

#[test]
fn transients_judged() {
    let mut report = switching();
    let known = entries_of(&[("M1: V_GS", "why", Some(1.1))]);
    assert_eq!(
        judged_words(&mut report, "", &known),
        [
            "M1: V_DS is over its figure, which no node puts there and known_violations doesn't \
             list on sky130A: M1: V_DS, 2.2 V, 1.13 of 1.95 V; cycling at ss, 90 °C, vdd 1.949 V, \
             0.25 ns into its period",
            "M2: V_DS is over its figure, which no node puts there and known_violations doesn't \
             list on sky130A: M2: V_DS, 2 V, 1.03 of 1.95 V; cycling at ss, 90 °C, vdd 1.949 V, \
             0.25 ns into its period",
        ]
    );
}

#[test]
fn transients_listed_by_their_worst() {
    let mut report = switching();
    let listed = entries_of(&[
        ("M1: V_GS", "why", Some(1.1)),
        ("M1: V_DS", "why", Some(1.2)),
        ("M2: V_DS", "why", Some(1.1)),
    ]);
    assert_eq!(judged_words(&mut report, "", &listed), Vec::<String>::new());
    let transient_known: Vec<&str> = report
        .transients
        .iter()
        .filter(|f| f.item == "M1: V_DS")
        .map(|f| f.known.as_str())
        .collect();
    let terminal_known: Vec<&str> = report
        .terminals
        .iter()
        .filter(|f| f.item == "M1: V_DS")
        .map(|f| f.known.as_str())
        .collect();
    assert_eq!(transient_known, ["why"]);
    assert_eq!(terminal_known, ["why"]);
    let mut stricter = switching();
    let tighter = entries_of(&[
        ("M1: V_GS", "why", Some(1.1)),
        ("M1: V_DS", "why", Some(1.1)),
        ("M2: V_DS", "why", Some(1.1)),
    ]);
    assert_eq!(
        judged_words(&mut stricter, "", &tighter),
        [
            "M1: V_DS is 1.128 of its figure, more than the 1.1 that known_violations accepts: \
             M1: V_DS, 2.2 V, 1.13 of 1.95 V; cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into \
             its period"
        ]
    );
}

#[test]
fn the_margin_is_two_tolerances() {
    assert_eq!(TOLERANCES, 2.0);
    let gate = Finding {
        volts: 2.2,
        limit_v: 1.95,
        ..Default::default()
    };
    let gate_tr = margin(&gate, 1.949, TRANSIENT_RELTOL).unwrap();
    let gate_tr_expected = 2.0 * (1e-3 * (2.2 + 3.898) + 2e-6) / 1.95;
    assert!(gate_tr.is_finite());
    assert!((gate_tr - gate_tr_expected).abs() < 1e-12, "{gate_tr}");
    let fwd = Finding {
        volts: 0.12,
        limit_v: 0.1,
        ..Default::default()
    };
    let found = margin(&fwd, 1.949, TRANSIENT_RELTOL).unwrap();
    let fwd_expected = 2.0 * (1e-3 * (0.12 + 3.898) + 2e-6) / 0.1;
    assert!(found.is_finite());
    assert!((found - fwd_expected).abs() < 1e-12, "{found}");
    assert!(found > 0.08, "{found}");
    assert_eq!(at_most(1.2, found), Ok(1.29));
    let gate_dc = margin(&gate, 1.949, STATIC_RELTOL).unwrap();
    let gate_dc_expected = 2.0 * (1e-6 * (2.2 + 3.898) + 2e-6) / 1.95;
    assert!(gate_dc.is_finite());
    assert!((gate_dc - gate_dc_expected).abs() < 1e-12, "{gate_dc}");
    for (ratio, m, expected) in [
        (1.0, 0.006, 1.01),
        (1.035, 0.005, 1.04),
        (1.0499999778, 0.006, 1.06),
        (3.6317, 0.08, 3.72),
    ] {
        let got = at_most(ratio, m).unwrap();
        assert!(got.is_finite());
        assert_eq!(got, expected, "{ratio}");
    }
}

#[test]
fn what_to_list_where_no_node_puts_it() {
    assert_eq!(
        to_list_text(
            &switching(),
            &entries_of(&[("M1: V_GS", "a switch", Some(1.1))]),
            &Taken::default(),
            "",
        ),
        "\
For voltages on sky130A, the new known_violation items for the target's exceptions file would be:
known_violation {
  check: \"voltages\"
  pdk: \"sky130A\"
  why: \"<why>\"
  item { name: \"M1: V_DS\" at_most: 1.14 }  # no node puts it over its figure
  item { name: \"M2: V_DS\" at_most: 1.04 }  # no node puts it over its figure
}"
    );
    let listed = entries_of(&[
        ("M1: V_GS", "why", Some(1.1)),
        ("M1: V_DS", "why", Some(1.13)),
        ("M2: V_DS", "why", Some(1.03)),
    ]);
    assert_eq!(
        to_list_text(&switching(), &listed, &Taken::default(), ""),
        ""
    );
}

#[test]
fn a_forward_bias_to_list() {
    let mut report = switching();
    report.transients.push(Finding {
        item: "M3: forward V_DB".into(),
        device: "M3".into(),
        kind: "pmos".into(),
        quantity: "forward V_DB".into(),
        volts: 0.112,
        limit_v: 0.1,
        ratio: 1.12,
        over: true,
        state: "cycling".into(),
        condition: "ss, 90 °C, vdd 1.949 V".into(),
        time_s: Some(0.5e-9),
        causes: vec![cause_of("y", 0.112, 2.061)],
        ..Default::default()
    });
    assert_eq!(
        to_list_text(&report, &[], &Taken::default(), ""),
        "\
For voltages on sky130A, the new known_violation items for the target's exceptions file would be:
known_violation {
  check: \"voltages\"
  pdk: \"sky130A\"
  why: \"<why>\"
  item { name: \"y: PMOS forward bias\" at_most: 1.21 }
  item { name: \"M1: V_DS\" at_most: 1.14 }  # no node puts it over its figure
  item { name: \"M1: V_GS\" at_most: 1.08 }  # no node puts it over its figure
  item { name: \"M2: V_DS\" at_most: 1.04 }  # no node puts it over its figure
}"
    );
}

#[test]
fn an_item_worst_at_a_dc_state() {
    let mut report = switching();
    for (is_transient, ratio, state) in [(false, 1.0999, "typical"), (true, 1.0995, "cycling")] {
        let f = Finding {
            item: "M4: V_GS".into(),
            device: "M4".into(),
            quantity: "V_GS".into(),
            volts: ratio * 1.95,
            limit_v: 1.95,
            ratio,
            over: true,
            state: state.into(),
            condition: "tt, 90 °C, vdd 1.949 V".into(),
            ..Default::default()
        };
        if is_transient {
            report.transients.push(f);
        } else {
            report.terminals.push(f);
        }
    }
    let held_m = margin(report.terminals.last().unwrap(), 1.9494, STATIC_RELTOL).unwrap();
    assert_eq!(at_most(1.0999, held_m), Ok(1.1));
    assert_eq!(entry_at_most(&report, "M4: V_GS"), Ok(1.11));
    let listed = to_list_text(&report, &[], &Taken::default(), "");
    let lines: Vec<&str> = listed.lines().collect();
    assert!(
        lines.contains(
            &"  item { name: \"M4: V_GS\" at_most: 1.11 }  # no node puts it over its figure"
        ),
        "{listed}"
    );
}

#[test]
fn what_no_entry_accepts() {
    let mut report = switching();
    report.transients[2].ratio = f64::INFINITY;
    let found = to_list_text(&report, &[], &Taken::default(), "");
    let lines: Vec<&str> = found.lines().collect();
    assert!(
        lines.contains(&"# M2: V_DS is infinitely over its figure, which no entry accepts"),
        "{found}"
    );
    let known = entries_of(&[
        ("M1: V_GS", "why", Some(1.1)),
        ("M1: V_DS", "why", Some(1.14)),
    ]);
    assert_eq!(
        to_list_text(&report, &known, &Taken::default(), ""),
        "# M2: V_DS is infinitely over its figure, which no entry accepts"
    );
}

// SummaryTest

#[test]
fn no_published_source_is_not_presented_as_a_pdk_limit() {
    let mut report = estimated();
    report.source.clear();
    assert_eq!(
        summary(&report).lines().next(),
        Some("Voltages of block on sky130A, no published PDK voltage figure")
    );
}

#[test]
fn summary_what_it_says() {
    let report = switching();
    let text = summary(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "Voltages of block on sky130A, held to SkyWater's device details (model validity, not \
             limits for a device's life)",
            "  At the use's highest supply, 1.949 V, each class:",
            "    core: supply, 1.949 V, 1 of 1.95 V (its V_GS)",
            "  At the DC states, typical, at tt, 90 °C, vdd 1.949 V, the worst of each quantity:",
            "    M1: V_GS, 2.1 V, 1.08 of 1.95 V; typical at tt, 90 °C, vdd 1.949 V",
            "    M1: V_DS, 1 V, 0.513 of 1.95 V",
            "    M1: V_GB, 1.9 V, unchecked: SkyWater's ranges give none",
            "  1 item over their figures",
            "    no node beyond the supplies, 1 item:",
            "      typical at tt, 90 °C, vdd 1.949 V:",
            "        M1: V_GS, 2.1 V, 1.08 of 1.95 V",
            "  Over the periods of the activities cycling, at tt, 90 °C, vdd 1.949 V, the worst \
             of each quantity:",
            "    M1: V_GS, 1.9 V, 0.974 of 1.95 V; cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns \
             into its period",
            "    M1: V_DS, 2.2 V, 1.13 of 1.95 V; cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns \
             into its period",
            "  2 items over their figures",
            "    no node beyond the supplies, 2 items:",
            "      cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its period:",
            "        M1: V_DS, 2.2 V, 1.13 of 1.95 V",
            "        M2: V_DS, 2 V, 1.03 of 1.95 V",
        ]
    );
    let unchecked = Report {
        cell: "block".into(),
        pdk: "sky130A".into(),
        unchecked: "no spec".into(),
        ..Default::default()
    };
    assert_eq!(
        summary(&unchecked),
        "Voltages of block on sky130A: unchecked: no spec"
    );
}

#[test]
fn summary_by_node() {
    let mut report = kicked();
    assert_eq!(
        judged_words(&mut report, "", &nodes_known()),
        Vec::<String>::new()
    );
    let text = summary(&report);
    let lines: Vec<&str> = text.lines().collect();
    let over = lines
        .iter()
        .position(|&l| l == "  5 items over their figures, from 3 nodes")
        .expect("over header");
    assert_eq!(
        lines[over + 1..],
        [
            "    y, 2 items:",
            "      cycling at ss, 90 °C, vdd 1.949 V, 0.5 ns into its period:",
            "        M3: forward V_DB, 0.15 V, 1.5 of 0.1 V, y at 2.149 V; known, at most 1.6: a \
             forward bias",
            "      cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its period:",
            "        M1: V_GS, 2.2 V, 1.13 of 1.95 V, y at 2.199 V; known, at most 1.14: a kick",
            "    x or y, 1 item:",
            "      cycling at ff, 90 °C, vdd 1.949 V, 1 ns into its period:",
            "        M1: V_GD, 2.1 V, 1.08 of 1.95 V, x at 2.099 V, y at 2.099 V; known, at most \
             1.08 by x: overshoot: an output",
            "    z, 1 item:",
            "      cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its period:",
            "        M2: V_DS, 2 V, 1.03 of 1.95 V, z at -0.3 V; known, at most 1.03: a tail",
            "    no node beyond the supplies, 1 item:",
            "      cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its period:",
            "        M5: V_DS, 2.05 V, 1.05 of 1.95 V; known, at most 1.06: why",
        ]
    );
}

#[test]
fn summary_a_rows_own_voltage() {
    let mut report = kicked();
    report.states.push("typical".into());
    for (item, volts, node, node_v, period) in [
        ("M6: V_GS", 2.0, "q", 2.0, false),
        ("M6: V_GS", 2.0 - 1e-6, "q", 2.05, true),
        ("M7: V_GS", 2.1, "", 0.0, false),
        ("M7: V_GS", 2.1 - 1e-6, "r", 2.12, true),
    ] {
        let (device, quantity) = split_item(item);
        let mut finding = Finding {
            item: item.into(),
            device: device.into(),
            quantity: quantity.into(),
            volts,
            limit_v: 1.95,
            ratio: volts / 1.95,
            over: true,
            state: if period { "cycling" } else { "typical" }.into(),
            condition: "ss, 90 °C, vdd 1.949 V".into(),
            causes: if node.is_empty() {
                vec![]
            } else {
                vec![cause_of(node, node_v - 1.9494, node_v)]
            },
            ..Default::default()
        };
        if period {
            finding.time_s = Some(0.5e-9);
            report.transients.push(finding);
        } else {
            report.terminals.push(finding);
        }
    }
    let text = summary(&report);
    let lines: Vec<&str> = text.lines().collect();
    for expected in [
        "        M6: V_GS, 2 V, 1.03 of 1.95 V, q at 2 V",
        "        M6: V_GS, 2 V, 1.03 of 1.95 V, q at 2.05 V",
        "        M7: V_GS, 2.1 V, 1.08 of 1.95 V, r at 2.12 V",
    ] {
        assert!(
            lines.contains(&expected),
            "missing {expected:?} in:\n{text}"
        );
    }
}

// NodesTest

#[test]
fn the_nodes_that_cover_every_item_of_kicked() {
    let report = kicked();
    let covers: Vec<(String, Vec<String>)> = coverage(&report)
        .into_iter()
        .map(|(item, found)| {
            (
                item,
                found
                    .into_iter()
                    .map(|(l, i, c)| list(&report, l)[i].causes[c].node.clone())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        covers,
        [
            ("M1: V_GS".into(), vec!["y".into()]),
            ("M1: V_GD".into(), vec!["x".into(), "y".into()]),
            ("M2: V_DS".into(), vec!["z".into()]),
            ("M3: forward V_DB".into(), vec!["y".into()]),
            ("M4: V_GS".into(), vec![]),
            ("M5: V_DS".into(), vec![]),
        ]
    );
    let causes: Vec<&str> = report
        .transients
        .iter()
        .map(|f| cause(f).unwrap())
        .collect();
    assert_eq!(
        causes,
        [
            "overshoot",
            "overshoot",
            "overshoot",
            "PMOS forward bias",
            "overshoot",
            "overshoot",
        ]
    );
    assert_eq!(
        node_entry("X1/mid: PMOS forward bias"),
        Some(("X1/mid", "PMOS forward bias"))
    );
    assert_eq!(
        node_entry("X1/mid: NMOS forward bias"),
        Some(("X1/mid", "NMOS forward bias"))
    );
    assert_eq!(node_entry("X1/M3: V_GS"), None);
    assert_eq!(node_entry("X1/mid: forward bias"), None);
}

#[test]
fn a_finding_as_bad_as_the_worst_covers_it_too() {
    let dc = |volts: f64| Finding {
        item: "M6: V_GS".into(),
        device: "M6".into(),
        quantity: "V_GS".into(),
        volts,
        limit_v: 1.95,
        ratio: volts / 1.95,
        over: true,
        state: "typical".into(),
        condition: "ss, 90 °C, vdd 1.949 V".into(),
        ..Default::default()
    };
    let tr = |volts: f64| Finding {
        item: "M6: V_GS".into(),
        device: "M6".into(),
        quantity: "V_GS".into(),
        volts,
        limit_v: 1.95,
        ratio: volts / 1.95,
        over: true,
        state: "cycling".into(),
        condition: "ss, 90 °C, vdd 1.949 V".into(),
        time_s: Some(0.5e-9),
        causes: vec![cause_of("q", volts - 1.949, volts)],
        ..Default::default()
    };
    let mut report = kicked();
    report.states.push("typical".into());
    report.terminals.push(dc(2.0));
    report.transients.push(tr(2.0 - 1e-6));
    let m6_nodes = |r: &Report| -> Vec<String> {
        coverage(r)
            .into_iter()
            .find(|(item, _)| item == "M6: V_GS")
            .unwrap()
            .1
            .into_iter()
            .map(|(l, i, c)| list(r, l)[i].causes[c].node.clone())
            .collect()
    };
    assert_eq!(m6_nodes(&report), ["q"]);
    let mut listed = nodes_known();
    listed.extend(entries_of(&[("q: overshoot", "a kick", Some(1.03))]));
    assert_eq!(judged_words(&mut report, "", &listed), Vec::<String>::new());
    let mut far = kicked();
    far.states.push("typical".into());
    far.terminals.push(dc(2.0));
    far.transients.push(tr(1.96));
    assert_eq!(m6_nodes(&far), Vec::<String>::new());
}

#[test]
fn any_node_that_covers_it_accepts_it() {
    let mut report = kicked();
    assert_eq!(
        judged_words(&mut report, "", &nodes_known()),
        Vec::<String>::new()
    );
    let by: Vec<(&str, &str)> = report
        .transients
        .iter()
        .map(|f| (f.item.as_str(), f.known_by.as_str()))
        .collect();
    assert_eq!(
        by,
        [
            ("M1: V_GS", "y: overshoot"),
            ("M1: V_GD", "x: overshoot"),
            ("M2: V_DS", "z: overshoot"),
            ("M3: forward V_DB", "y: PMOS forward bias"),
            ("M4: V_GS", ""),
            ("M5: V_DS", "M5: V_DS"),
        ]
    );
    let without_x: Vec<_> = nodes_known()
        .into_iter()
        .filter(|(k, _)| k.as_str() != "x: overshoot")
        .collect();
    let mut fresh = kicked();
    assert_eq!(
        judged_words(&mut fresh, "", &without_x),
        Vec::<String>::new()
    );
}

#[test]
fn strict_both_ways() {
    let mut report = kicked();
    let listed = entries_of(&[
        ("y: overshoot", "why", Some(1.13)),
        ("y: PMOS forward bias", "why", Some(1.2)),
        ("z: PMOS forward bias", "why", Some(1.1)),
        ("M1: V_GS", "why", Some(1.2)),
        ("M5: V_DS", "why", Some(1.06)),
    ]);
    assert_eq!(
        judged_words(&mut report, "", &listed),
        [
            "known_violations lists M1: V_GS, which y puts over its figure: list the node and its \
             cause, y: overshoot, not the item",
            "known_violations lists z: PMOS forward bias, but z puts no item over its figure by \
             PMOS forward bias in block on sky130A: remove it from the list",
            "M2: V_DS is over its figure, which z puts there by overshoot, which known_violations \
             doesn't list on sky130A: M2: V_DS, 2 V, 1.03 of 1.95 V; cycling at ss, 90 °C, vdd \
             1.949 V, 0.25 ns into its period",
            "M3: forward V_DB is 1.5 of its figure, more than the 1.2 that known_violations \
             accepts of y: PMOS forward bias: M3: forward V_DB, 0.15 V, 1.5 of 0.1 V; cycling at \
             ss, 90 °C, vdd 1.949 V, 0.5 ns into its period",
        ]
    );
}

#[test]
fn a_forward_bias_by_its_polarity() {
    let mut report = kicked();
    report.transients.push(Finding {
        item: "M6: forward V_SB".into(),
        device: "M6".into(),
        kind: "nmos".into(),
        quantity: "forward V_SB".into(),
        volts: 0.35,
        limit_v: 0.3,
        ratio: 0.35 / 0.3,
        over: true,
        state: "cycling".into(),
        condition: "ff, 90 °C, vdd 1.949 V".into(),
        time_s: Some(1.5e-9),
        causes: vec![cause_of("y", 0.35, -0.35)],
        ..Default::default()
    });
    let tail_causes: Vec<&str> = report.transients[report.transients.len() - 4..]
        .iter()
        .map(|f| cause(f).unwrap())
        .collect();
    assert_eq!(
        tail_causes,
        [
            "PMOS forward bias",
            "overshoot",
            "overshoot",
            "NMOS forward bias"
        ]
    );
    assert_eq!(
        judged_words(&mut report, "", &nodes_known()),
        [
            "M6: forward V_SB is over its figure, which y puts there by NMOS forward bias, which \
             known_violations doesn't list on sky130A: M6: forward V_SB, 0.35 V, 1.17 of 0.3 V; \
             cycling at ff, 90 °C, vdd 1.949 V, 1.5 ns into its period"
        ]
    );
    let known_by = |r: &Report, item: &str| -> String {
        r.transients
            .iter()
            .find(|f| f.item == item)
            .unwrap()
            .known_by
            .clone()
    };
    assert_eq!(
        known_by(&report, "M3: forward V_DB"),
        "y: PMOS forward bias"
    );
    assert_eq!(known_by(&report, "M6: forward V_SB"), "");
    assert_eq!(
        cover(&report).unwrap(),
        [
            (
                "y".into(),
                vec!["NMOS forward bias", "PMOS forward bias", "overshoot"]
            ),
            ("z".into(), vec!["overshoot"]),
        ]
    );
    let y_entries: Vec<(String, Vec<String>)> = entries(&report)
        .unwrap()
        .into_iter()
        .filter(|e| e.node == "y")
        .map(|e| {
            (
                e.key,
                e.findings
                    .into_iter()
                    .map(|k| at(&report, k).item.clone())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        y_entries,
        [
            (
                "y: NMOS forward bias".into(),
                vec!["M6: forward V_SB".into()]
            ),
            (
                "y: PMOS forward bias".into(),
                vec!["M3: forward V_DB".into()]
            ),
            (
                "y: overshoot".into(),
                vec!["M1: V_GS".into(), "M1: V_GD".into()]
            ),
        ]
    );
    let listed = to_list_text(&report, &[], &Taken::default(), "");
    let lines: Vec<&str> = listed.lines().collect();
    for line in [
        "  item { name: \"y: NMOS forward bias\" at_most: 1.2 }",
        "  item { name: \"y: PMOS forward bias\" at_most: 1.59 }",
        "  item { name: \"y: overshoot\" at_most: 1.14 }",
    ] {
        assert!(lines.contains(&line), "missing {line:?} in:\n{listed}");
    }
    let mut own = nodes_known();
    own.extend(entries_of(&[(
        "y: NMOS forward bias",
        "an NMOS's",
        Some(1.25),
    )]));
    assert_eq!(judged_words(&mut report, "", &own), Vec::<String>::new());
    assert_eq!(
        known_by(&report, "M3: forward V_DB"),
        "y: PMOS forward bias"
    );
    assert_eq!(
        known_by(&report, "M6: forward V_SB"),
        "y: NMOS forward bias"
    );
    let nmos_only: Vec<_> = own
        .iter()
        .filter(|(k, _)| k.as_str() != "y: PMOS forward bias")
        .cloned()
        .collect();
    assert_eq!(
        judged_words(&mut report, "", &nmos_only),
        [
            "M3: forward V_DB is over its figure, which y puts there by PMOS forward bias, which \
             known_violations doesn't list on sky130A: M3: forward V_DB, 0.15 V, 1.5 of 0.1 V; \
             cycling at ss, 90 °C, vdd 1.949 V, 0.5 ns into its period"
        ]
    );
    let mut base = kicked();
    assert_eq!(
        judged_words(&mut base, "", &own),
        [
            "known_violations lists y: NMOS forward bias, but y puts no item over its figure by \
             NMOS forward bias in block on sky130A: remove it from the list"
        ]
    );
}

#[test]
fn entries_share_the_node_cover_and_individual_items() {
    let report = kicked();
    let found = entries(&report).unwrap();
    let keys: Vec<&str> = found.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "y: PMOS forward bias",
            "y: overshoot",
            "z: overshoot",
            "M5: V_DS"
        ]
    );
    let items: Vec<Vec<&str>> = found
        .iter()
        .map(|e| {
            e.findings
                .iter()
                .map(|&k| at(&report, k).item.as_str())
                .collect()
        })
        .collect();
    assert_eq!(
        items,
        vec![
            vec!["M3: forward V_DB"],
            vec!["M1: V_GS", "M1: V_GD"],
            vec!["M2: V_DS"],
            vec!["M5: V_DS"],
        ]
    );
    assert_eq!(
        (found[0].node.as_str(), found[0].cause.as_str()),
        ("y", "PMOS forward bias")
    );
    let last = found.last().unwrap();
    assert_eq!((last.node.as_str(), last.cause.as_str()), ("", ""));
}

#[test]
fn an_infinite_ratio_is_counted_individually_but_not_listed() {
    let mut report = kicked();
    let f = report
        .transients
        .iter_mut()
        .find(|f| f.item == "M3: forward V_DB")
        .unwrap();
    f.ratio = f64::INFINITY;
    let found = entries(&report).unwrap();
    let keys: Vec<&str> = found.iter().map(|e| e.key.as_str()).collect();
    assert!(!keys.contains(&"y: PMOS forward bias"), "{keys:?}");
    let individual = found
        .iter()
        .find(|e| e.key == "M3: forward V_DB")
        .expect("individual entry");
    assert_eq!(
        (individual.node.as_str(), individual.cause.as_str()),
        ("", "")
    );
    let listed = to_list_text(&report, &[], &Taken::default(), "");
    assert!(
        listed.lines().any(
            |l| l == "# M3: forward V_DB is infinitely over its figure, which no entry accepts"
        ),
        "{listed}"
    );
}

#[test]
fn nodes_what_to_list() {
    let report = kicked();
    assert_eq!(
        cover(&report).unwrap(),
        [
            ("y".into(), vec!["PMOS forward bias", "overshoot"]),
            ("z".into(), vec!["overshoot"]),
        ]
    );
    let m1_gs = entry_at_most(&report, "M1: V_GS").unwrap();
    let m1_gd = entry_at_most(&report, "M1: V_GD").unwrap();
    let m3 = entry_at_most(&report, "M3: forward V_DB").unwrap();
    let m2 = entry_at_most(&report, "M2: V_DS").unwrap();
    let m5 = entry_at_most(&report, "M5: V_DS").unwrap();
    let past = m1_gs.max(m1_gd);
    assert_eq!(
        to_list_text(
            &report,
            &entries_of(&[("z: overshoot", "a tail", Some(1.02))]),
            &Taken::default(),
            "stage_fast",
        ),
        format!(
            "For voltages on sky130A, the new known_violation items for the target's exceptions \
             file would be:\n\
             known_violation {{\n  \
               check: \"voltages\"\n  \
               pdk: \"sky130A\"\n  \
               target: \"stage_fast\"\n  \
               why: \"<why>\"\n  \
               item {{ name: \"y: PMOS forward bias\" at_most: {} }}\n  \
               item {{ name: \"y: overshoot\" at_most: {} }}\n  \
               item {{ name: \"M5: V_DS\" at_most: {} }}  # no node puts it over its figure\n\
             }}\n\
             To update existing items for voltages on sky130A:\n  \
               item {{ name: \"z: overshoot\" at_most: {} }}  # listed: \"a tail\"",
            python_format::format_g(m3),
            python_format::format_g(past),
            python_format::format_g(m5),
            python_format::format_g(m2),
        )
    );
    assert_eq!(
        to_list_text(&kicked(), &nodes_known(), &Taken::default(), ""),
        ""
    );
}

#[test]
fn to_list_skips_findings_already_accepted_by_another_node() {
    let mut report = switching();
    for f in report.terminals.iter_mut().chain(&mut report.transients) {
        if f.item == "M1: V_GS" {
            f.causes
                .extend([cause_of("a", 0.1, 2.05), cause_of("b", 0.1, 2.05)]);
        }
    }
    let listed_ok = to_list_text(
        &report,
        &entries_of(&[("b: overshoot", "already covers M1", Some(1.5))]),
        &Taken::default(),
        "",
    );
    assert_eq!(
        listed_ok,
        "\
For voltages on sky130A, the new known_violation items for the target's exceptions file would be:
known_violation {
  check: \"voltages\"
  pdk: \"sky130A\"
  why: \"<why>\"
  item { name: \"M1: V_DS\" at_most: 1.14 }  # no node puts it over its figure
  item { name: \"M2: V_DS\" at_most: 1.04 }  # no node puts it over its figure
}"
    );
    let listed_low = to_list_text(
        &report,
        &entries_of(&[
            ("b: overshoot", "too low", Some(1.01)),
            ("M1: V_DS", "why", Some(1.5)),
            ("M2: V_DS", "why", Some(1.5)),
        ]),
        &Taken::default(),
        "",
    );
    assert_eq!(
        listed_low,
        "\
To update existing items for voltages on sky130A:
  item { name: \"b: overshoot\" at_most: 1.08 }  # listed: \"too low\""
    );
    let listed_stale_individual = to_list_text(
        &report,
        &entries_of(&[
            ("M1: V_GS", "old individual", Some(1.01)),
            ("M1: V_DS", "why", Some(1.5)),
            ("M2: V_DS", "why", Some(1.5)),
        ]),
        &Taken::default(),
        "",
    );
    assert_eq!(
        listed_stale_individual,
        "\
For voltages on sky130A, the new known_violation items for the target's exceptions file would be:
known_violation {
  check: \"voltages\"
  pdk: \"sky130A\"
  why: \"<why>\"
  item { name: \"a: overshoot\" at_most: 1.08 }
}"
    );
    let accepted = entries_of(&[
        ("a: overshoot", "node cover", Some(1.08)),
        ("M1: V_DS", "why", Some(1.5)),
        ("M2: V_DS", "why", Some(1.5)),
    ]);
    assert_eq!(
        judged_words(&mut report, "", &accepted),
        Vec::<String>::new()
    );
}

// AsTakenTest

#[test]
fn an_invalid_override_retains_its_estimate_figure_and_quantity() {
    let taken = override_taken(
        "estimated_gate_body_voltage",
        "the same figure",
        "core: nmos",
        1.95,
    );
    let held = hold(&estimated(), &taken, &Dict::new());
    assert_eq!(held.refused, None);
    assert_eq!(
        held.issues,
        [Issue {
            estimate: "estimated_gate_body_voltage".to_string(),
            message: "the target gives estimated_gate_body_voltage's own figure of 'core: \
                      nmos', 1.95 V, on sky130A: a block overrides an estimate with a figure of \
                      its own, or takes it"
                .to_string(),
            figure: "core: nmos".to_string(),
            quantity: "V_GB".into(),
        }]
    );
}

#[test]
fn a_decline_leaves_its_items_unchecked_in_its_words() {
    let mut taken = Taken::default();
    taken
        .declined
        .set("estimated_gate_body_voltage", "a test's".to_string());
    let (report, held) = held_report(&estimated(), &taken, &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    let found = report
        .terminals
        .iter()
        .find(|f| f.quantity == "V_GB")
        .expect("V_GB");
    assert_eq!(
        found.unchecked,
        "The PDK package's rough estimate declined, as its exceptions file lists: a test's"
    );
    assert!(found.limit_v.is_finite() && found.ratio.is_finite());
    assert_eq!((found.limit_v, found.ratio, found.over), (0.0, 0.0, false));
}

#[test]
fn an_override_holds_an_item_to_the_blocks_figure() {
    let gate_body = |r: &Report| {
        r.terminals
            .iter()
            .find(|f| f.quantity == "V_GB")
            .expect("V_GB")
            .clone()
    };
    let taken_low = override_taken("estimated_gate_body_voltage", "a test's", "core: nmos", 1.8);
    let (report, held) = held_report(&estimated(), &taken_low, &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    let found = gate_body(&report);
    assert!(found.limit_v.is_finite());
    assert_eq!(found.limit_v, 1.8);
    assert!(found.over);
    // By `beyond_v` (1.898 < 1.899), not `volts` (1.9 > 1.899).
    let taken_within = override_taken(
        "estimated_gate_body_voltage",
        "a test's",
        "core: nmos",
        1.899,
    );
    let (report, held) = held_report(&estimated(), &taken_within, &Dict::new());
    assert_eq!(held_problems(&held), Vec::<String>::new());
    assert!(!gate_body(&report).over);
}

#[test]
fn what_nothing_rests_on_is_refused() {
    let unheld = override_taken("estimated_gate_body_voltage", "a test's", "core: pmos", 2.0);
    assert_eq!(
        held_problems(&hold(&estimated(), &unheld, &Dict::new())),
        [
            "the target gives its own figure of estimated_gate_body_voltage's 'core: pmos' on \
             sky130A, which held no item: remove it"
        ]
    );
    let same = override_taken(
        "estimated_gate_body_voltage",
        "a test's",
        "core: nmos",
        1.95,
    );
    assert_eq!(
        held_problems(&hold(&estimated(), &same, &Dict::new())),
        [
            "the target gives estimated_gate_body_voltage's own figure of 'core: nmos', 1.95 V, \
             on sky130A: a block overrides an estimate with a figure of its own, or takes it"
        ]
    );
    let mut declined_est = Taken::default();
    declined_est
        .declined
        .set("estimated_gate_body_voltage", "a test's".to_string());
    assert_eq!(
        held_problems(&hold(&sky130_report(), &declined_est, &Dict::new())),
        [
            "the target declines estimated_gate_body_voltage on sky130A, which the voltages \
             check didn't hold: remove it"
        ]
    );
}

// OwnFiguresTest

#[test]
fn an_item_within_own_figure_needs_no_entry() {
    let (mut report, held) = held_report(&owned(), &Taken::default(), &core_figure(1.1, 0.05));
    assert!(held.figure_problems.is_empty());
    let by_item = |item: &str| {
        report
            .transients
            .iter()
            .find(|f| f.item == item)
            .expect(item)
            .clone()
    };
    let gs = by_item("M1: V_GS");
    assert!(!gs.over);
    assert!(gs.transient_figure.met);
    assert!(gs.transient_figure.peak.is_finite());
    assert_eq!(gs.transient_figure.peak, 1.1);
    for beyond in ["M1: V_GD", "M2: V_DS"] {
        let f = by_item(beyond);
        assert!(f.over, "{beyond}");
        assert!(f.transient_figure.is_set(), "{beyond}");
        assert!(!f.transient_figure.met, "{beyond}");
    }
    for fwd in ["M3: forward V_DB", "M4: forward V_SB"] {
        let f = by_item(fwd);
        assert!(f.over, "{fwd}");
        assert!(!f.transient_figure.is_set(), "{fwd}");
    }
    let listed = entries_of(&[
        ("x: overshoot", "an output", Some(1.14)),
        ("z: overshoot", "a tail", Some(1.03)),
        ("y: PMOS forward bias", "a forward bias", Some(1.6)),
        ("w: NMOS forward bias", "an NMOS's forward bias", Some(1.25)),
    ]);
    assert_eq!(judged_words(&mut report, "", &listed), Vec::<String>::new());
    let mut with_stale = listed;
    with_stale.extend(entries_of(&[("y: overshoot", "a kick", Some(1.08))]));
    assert_eq!(
        judged_words(&mut report, "", &with_stale),
        [
            "known_violations lists y: overshoot, but y puts no item over its figure by \
             overshoot in block on sky130A: remove it from the list"
        ]
    );
}

#[test]
fn own_figure_peak_is_held_within_the_tolerance() {
    for (peak, met) in [(2.0965 / 1.95, true), (2.0955 / 1.95, false)] {
        let (report, _) = held_report(&owned(), &Taken::default(), &core_figure(peak, 0.05));
        assert_eq!(report.transients[0].transient_figure.met, met, "{peak}");
    }
}

#[test]
fn a_figure_that_holds_nothing_is_refused() {
    let mut both = core_figure(1.1, 0.05);
    both.set(
        "thick_oxide",
        TransientFigure {
            peak: 1.1,
            duty: 0.05,
            why: "the models a little past them".to_string(),
        },
    );
    assert_eq!(
        held_problems(&hold(&owned(), &Taken::default(), &both)),
        [
            "the target gives its own figure for thick_oxide's transients on sky130A, but no \
             item of the class is over its DC figure over the activities' periods: remove it"
        ]
    );
    assert_eq!(
        held_problems(&hold(&owned(), &Taken::default(), &core_figure(1.01, 0.01))),
        [
            "the target gives its own figure for core's transients on sky130A, which none of the \
             3 items that it holds meets: raise it, with why, or remove it and list them"
        ]
    );
    let mut errored = owned();
    errored.error = "no lifetime".into();
    let mut thick = Dict::new();
    thick.set(
        "thick_oxide",
        TransientFigure {
            peak: 1.1,
            duty: 0.05,
            why: "the models a little past them".to_string(),
        },
    );
    assert_eq!(
        held_problems(&hold(&errored, &Taken::default(), &thick)),
        Vec::<String>::new()
    );
}

#[test]
fn own_figures_what_it_says() {
    let (mut report, _) = held_report(&owned(), &Taken::default(), &core_figure(1.1, 0.05));
    assert_eq!(
        describe(&report.transients[0]),
        "M1: V_GS, 2.1 V, 1.08 of 1.95 V; cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its \
         period; past it for 3 % of a period, 60 ps, cycling at ss, 90 °C, vdd 1.949 V; within \
         the block's own figure for core's transients, at most 1.1 of 1.95 V for at most 5 % of \
         a period"
    );
    assert_eq!(
        describe(&report.transients[1]),
        "M1: V_GD, 2.2 V, 1.13 of 1.95 V; cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its \
         period; past it for 2 % of a period, 40 ps, cycling at ss, 90 °C, vdd 1.949 V; beyond \
         the block's own figure for core's transients, at most 1.1 of 1.95 V for at most 5 % of \
         a period"
    );
    report.transients[2].past.get_or_insert_default().seconds = 1.35e-8;
    assert_eq!(
        describe(&report.transients[2]),
        "M2: V_DS, 2 V, 1.03 of 1.95 V; cycling at ss, 90 °C, vdd 1.949 V, 0.25 ns into its \
         period; past it for 8 % of a period, 13.5 ns, cycling at ss, 90 °C, vdd 1.949 V; beyond \
         the block's own figure for core's transients, at most 1.1 of 1.95 V for at most 5 % of \
         a period"
    );
    let text = summary(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines.contains(
            &"  core's transients by the block's own figure, at most 1.1 of the figure that holds \
              each at DC for at most 5 % of a period, in place of it: 1 of 3 items within it; the \
              models a little past them"
        ),
        "{text}"
    );
}

#[test]
fn the_least_figure_to_suggest() {
    let report = owned();
    let peak = report.transients[..3]
        .iter()
        .map(|f| {
            at_most(
                f.ratio,
                margin(f, report.supply_v, TRANSIENT_RELTOL).unwrap(),
            )
            .unwrap()
        })
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(peak.is_finite());
    assert_eq!(
        least_figures(&report, &Taken::default()).unwrap(),
        [("core".into(), (peak, 0.09, 3))]
    );
    let listed = to_list_text(&report, &[], &Taken::default(), "");
    let expected_tail = format!(
        "For reference, covering all eligible transients on sky130A requires the following \
         figures with margin. Replace an existing figure only if the new peak and duty are justified.\n\
         transient_figure {{  # 3 items over DC\n  \
         pdk: \"sky130A\"\n  \
         device_class: \"core\"\n  \
         peak: {}\n  \
         duty: 0.09\n  \
         why: \"<why>\"\n\
         }}",
        python_format::format_g(peak)
    );
    assert!(
        listed.ends_with(&expected_tail),
        "expected tail:\n{expected_tail}\ngot:\n{listed}"
    );
    let listed_targeted = to_list_text(&report, &[], &Taken::default(), "block");
    let expected_targeted_tail = format!(
        "For reference, covering all eligible transients on sky130A requires the following \
         figures with margin. Replace an existing figure only if the new peak and duty are justified.\n\
         transient_figure {{  # 3 items over DC\n  \
         pdk: \"sky130A\"\n  \
         target: \"block\"\n  \
         device_class: \"core\"\n  \
         peak: {}\n  \
         duty: 0.09\n  \
         why: \"<why>\"\n\
         }}",
        python_format::format_g(peak)
    );
    assert!(
        listed_targeted.ends_with(&expected_targeted_tail),
        "expected tail:\n{expected_targeted_tail}\ngot:\n{listed_targeted}"
    );
    let (all_within, _) = held_report(&owned(), &Taken::default(), &core_figure(1.2, 0.1));
    assert_eq!(
        least_figures(&all_within, &Taken::default()).unwrap(),
        Vec::new()
    );
}

#[test]
fn replacement_figure_includes_inherited_peaks_but_listings_do_not() {
    let taken = Taken::default();
    let (full, _) = held_report(&owned(), &taken, &core_figure(1.1, 0.05));
    let mut residual = full.clone();
    // Inherit the highest peak, leaving the longest duty with the parent.
    residual.transients.remove(1);
    let list = |report: &Report| {
        to_list_with_section(report, &full, &[], &taken, "", &|_| {
            pool_reading::Section::KnownViolations
        })
        .unwrap()
    };
    let text = list(&residual);
    assert!(
        text.contains(
            "3 items over DC, 2 beyond the stated figure, 1 inherited, 1 left for the parent"
        ),
        "{text}"
    );
    assert!(
        text.contains("Changing the core figure stops inheritance"),
        "{text}"
    );
    assert!(text.contains("peak: 1.14"), "{text}");
    assert!(text.contains("duty: 0.09"), "{text}");
    assert!(!text.contains("x: overshoot"), "{text}");
    assert!(text.contains("z: overshoot"), "{text}");
    // Only the forward-bias findings still need listings.
    residual.transients.remove(1);
    assert!(!list(&residual).contains("transient_figure {"));
}

#[test]
fn the_least_figure_holds_the_items_that_meet_the_blocks_too() {
    let (report, _) = held_report(&owned(), &Taken::default(), &core_figure(1.1, 0.05));
    let least = least_figures(&report, &Taken::default()).unwrap();
    assert_eq!(least, least_figures(&owned(), &Taken::default()).unwrap());
    assert_eq!(least.len(), 1);
    let (peak, duty, count) = least[0].1;
    assert_eq!(count, 3);
    let (again_report, again_held) =
        held_report(&owned(), &Taken::default(), &core_figure(peak, duty));
    assert!(again_held.figure_problems.is_empty());
    let still_over: Vec<&str> = again_report
        .transients
        .iter()
        .filter(|f| f.over)
        .map(|f| f.item.as_str())
        .collect();
    assert_eq!(still_over, ["M3: forward V_DB", "M4: forward V_SB"]);
}

#[test]
fn no_figure_holds_an_item_past_it_for_every_period() {
    let mut report = owned();
    report.transients[2].past.get_or_insert_default().fraction = 0.995;
    let least = least_figures(&report, &Taken::default()).unwrap();
    assert_eq!(least.len(), 1);
    let (_, duty, count) = least[0].1;
    assert!(duty.is_finite());
    assert!(duty >= 1.0, "{duty}");
    assert_eq!(count, 3);
    let listed = to_list_text(&report, &[], &Taken::default(), "");
    let lines: Vec<&str> = listed.lines().collect();
    assert!(
        lines.contains(
            &"# core: 3 items over DC. No figure covers them with the suggested margin, \
              as duty must be below 1."
        ),
        "{listed}"
    );
    assert!(!listed.contains("transient_figure {"), "{listed}");
}

#[test]
fn own_figure_duty_is_held_at_its_figure() {
    for (duty, met) in [(0.03, true), (0.0299, false)] {
        let (report, _) = held_report(&owned(), &Taken::default(), &core_figure(1.1, duty));
        assert_eq!(report.transients[0].transient_figure.met, met, "{duty}");
    }
}

#[test]
fn an_item_that_the_blocks_override_of_an_estimate_holds() {
    let (raw, taken) = overridden();
    let (alone_report, _) = held_report(&raw, &taken, &Dict::new());
    assert!(alone_report.transients.last().unwrap().over);
    let (report, held) = held_report(&raw, &taken, &core_figure(1.1, 0.05));
    assert_eq!(held_problems(&held), Vec::<String>::new());
    let gate_body = report.transients.last().unwrap();
    assert!(gate_body.over);
    assert!(!gate_body.transient_figure.is_set());
    assert!(report.transients[0].transient_figure.met);
    let (without, _) = held_report(&owned(), &Taken::default(), &core_figure(1.1, 0.05));
    let least = least_figures(&report, &taken).unwrap();
    assert_eq!(least, least_figures(&without, &Taken::default()).unwrap());
    assert_eq!(least.len(), 1);
    assert_eq!((least[0].1.1, least[0].1.2), (0.09, 3));
    let listed = to_list_text(&report, &[], &taken, "");
    assert!(listed.contains("transient_figure {  # 3 items"), "{listed}");
    assert!(listed.contains("  device_class: \"core\""), "{listed}");
}

// SortTest

fn sort_lt(a: &(f64, f64, &str), b: &(f64, f64, &str)) -> bool {
    if a.0 != b.0 {
        return a.0 < b.0;
    }
    if a.1 != b.1 {
        return a.1 < b.1;
    }
    a.2 < b.2
}

fn sort_indices(keys: &[(f64, f64, &str)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    python_sort::sort(&mut order, |&a, &b| sort_lt(&keys[a], &keys[b]));
    order
}

fn check_sort_cases(cases: &[python_sort_cases_rust_proto::ledare::SortCase]) {
    for case in cases {
        let keys: Vec<(f64, f64, &str)> = case
            .keys
            .iter()
            .map(|k| {
                (
                    f64::from_bits(k.first_bits),
                    f64::from_bits(k.second_bits),
                    k.item.as_str(),
                )
            })
            .collect();
        let expected: Vec<usize> = case.expected_order.iter().map(|&i| i as usize).collect();
        assert_eq!(sort_indices(&keys), expected, "{}", case.label);
    }
}

fn python_sort_oracle() -> python_sort_cases_rust_proto::ledare::PythonSortCases {
    use buffa::Message;
    python_sort_cases_rust_proto::ledare::PythonSortCases::decode_from_slice(
        &signoff_fixtures::bytes("ledare/signoff/voltages", "python_sort_cases.binpb"),
    )
    .expect("CPython's sort cases decode")
}

/// CPython 3.12's `sorted` on keys `(-ratio, -volts, item)` holding NaNs,
/// infinities and signed zeros across all 78 sizes `[0..70, 100, 127, 128, 129,
/// 200, 257, 500, 1000] x 3` trials from `voltages_reading_test.py`.
#[test]
fn python_s_sort_of_keys_that_may_hold_a_nan() {
    let oracle = python_sort_oracle();
    assert_eq!(oracle.nan_cases.len(), 78 * 3);
    assert_eq!(oracle.nan_cases.last().unwrap().keys.len(), 1000);
    check_sort_cases(&oracle.nan_cases);
}

/// CPython 3.12's `sorted` on long ascending and descending runs whose merges
/// gallop in both `merge_lo` and `merge_hi`, with 2% NaNs across `(100, 300,
/// 1000, 3000) x 4` trials from `voltages_reading_test.py`.
#[test]
fn python_s_sort_of_runs_that_gallop() {
    let oracle = python_sort_oracle();
    assert_eq!(oracle.gallop_cases.len(), 4 * 4);
    assert_eq!(oracle.gallop_cases.last().unwrap().keys.len(), 3000);
    check_sort_cases(&oracle.gallop_cases);
}

// UnknownFieldsTest

#[test]
fn unknown_fields_of_the_report_and_of_a_finding() {
    use buffa::Message;
    // Unknown varint fields on a finding (field 98) and on the report (field 99);
    // wrong-wire-type stripping on raw bytes lives in `report_files::known_fields`.
    let add_unknown = |report: &mut Report| {
        let mut finding_bytes = report.transients[0].encode_to_vec();
        finding_bytes.extend_from_slice(b"\x90\x06\x01");
        report.transients[0] = Finding::decode_from_slice(&finding_bytes).unwrap();
        let mut report_bytes = report.encode_to_vec();
        report_bytes.extend_from_slice(b"\x98\x06\x01");
        *report = Report::decode_from_slice(&report_bytes).unwrap();
    };
    let mut dirty = owned();
    add_unknown(&mut dirty);
    assert!(!dirty.__buffa_unknown_fields.is_empty());
    assert!(!dirty.transients[0].__buffa_unknown_fields.is_empty());

    let figures = core_figure(1.1, 0.05);
    let (dirty_report, dirty_held) = held_report(&dirty, &Taken::default(), &figures);
    let (mut expected_report, clean_held) = held_report(&owned(), &Taken::default(), &figures);
    assert_eq!(dirty_held, clean_held);
    assert_eq!(
        dirty_report.__buffa_unknown_fields,
        dirty.__buffa_unknown_fields
    );
    assert_eq!(
        dirty_report.transients[0].__buffa_unknown_fields,
        dirty.transients[0].__buffa_unknown_fields
    );
    add_unknown(&mut expected_report);
    assert_eq!(dirty_report, expected_report);

    let mut dirty_judged = dirty_report.clone();
    let mut clean_judged = held_report(&owned(), &Taken::default(), &figures).0;
    assert_eq!(
        judged_words(&mut dirty_judged, "", &[]),
        judged_words(&mut clean_judged, "", &[])
    );
    assert_eq!(summary(&dirty_judged), summary(&clean_judged));
    assert_eq!(
        to_list_text(&dirty_judged, &[], &Taken::default(), TARGET),
        to_list_text(&clean_judged, &[], &Taken::default(), TARGET)
    );
}

// CopyTest

#[test]
fn the_constants_match_python_tolerances_and_words() {
    use buffa::Message;
    use python_constants_rust_proto::ledare::PythonConstants;
    let python = PythonConstants::decode_from_slice(&signoff_fixtures::bytes(
        "ledare/signoff/voltages",
        "python_constants.binpb",
    ))
    .expect("Python's constants decode");
    assert_eq!(
        CAUSES,
        ["NMOS forward bias", "PMOS forward bias", "overshoot"]
    );
    assert_eq!(TOLERANCES, 2.0);
    assert_eq!(DUTY_MARGIN, 0.01);
    assert_eq!(STATIC_RELTOL.to_bits(), python.static_reltol.to_bits());
    assert_eq!(
        TRANSIENT_RELTOL.to_bits(),
        python.transient_reltol.to_bits()
    );
    assert_eq!(VNTOL.to_bits(), python.vntol.to_bits());
    assert_eq!(READS, "its devices' terminals' voltages");
    assert_eq!(SUBJECT, "device");
}

// AgainTest

#[test]
fn holding_twice() {
    let (report, taken) = overridden();
    let measured = report.clone();
    let figures = core_figure(1.1, 0.05);
    let (first_report, first) = held_report(&report, &taken, &figures);
    assert_eq!(held_problems(&first), Vec::<String>::new());
    assert_ne!(first_report, measured);
    assert_eq!(report, measured);
    let _ = held_report(&report, &Taken::default(), &Dict::new());
    let (second_report, second) = held_report(&report, &taken, &figures);
    assert_eq!(second, first);
    assert_eq!(second_report, first_report);
    assert_eq!(report, measured);
}

#[test]
fn judging_twice() {
    let mut raw = switching();
    raw.forward_biased.push(ForwardBiasStatement {
        item: "M9: forward V_DB".into(),
        why: "a pad's".into(),
        ..Default::default()
    });
    let (held, _) = held_report(&raw, &Taken::default(), &Dict::new());
    let stale: Vec<&str> = held
        .stale_forward_bias
        .iter()
        .map(|s| s.item.as_str())
        .collect();
    assert_eq!(stale, ["M9: forward V_DB"]);
    let listed = entries_of(&[
        ("M1: V_GS", "why", Some(1.1)),
        ("M1: V_DS", "why", Some(1.2)),
        ("M2: V_DS", "a tail", Some(1.1)),
        (
            "M9: forward V_DB",
            "the pad's use, which no bench drives",
            None,
        ),
    ]);
    let other = entries_of(&[("M1: V_GS", "another why", Some(1.15))]);
    let judge_all = |listings: &[&[(String, pool_reading::Listed)]]| -> (Report, Vec<String>) {
        let mut judging = held.clone();
        let mut problems = Vec::new();
        for known in listings {
            problems = judged_words(&mut judging, "", known);
        }
        (judging, problems)
    };
    let (first, first_problems) = judge_all(&[&listed]);
    assert_eq!(first_problems, Vec::<String>::new());
    assert_eq!(
        first.stale_forward_bias[0].known,
        "the pad's use, which no bench drives"
    );
    assert_eq!(
        judge_all(&[&listed, &listed]),
        (first.clone(), first_problems.clone())
    );
    let (alone, alone_problems) = judge_all(&[&other]);
    assert_eq!(alone_problems.len(), 3);
    assert_eq!(alone.stale_forward_bias[0].known, "");
    assert_eq!(
        judge_all(&[&listed, &other]),
        (alone.clone(), alone_problems)
    );
    assert_eq!(
        judge_all(&[&listed, &other, &listed]),
        (first.clone(), first_problems)
    );
    assert_ne!(alone, first);
}

// DurationTest

#[test]
fn in_the_smallest_unit_below_1000() {
    for (seconds, text) in [
        (1.33e-16, "0.000133 ps"),
        (3.82e-10, "382 ps"),
        (0.9996e-9, "1 ns"),
        (1.35e-8, "13.5 ns"),
        (2.5e-6, "2.5 µs"),
    ] {
        assert_eq!(duration(seconds), text, "{seconds}");
    }
}

/// `known_issues_with_section`, `preflight_with_section`, and
/// `to_list_with_section` route items into `known_violations` or
/// `guideline_declines` according to the caller's section function.
#[test]
fn section_override_names_guideline_declines_and_splits_to_list() {
    let mut found = report();
    found.terminals[0].causes = vec![cause_of("y", 0.5, 2.0)];
    let section = |item: &str| {
        if item.starts_with("y:") || item == "M1: V_GS" {
            pool_reading::Section::GuidelineDeclines
        } else {
            pool_reading::Section::KnownViolations
        }
    };
    let mut marks = Vec::new();
    let issues = known_issues_with_section(
        &mut found,
        &entries_of(&[
            ("y: overshoot", "too low", Some(1.0)),
            ("M9: V_GS", "gone", None),
        ]),
        &pool_reading::InheritanceNotes::default(),
        &mut marks,
        &section,
    )
    .expect("known_issues_with_section");
    let texts: Vec<&str> = issues.iter().map(|(_, text)| text.as_str()).collect();
    assert!(
        texts.iter().any(|t| {
            t.contains(
                "M1: V_GS is 1.5 of its figure, more than the 1 that guideline_declines accepts",
            )
        }),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| {
            t.contains(
                "M2: V_GS is over its figure, which no node puts there and known_violations doesn't list on gf180mcuD"
            )
        }),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| { t.contains("known_violations lists M9: V_GS, which") }),
        "{texts:?}"
    );
    let mut unlisted_marks = Vec::new();
    let unlisted_issues = known_issues_with_section(
        &mut found,
        &entries_of(&[]),
        &pool_reading::InheritanceNotes::default(),
        &mut unlisted_marks,
        &section,
    )
    .expect("known_issues_with_section unlisted");
    let unlisted_texts: Vec<&str> = unlisted_issues
        .iter()
        .map(|(_, text)| text.as_str())
        .collect();
    assert!(
        unlisted_texts.iter().any(|t| {
            t.contains(
                "M1: V_GS is over its figure, which y puts there by overshoot, which guideline_declines doesn't list on gf180mcuD"
            )
        }),
        "{unlisted_texts:?}"
    );

    let to_list_out =
        to_list_with_section(&found, &found, &[], &Taken::default(), TARGET, &section)
            .expect("to_list_with_section");
    let expected_known_block = concat!(
        "For voltages on gf180mcuD, the new known_violation items for the target's exceptions ",
        "file would be:\n",
        "known_violation {\n",
        "  check: \"voltages\"\n",
        "  pdk: \"gf180mcuD\"\n",
        "  target: \"//t:block\"\n",
        "  why: \"<why>\"\n",
        "  item { name: \"M2: V_GS\" at_most: 1.21 }  # no node puts it over its figure\n",
        "}",
    );
    let expected_guideline_block = concat!(
        "For voltages on gf180mcuD, the new guideline_decline items for the target's exceptions ",
        "file would be:\n",
        "guideline_decline {\n",
        "  check: \"voltages\"\n",
        "  pdk: \"gf180mcuD\"\n",
        "  target: \"//t:block\"\n",
        "  why: \"<why>\"\n",
        "  item { name: \"y: overshoot\" at_most: 1.51 }\n",
        "}",
    );
    assert!(
        to_list_out.starts_with(&format!(
            "{expected_known_block}\n{expected_guideline_block}"
        )),
        "{to_list_out}"
    );

    // Opt-out preflight names `guideline_declines` for guideline-classified items.
    let mut opted = report();
    opted.device_count = 2;
    let mut opt_marks = Vec::new();
    let pre = preflight_with_section(
        &mut opted,
        TARGET,
        "opted out",
        &entries_of(&[("M1: V_GS", "why", None)]),
        &mut opt_marks,
        &section,
    );
    let err = pre.expect("opt-out with listed item fails");
    assert!(
        err.iter()
            .any(|p| p.contains("guideline_declines lists M1: V_GS")),
        "{err:?}"
    );
}
