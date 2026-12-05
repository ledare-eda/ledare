// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier line, a guideline against Ledare's estimates, ported
//! from table_test.py's HotCarriersTest on its report made up for it; what
//! only the report decides of its items, held from that report; and its
//! structure held to its words, each check by a mutation that leaves them.

use hot_carriers_report_rust_proto::ledare::{HotCarrierDevice, HotCarrierPoint};
use listing::Taken;
use signoff_table_rust_proto::ledare::signoff::table::{Rating, held_estimate};

use super::*;
use crate::pool_shared::testing::{block, caught, listed, taking};

const CONDITIONS: &str = "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V";

/// An estimate's words, as a report keeps sky130A's fills of the hot
/// carrier check's answer, holding `held` findings.
fn words(estimate: &str, field: &str, basis: &str, source: &str, held: i32) -> EstimatedFigure {
    EstimatedFigure {
        hazard: "hot_carriers".into(),
        field: field.into(),
        estimate: estimate.into(),
        firmness: "Ledare's rough estimate".into(),
        estimated: "Ledare's roughly estimated".into(),
        basis: basis.into(),
        source: source.into(),
        missing: "SkyWater's published rules state no guideline on a least-length FET's hot \
                  carriers"
            .into(),
        held,
        ..EstimatedFigure::default()
    }
}

/// M1, an NMOS at sky130A's least length, that conducts 50 uA at 1.5 V
/// against half of 1.95 V, with sky130A's words of Ledare's estimates,
/// each holding its one finding (`_hot_carriers_report`).
fn hot_carriers_report() -> Report {
    let point = HotCarrierPoint {
        current_ua: 50.0,
        volts: 1.5,
        beyond_v: 1.4985,
        state: "cycling".into(),
        condition: "tt".into(),
        ..HotCarrierPoint::default()
    };
    Report {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: vec!["the activity cycling".into()],
        // The source of sky130A's answer, Ledare's estimate's.
        source: "GF180MCU design manual, 14.1.4.1 a, b and e".into(),
        guideline: true,
        conditions: CONDITIONS.into(),
        activities: vec!["cycling".into()],
        fraction: 0.5,
        na_per_square: 100.0,
        mosfets: 1,
        devices: vec![HotCarrierDevice {
            device: "M1".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            length_um: 0.15,
            width_um: 1.0,
            floor_ua: 0.1 / 0.15,
            forward: vec![point],
            drain: HotCarrierFinding {
                item: "M1: V_DS".into(),
                value: 1.5,
                beyond_v: 1.4985,
                limit: 0.975,
                ratio: 1.5 / 0.975,
                over: true,
                current_ua: 50.0,
                state: "cycling".into(),
                condition: "tt".into(),
                ..HotCarrierFinding::default()
            }
            .into(),
            bidirectional: HotCarrierFinding {
                item: "M1: bidirectional".into(),
                limit: 0.975,
                ..HotCarrierFinding::default()
            }
            .into(),
            ..HotCarrierDevice::default()
        }],
        estimated: vec![
            words(
                "estimated_hot_carriers",
                "drain",
                "another PDK's rule",
                "GF180MCU's 14.1.4.1 a, b and e",
                2,
            ),
            words(
                "estimated_hot_carriers_current",
                CURRENT_FIELD,
                "a rule of thumb",
                "the constant-current threshold, 100 nA a square",
                2,
            ),
        ],
        ..Report::default()
    }
}

fn line_of(report: &Report, listed: &Listed) -> Line {
    hot_carriers_line(report, &block(), listed).expect("a line")
}

fn known(entries: &[&str]) -> Listed {
    listed(entries, &[], Taken::default())
}

#[test]
fn a_listed_finding_is_not_ok_against_ledares_estimates() {
    let line = line_of(
        &hot_carriers_report(),
        &known(&["hot_carriers|M1: V_DS|1.54|the least"]),
    );
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert_eq!(line.check, "Hot carriers");
    assert!(
        line.result
            .contains("Worst 1.5 of its figure, 0.5 of its class's most V_DS, `M1: V_DS`"),
        "{}",
        line.result
    );
    assert!(
        line.result
            .contains("Accepts `M1: V_DS` (at most 1.54): the least"),
        "{}",
        line.result
    );
    assert!(
        line.by
            .contains("The PDK package's rough estimate, from another PDK's rule")
    );
    assert!(line.by.contains("each MOSFET at its class's least length"));
    assert_eq!(
        line.resting,
        "the fraction against the PDK package's rough estimate; the current against the PDK \
         package's rough estimate"
    );
    assert_eq!(problems(&line), Vec::<String>::new());
    // The worst's figure a fraction, in its estimate's unit, not the
    // items' volts nor the words' (review of C1, finding 7).
    let worst = line
        .sentences
        .iter()
        .find_map(|s| match &s.of {
            Some(signoff_table_rust_proto::ledare::signoff::table::sentence::Of::Worst(worst)) => {
                Some(worst)
            }
            _ => None,
        })
        .expect("a worst");
    assert_eq!(
        (worst.figure, worst.unit.as_str()),
        (0.5, "of the most V_DS")
    );
    assert!(line.items.iter().all(|i| i.unit == "V"));
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
}

#[test]
fn an_unlisted_finding_fails() {
    let line = line_of(&hot_carriers_report(), &known(&[]));
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result.contains("Fails: M1: V_DS is over its figure"),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// No statement leaves the line as a's and e's findings rate it, and says
/// that none is stated, as the speed-critical fanout's says of its nets.
#[test]
fn a_block_that_states_no_device_says_so() {
    let line = line_of(
        &hot_carriers_report(),
        &known(&["hot_carriers|M1: V_DS|1.54|the least"]),
    );
    assert!(line.result.contains("No device stated aging-critical"));
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    let mut within = hot_carriers_report();
    let drain = within.devices[0].drain.get_or_insert_default();
    drain.over = false;
    drain.ratio = 0.9;
    let line = line_of(&within, &known(&[]));
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(line.result.contains("No device stated aging-critical"));
    assert_eq!(problems(&line), Vec::<String>::new());
}

#[test]
fn a_stated_device_is_named_and_its_finding_listed() {
    let mut report = hot_carriers_report();
    report.aging_critical.push("M1".into());
    let mut stated = report.devices[0].drain.as_option().cloned().expect("a's");
    stated.item = "M1: aging-critical".into();
    report.devices[0].aging_critical = stated.into();
    let line = line_of(
        &report,
        &known(&[
            "hot_carriers|M1: V_DS|1.54|the least",
            "hot_carriers|M1: aging-critical|1.54|stated, and the least",
        ]),
    );
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(line.result.contains("Stated aging-critical: `M1`"));
    assert!(
        line.result
            .contains("Accepts `M1: aging-critical` (at most 1.54): stated, and the least"),
        "{}",
        line.result
    );
    assert!(!line.result.contains("No device stated"));
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// The line of a block of two MOSFETs, M1 and M2, that states `stated`, M1
/// at its class's least length where `held`, its findings within the
/// figure, and M2 longer (`_stated`).
fn stated(names: &[&str], held: bool) -> Line {
    let mut report = hot_carriers_report();
    report.mosfets = 2;
    report
        .aging_critical
        .extend(names.iter().map(|s| s.to_string()));
    let device = &mut report.devices[0];
    let drain = device.drain.get_or_insert_default();
    drain.over = false;
    drain.ratio = 0.9;
    if held && names.contains(&"M1") {
        let mut finding = device.drain.as_option().cloned().expect("a's");
        finding.item = "M1: aging-critical".into();
        device.aging_critical = finding.into();
    }
    if held {
        report.longer = 1;
    } else {
        report.longer = 2;
        report.devices.clear();
    }
    let line = line_of(&report, &known(&[]));
    assert_eq!(problems(&line), Vec::<String>::new(), "{line:?}");
    line
}

/// M1 at the least length and M2 longer, both stated: the worst finding is
/// M1's, and the line names M2 apart as one that the check doesn't hold,
/// which no finding of it would show.
#[test]
fn a_stated_longer_device_says_that_it_isnt_held() {
    let line = stated(&["M1", "M2"], true);
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(
        line.result.contains("Worst 0.90 of its figure"),
        "{}",
        line.result
    );
    assert!(
        line.result.contains(
            "Stated aging-critical: `M1` and `M2`; `M2` is longer than its class's least, \
             which the check doesn't hold"
        ),
        "{}",
        line.result
    );
}

#[test]
fn stated_devices_all_longer_are_named_together() {
    let line = stated(&["M1", "M2"], false);
    assert!(
        line.result
            .contains("No MOSFET at its class's least length: 2 longer"),
        "{}",
        line.result
    );
    assert!(
        line.result.contains(
            "Stated aging-critical: `M1` and `M2`; `M1` and `M2` are longer than their \
             classes' least, which the check doesn't hold"
        ),
        "{}",
        line.result
    );
}

#[test]
fn stated_devices_none_longer_say_nothing_more() {
    let line = stated(&["M1"], true);
    assert!(line.result.contains("Stated aging-critical: `M1`"));
    assert!(!line.result.contains("longer than"));
}

#[test]
fn a_decline_is_shown_with_its_reason() {
    let line = line_of(
        &hot_carriers_report(),
        &listed(
            &[],
            &[],
            taking(
                &["estimated_hot_carriers|the least is needed for speed"],
                &[],
            ),
        ),
    );
    assert_eq!(line.rating.as_known(), Some(Rating::UNCHECKED));
    assert_eq!(
        line.result,
        "The PDK package's rough estimate declined, as its exceptions file lists: the least is \
         needed for speed"
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

fn own_fraction() -> Line {
    line_of(
        &hot_carriers_report(),
        &listed(
            &[],
            &[],
            taking(&[], &[("estimated_hot_carriers", "a test's", &[("", 0.8)])]),
        ),
    )
}

#[test]
fn the_blocks_own_fraction_is_said_with_its_reason() {
    let line = own_fraction();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(
        line.result.contains(
            "Its exceptions file gives 0.8 of the most V_DS in place of the PDK package's rough \
             estimate, 0.5 of the most V_DS: a test's"
        ),
        "{}",
        line.result
    );
    assert!(
        line.result
            .contains("Worst 0.96 of its figure, 0.8 of its class's most V_DS"),
        "{}",
        line.result
    );
    assert!(
        line.by
            .contains("The block's own figure, in place of the PDK package's rough")
    );
    assert!(
        line.resting
            .contains("the fraction against the block's own figure")
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// What only the report decides of the items, as the test held them: each
/// finding's |V_DS|, figure, ratio, verdict, state and condition, at its
/// device, a device's findings in their order, with what the block
/// accepts; and what checked the block, the estimates with Ledare's
/// figures and the block's, each in its unit.
#[test]
fn the_items_are_the_report_s() {
    let line = own_fraction();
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
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("M1: V_DS", DRAIN, true, 1.5, 0.8 * 1.95, false, "cycling"),
            (
                "M1: bidirectional",
                BIDIRECTIONAL,
                true,
                0.0,
                0.8 * 1.95,
                false,
                ""
            ),
        ]
    );
    assert!(line.items.iter().all(|i| i.places == device("M1")));
    let by = line.checked_by.as_option().expect("checked");
    let estimates: Vec<_> = by
        .estimates
        .iter()
        .map(|e| {
            (
                e.estimate.as_str(),
                e.holds.as_str(),
                e.taken.as_known(),
                e.ledares[0].value,
                e.unit.as_str(),
                e.blocks.first().map(|f| f.value),
                e.short,
            )
        })
        .collect();
    assert_eq!(
        estimates,
        [
            (
                "estimated_hot_carriers",
                "the fraction",
                Some(held_estimate::Taken::OVERRIDDEN),
                0.5,
                "of the most V_DS",
                Some(0.8),
                false
            ),
            (
                "estimated_hot_carriers_current",
                "the current",
                Some(held_estimate::Taken::AS_LEDARES),
                100.0,
                "nA a square",
                None,
                false
            ),
        ]
    );
    let accepted = line_of(
        &hot_carriers_report(),
        &known(&["hot_carriers|M1: V_DS|1.54|the least"]),
    );
    assert_eq!(
        (
            accepted.items[0].accepted.as_str(),
            accepted.items[0].at_most,
            accepted.items[1].accepted.as_str()
        ),
        ("the least", Some(1.54), "")
    );
}

/// Where table.py raises: a division by nought as the test holds the
/// block's own figure (a device of no length), and the block's own figure
/// without one (`_given`'s KeyError).
#[test]
fn what_table_py_raises_is_refused() {
    let mut report = hot_carriers_report();
    report.devices[0].length_um = 0.0;
    let own = listed(
        &[],
        &[],
        taking(&[], &[("estimated_hot_carriers", "a test's", &[("", 0.8)])]),
    );
    assert_eq!(
        hot_carriers_line(&report, &block(), &own),
        Err("float division by zero".to_string())
    );
    let mut taken = Taken::default();
    taken
        .overridden
        .set("estimated_hot_carriers", "a test's".to_string());
    assert_eq!(
        hot_carriers_line(&hot_carriers_report(), &block(), &listed(&[], &[], taken)),
        Err("'estimated_hot_carriers'".to_string())
    );
}

/// Each check of `problems` caught by a mutation of a composed line's
/// structure that leaves its words.
#[test]
fn a_line_s_structure_is_its_words() {
    let line = line_of(
        &hot_carriers_report(),
        &known(&["hot_carriers|M1: V_DS|1.54|the least"]),
    );
    caught(
        &line,
        "an item isn't a device's finding as the report gives it",
        |l| {
            l.items[1].held = false;
        },
    );
    caught(
        &line,
        "an item isn't a device's finding as the report gives it",
        |l| {
            l.items[0].role = "V_GS".into();
        },
    );
    caught(
        &line,
        "an item isn't a device's finding as the report gives it",
        |l| {
            l.items[0].places = device("M2");
            l.items[0].places[0].devices.push("M3".into());
        },
    );
    caught(&line, "its worst isn't its items'", |l| {
        l.items[1].ratio = 1.6;
        l.items[1].over = true;
    });
    caught(&line, "its worst isn't its items'", |l| {
        let held = l.checked_by.get_or_insert_default();
        held.estimates[0].ledares[0].value = 0.6;
    });
    caught(
        &line,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| {
            l.items[0].accepted = "another".into();
        },
    );
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[1].accepted = "the least".into();
    });
    caught(&line, "its rating isn't its items'", |l| {
        l.rating = Rating::OK.into();
    });
    caught(&line, "an estimate's shortfall isn't its items'", |l| {
        l.checked_by.get_or_insert_default().estimates[1].short = false;
    });
    caught(&line, "a clause isn't its estimate's", |l| {
        l.rests_on[0].holds = "the current".into();
    });
    caught(&line, "what checked it isn't its structure's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].basis = "a rule of thumb".into();
    });
    let own = own_fraction();
    caught(&own, "a note isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].blocks[0].value = 0.7;
    });
    caught(&own, "a clause isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].taken =
            held_estimate::Taken::AS_LEDARES.into();
    });
}

/// What the review of MR 12 found the structure passing, each now a
/// problem: a bound or a reason that no acceptance names; an estimate's
/// unit other than what it holds', and a taking without the reason or the
/// block's figures that it admits, or of none; and an item's estimate,
/// which the line's estimates name.
#[test]
fn the_review_s_mutations_are_problems() {
    let line = line_of(
        &hot_carriers_report(),
        &known(&["hot_carriers|M1: V_DS|1.54|the least"]),
    );
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[1].at_most = Some(1.5);
    });
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[1].accepted = "orphan".into();
    });
    fn held(l: &mut Line) -> &mut signoff_table_rust_proto::ledare::signoff::table::HeldEstimate {
        &mut l.checked_by.get_or_insert_default().estimates[0]
    }
    caught(&line, "an estimate's unit isn't what it holds'", |l| {
        held(l).unit = "wrong".into();
    });
    caught(
        &line,
        "an estimate's taking isn't its reason's and figures'",
        |l| {
            held(l).blocks.push(Default::default());
        },
    );
    caught(
        &line,
        "an estimate's taking isn't its reason's and figures'",
        |l| {
            held(l).why = "orphan".into();
        },
    );
    caught(
        &line,
        "an estimate's taking isn't its reason's and figures'",
        |l| {
            held(l).taken = held_estimate::Taken::TAKEN_UNSPECIFIED.into();
        },
    );
    caught(
        &line,
        "an item isn't a device's finding as the report gives it",
        |l| {
            l.items[0].estimate = "orphan".into();
        },
    );
}

/// Two estimates of one name and field, each held, as a report may name
/// one twice: each clause of what the rating rests on is the next one's of
/// its name, in their order (the review of MR 12).
#[test]
fn an_estimate_named_twice_is_each_in_its_order() {
    let mut report = hot_carriers_report();
    let mut second = report.estimated[0].clone();
    second.firmness = "Ledare's second estimate".into();
    report.estimated = vec![report.estimated[0].clone(), second];
    let mut within = report.devices[0].drain.as_option().cloned().expect("a's");
    within.over = false;
    within.ratio = 0.5;
    report.devices[0].drain = within.into();
    let line = line_of(&report, &known(&[]));
    assert_eq!(
        line.resting,
        "the fraction against the PDK package's rough estimate; the fraction against Ledare's \
         second estimate"
    );
    assert_eq!(problems(&line), Vec::<String>::new());
    // The clauses out of the estimates' order.
    caught(&line, "a clause isn't its estimate's", |l| {
        l.rests_on.swap(0, 1);
        let words: Vec<&str> = l.rests_on.iter().map(|r| r.words.as_str()).collect();
        l.resting = words.join("; ");
    });
}
/// Words for every position that a kept rule reads past: `gate::HOSTILE`
/// and the gate-words review's ("; at ", "its limits at", a column's " °C",
/// leading and trailing spaces, letters beyond ASCII).
fn kept_words() -> Vec<String> {
    crate::gate::HOSTILE
        .iter()
        .map(|w| w.to_string())
        .chain(
            [
                "; at ",
                "with after layout, ; at ",
                "its limits at",
                ", its limits at 90 °C",
                " leading",
                "trailing ",
                "åäö 漢字",
            ]
            .map(String::from),
        )
        .collect()
}

/// The hot carriers' "What checked it", whose rebuilt tail and estimates'
/// clauses the gate strips (`problems`), of a source, conditions and an
/// activity of any words, with Ledare's estimates and without: each
/// composed line passes the whole gate (the gate-words review's audit).
#[test]
fn what_checked_it_of_any_words() {
    for w in kept_words() {
        let mut report = hot_carriers_report();
        report.source = w.clone();
        report.conditions = w.clone();
        report.activities = vec![w.clone()];
        report.declared = vec![format!("the activity {w}")];
        for listed in [known(&[]), known(&["hot_carriers|M1: V_DS|2|w"])] {
            let line = line_of(&report, &listed);
            assert_eq!(
                crate::gate::consistent_line(&line),
                Vec::<String>::new(),
                "{w:?}: {}",
                line.by
            );
        }
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, the source, the conditions, an activity and the estimates' text, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, estimate_fields, holds_of_every_field};
    type R = Report;
    let mut fields: Vec<Field<R>> = vec![
        (
            "the source",
            Box::new(|r: &mut R, w: &str| r.source = w.into()),
        ),
        (
            "the conditions",
            Box::new(|r: &mut R, w: &str| r.conditions = w.into()),
        ),
        (
            "an activity",
            Box::new(|r: &mut R, w: &str| {
                r.activities = vec![w.into()];
                r.declared = vec![format!("the activity {w}")];
            }),
        ),
    ];
    fields.extend(estimate_fields(|r: &mut R| &mut r.estimated));
    holds_of_every_field(&hot_carriers_report(), &fields, |report| {
        Ok(vec![hot_carriers_line(report, &block(), &known(&[]))?])
    });
}

/// The first bounded item of `line` as the dispatcher takes it: what its
/// bound bounds, its words and what it counts.
fn bounded_item(
    line: &Line,
) -> (
    Option<signoff_table_rust_proto::ledare::signoff::table::Bound>,
    String,
    String,
) {
    let linked = crate::accepts::link(line.clone());
    let item = linked
        .items
        .iter()
        .find(|i| i.at_most.is_some())
        .expect("a bounded item");
    eprintln!(
        "BOUNDEX {} `{}`: {:?} {:?} {:?} {:?}",
        line.check, item.item, item.at_most, item.bound, item.bound_words, item.counts
    );
    (
        item.bound.as_known(),
        item.bound_words.clone(),
        item.counts.clone(),
    )
}

/// What a hot carrier entry's bound bounds (`Item.bound`): the ratio, of
/// every bound, the gate holding each of its bound's fields.
#[test]
fn what_a_bound_bounds() {
    for bound in ["nan", "-0", "0", "inf", "-inf", "1", "2"] {
        let entry = format!("hot_carriers|M1: V_DS|{bound}|the least");
        let line = line_of(&hot_carriers_report(), &known(&[entry.as_str()]));
        assert!(crate::gate::bounds_are_held(&line) > 0, "{bound}");
        bounded_item(&line);
    }
}

/// A hot carrier entry's bound of 2: a share of the figure, at most 2.
#[test]
fn a_hot_carriers_bound_in_words() {
    let line = line_of(
        &hot_carriers_report(),
        &known(&["hot_carriers|M1: V_DS|2|the least"]),
    );
    assert_eq!(
        bounded_item(&line),
        (
            Some(signoff_table_rust_proto::ledare::signoff::table::Bound::RATIO),
            "at most 2".to_string(),
            String::new()
        )
    );
}

/// Every double of the hot carriers' findings and points that the gate reads, each set alone to NaN, -0, 0
/// and both infinities (`gate::SPECIAL`): each line that the composer makes
/// passes the whole gate.
#[test]
fn the_lines_of_every_double() {
    use crate::gate::{Double, holds_of_every_double};
    type R = Report;
    fn each(r: &mut R, set: impl Fn(&mut HotCarrierFinding)) {
        for d in &mut r.devices {
            for f in [&mut d.drain, &mut d.bidirectional, &mut d.aging_critical] {
                if f.is_set() {
                    set(f.get_or_insert_default());
                }
            }
        }
    }
    let fields: Vec<Double<R>> = vec![
        (
            "a finding's value",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.value = v)),
        ),
        (
            "a finding's figure",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.limit = v)),
        ),
        (
            "a finding's ratio",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.ratio = v)),
        ),
        (
            "a finding's current",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.current_ua = v)),
        ),
        (
            "a finding's time",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.time_s = v)),
        ),
        (
            "a finding's mark",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.at_most = v)),
        ),
        (
            "a finding's beyond",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.beyond_v = v)),
        ),
        ("the fraction", Box::new(|r: &mut R, v: f64| r.fraction = v)),
        (
            "the current a square",
            Box::new(|r: &mut R, v: f64| r.na_per_square = v),
        ),
    ];
    for known in [vec![], vec!["hot_carriers|M1: V_DS|2|the least"]] {
        let composed = holds_of_every_double(&hot_carriers_report(), &fields, |report| {
            Ok(vec![hot_carriers_line(
                report,
                &block(),
                &known_of(&known),
            )?])
        });
        assert!(composed.iter().any(|(_, n)| *n > 0), "{composed:?}");
    }
}

fn known_of(entries: &[&str]) -> Listed {
    known(entries)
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
    assert!(
        refused(&line_of(
            &hot_carriers_report(),
            &known(&["hot_carriers|M1: V_DS|9|w"])
        )) > 0
    );
    assert!(refused(&line_of(&hot_carriers_report(), &known(&[]))) > 0);
}
