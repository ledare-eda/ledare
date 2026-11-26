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
