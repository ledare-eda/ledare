//! The voltages' holding held to voltages_reading.py's words and marks;
//! voltages_reading_test.py holds the binding to them, and the parity probe
//! to base's.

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

fn words(all: &[Bytes]) -> Vec<String> {
    all.iter()
        .map(|w| String::from_utf8(w.clone()).unwrap())
        .collect()
}

fn own(figure: &[u8], value: f64) -> Taken {
    let mut taken = Taken::default();
    taken.overridden.set(b"e", b"why".to_vec());
    let mut given = Dict::new();
    given.set(figure, value);
    taken.figures.set(b"e", given);
    taken
}

#[test]
fn a_decline_leaves_each_finding_unchecked() {
    let mut taken = Taken::default();
    taken.declined.set(b"e", b"for speed".to_vec());
    let held = hold(&report(), &taken, &Dict::new());
    let why = b"Ledare's rough estimate declined, as its BUILD.bazel lists: for speed".to_vec();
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
    let held = hold(&report(), &own(b"core: nmos", 2.0), &Dict::new());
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
    let mut taken = own(b"core: nmos", 1.0 * (1.0 + 1e-10));
    taken.figures.get_mut(b"e").unwrap().set(b"core: pmos", 1.0);
    let held = hold(&report(), &taken, &Dict::new());
    let messages: Vec<String> = held
        .issues
        .iter()
        .map(|i| String::from_utf8(i.message.clone()).unwrap())
        .collect();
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
fn a_transient_meets_its_class_s_own_figure() {
    let mut figures = Dict::new();
    figures.set(
        b"core",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: b"brief".to_vec(),
        },
    );
    figures.set(
        b"thick",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: b"none".to_vec(),
        },
    );
    let held = hold(&report(), &Taken::default(), &figures);
    assert_eq!(
        held.events[0],
        Event::Transient {
            at: 0,
            peak: 1.3,
            duty: 0.05,
            why: b"brief".to_vec(),
            met: true,
        }
    );
    assert_eq!(
        words(&held.figure_problems),
        [
            "the target gives its own figure for thick's transients on gf180mcuD, but no item of \
          the class is over its DC figure over the activities' periods: remove it"
        ]
    );
    // Beyond its duty, none that it holds meets it.
    figures.get_mut(b"core").unwrap().duty = 0.01;
    figures = {
        let mut only = Dict::new();
        only.set(b"core", figures.get(b"core").unwrap().clone());
        only
    };
    let held = hold(&report(), &Taken::default(), &figures);
    assert_eq!(
        words(&held.figure_problems),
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
    taken.declined.set(b"x", b"none".to_vec());
    let mut figures = Dict::new();
    figures.set(
        b"core",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: Vec::new(),
        },
    );
    let held = hold(&odd, &own(b"core: nmos", 2.0), &figures);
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
        b"core",
        TransientFigure {
            peak: 1.3,
            duty: 0.05,
            why: Vec::new(),
        },
    );
    let held = hold(&forward, &Taken::default(), &figures);
    assert_eq!(held.events, [Event::StaleCleared]);
}

/// An override of an estimate that held nothing is stale, as a decline is.
#[test]
fn an_override_of_what_held_nothing_is_stale() {
    let mut taken = Taken::default();
    taken.overridden.set(b"gone", b"why".to_vec());
    let held = hold(&report(), &taken, &Dict::new());
    let messages: Vec<String> = held
        .issues
        .iter()
        .map(|i| String::from_utf8(i.message.clone()).unwrap())
        .collect();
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

fn entries_of(names: &[(&str, &str, Option<f64>)]) -> Vec<(Bytes, pool_reading::Listed)> {
    names
        .iter()
        .map(|(name, why, at_most)| {
            (
                name.as_bytes().to_vec(),
                pool_reading::Listed {
                    why: why.as_bytes().to_vec(),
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
                why: b"kicked".to_vec(),
                at_most: 1.6,
                by: b"y: overshoot".to_vec(),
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
    let words: Vec<String> = issues
        .iter()
        .map(|(_, w)| String::from_utf8(w.clone()).unwrap())
        .collect();
    assert_eq!(
        words[0],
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
        entry_at_most(&report(), b"gone"),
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
        (Raised::Key("it's".into()), "KeyError", "\"it's\""),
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
        assert_eq!(raised.python(), (class, words.as_bytes().to_vec()));
    }
}

// What a Rust caller reads of the Python's marks (the sign-off table's,
// proposals/signoff_table_in_rust.md, MRs 10 and 11).

/// `hold`'s copy, as `as_taken` and `own_figures` mark it in `hold`.
fn held_copy(report: &Report, taken: &Taken, figures: &Dict<TransientFigure>) -> Report {
    let mut copy = report.clone();
    let mut events = Vec::new();
    as_taken(&mut copy, taken, &mut events);
    let _ = own_figures(&mut copy, figures, taken, &mut events);
    copy
}

fn figure(peak: f64, duty: f64, why: &[u8]) -> Dict<TransientFigure> {
    let mut figures = Dict::new();
    figures.set(
        b"core",
        TransientFigure {
            peak,
            duty,
            why: why.to_vec(),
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
    declined.declined.set(b"e", b"for speed".to_vec());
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
        (report(), own(b"core: nmos", 2.0), Dict::new()),
        (report(), Taken::default(), figure(1.3, 0.05, b"brief")),
        (report(), Taken::default(), figure(1.3, 0.01, b"brief")),
        (stated, own(b"core: nmos", 1.2), figure(1.3, 0.05, b"")),
        (odd, own(b"core: nmos", 2.0), figure(1.3, 0.05, b"")),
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
            Mark::Unchecked(why) => report.unchecked = String::from_utf8(why.clone()).unwrap(),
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
                report.stale_forward_bias[*at].known = String::from_utf8(why.clone()).unwrap();
            }
            Mark::Known {
                at,
                why,
                at_most,
                by,
            } => {
                let marked = &mut list_mut(report, at.0)[at.1];
                marked.known = String::from_utf8(why.clone()).unwrap();
                marked.at_most = *at_most;
                marked.known_by = String::from_utf8(by.clone()).unwrap();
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
