// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The electromigration line, ported from table_test.py's cases of it
//! (LinesTest's, ElectromigrationEstimatesTest's), on the toy block's
//! report made up for them, as `_reports` and `_electromigration_reports`
//! make it, against sky130A's answers of the table's set; then what its
//! structure holds, of a known report and of mutations of a composed line.

use std::collections::BTreeSet;
use std::path::PathBuf;

use buffa::Message;
use electromigration_report_rust_proto::ledare::{NetCurrent, WireCurrent};
use listing::{Dict, Taken};
use signoff_rust_proto::ledare::Signoff;
use signoff_table_rust_proto::ledare::signoff::table::{
    Rating, held_estimate, sentence::Of as Says,
};

use super::*;
use crate::arguments::Estimate;
use crate::inputs::ProcessInputs;
use crate::lines::{Composed, slots};

const BLOCK: &str = "//blocks/toy:toy";
const DECLARED: &str = "the DC state midway";
const CONDITIONS: &str = "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V";
const NO_ACTIVITY: &str = "biased at DC";
const UNFINISHING: [&str; 4] = ["antenna", "drc", "postlayout", "tap_distance"];

/// sky130A's answers of the table's set.
pub(crate) fn sky130a() -> (Vec<u8>, Signoff) {
    let rlocation = std::env::var("SKY130A_ANSWERS").expect("set");
    let path: PathBuf = runfiles::Runfiles::create()
        .expect("the test's runfiles")
        .rlocation(&rlocation)
        .expect("in the runfiles");
    let filled = signoff_answers_rust_proto::ledare::SignoffAnswers::decode_from_slice(
        &std::fs::read(path).expect("read"),
    )
    .expect("decoded");
    let catalogue = filled.answers.as_option().cloned().expect("a catalogue");
    (catalogue.encode_to_vec(), catalogue)
}

/// What a block lists, `<check>|<item>|<at_most>|<why>`, and its
/// `unchecked`, `<check>|<why>` (`_listed`), with what it takes of the
/// estimates.
pub(crate) fn listed(known: &[&str], unchecked: &[&str], taken: Taken) -> Listed {
    let mut found = Listed {
        unfinishing: UNFINISHING
            .iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<_>>(),
        taken,
        ..Listed::default()
    };
    for line in known {
        let parts: Vec<&str> = line.splitn(4, '|').collect();
        let [check, item, at_most, why] = parts[..] else {
            panic!("{line}");
        };
        let entry = Entry {
            why: why.to_string(),
            at_most: (!at_most.is_empty()).then(|| at_most.parse().expect("a float")),
        };
        let mut entries = found.listed_entries.get(check).cloned().unwrap_or_default();
        entries.set(item, entry);
        found.listed_entries.set(check, entries);
    }
    for line in unchecked {
        let (check, why) = line.split_once('|').expect("a check and why");
        found.listed_unchecked.set(check, why.to_string());
    }
    found
}

/// What a block takes: each declined estimate with why, and each
/// overridden one with why and its figure.
pub(crate) fn taking(declined: &[(&str, &str)], overridden: &[(&str, &str, f64)]) -> Taken {
    let mut found = Taken::default();
    for (name, why) in declined {
        found.declined.set(name, (*why).to_string());
    }
    for (name, why, figure) in overridden {
        found.overridden.set(name, (*why).to_string());
        let mut figures = Dict::new();
        figures.set("", *figure);
        found.figures.set(name, figures);
    }
    found
}

/// The block, its estimates of the electromigration check's and the poly
/// checks' readers, as the build's arguments give them.
pub(crate) fn block(label: &str) -> Block {
    let estimate = |name: &str, pdks: &[&str], answers: &str, unit: &str| Estimate {
        name: name.into(),
        pdks: pdks.iter().map(|s| s.to_string()).collect(),
        answers: answers.into(),
        unit: unit.into(),
    };
    let reader = |name: &str| (name.to_string(), vec![name.to_string()]);
    Block {
        label: label.into(),
        estimates: vec![
            estimate(
                "estimated_electromigration_at_125c",
                &["sky130A"],
                "electromigration",
                "times the 90 °C limits",
            ),
            estimate(
                "estimated_licon_electromigration",
                &["sky130A"],
                "electromigration",
                "mA a contact",
            ),
            estimate(
                "estimated_narrow_poly",
                &["gf180mcuD", "sky130A"],
                "narrow_poly",
                "times the least",
            ),
            estimate(
                "estimated_narrow_poly_drop",
                &["gf180mcuD", "sky130A"],
                "narrow_poly",
                "mV",
            ),
            estimate(
                "estimated_poly_currents",
                &["sky130A"],
                "poly_currents",
                "mA per um",
            ),
        ],
        readers: vec![
            reader("electromigration"),
            reader("narrow_poly"),
            reader("poly_currents"),
        ],
        ..Block::default()
    }
}

/// The toy block's electromigration report on sky130A, which passes: two
/// nets, mirror images within the solver's noise, each with `li`, which no
/// source limits, and `via2` (`_reports`).
fn report() -> ElectromigrationReport {
    let net = |net: &str, ratio: f64| NetCurrent {
        net: net.into(),
        layers: vec![
            LayerCurrent {
                layer: "li".into(),
                worst: WireCurrent {
                    value_ma: 0.01,
                    ..WireCurrent::default()
                }
                .into(),
                ..LayerCurrent::default()
            },
            LayerCurrent {
                layer: "via2".into(),
                worst: WireCurrent {
                    value_ma: 0.42,
                    limit_ma: 0.48,
                    ratio,
                    ..WireCurrent::default()
                }
                .into(),
                ..LayerCurrent::default()
            },
        ],
        ..NetCurrent::default()
    };
    ElectromigrationReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: vec![DECLARED.into()],
        no_activity: NO_ACTIVITY.into(),
        temperature_c: 90.0,
        limits_c: 90.0,
        conditions: CONDITIONS.into(),
        states: vec!["midway".into()],
        nets: vec![net("outp", 0.8812), net("outn", 0.8779)],
        ..ElectromigrationReport::default()
    }
}

/// An estimate's words as the check's report keeps them, held twice.
fn figure(
    estimate: &str,
    figure: &str,
    basis: &str,
    source: &str,
    missing: &str,
) -> EstimatedFigure {
    EstimatedFigure {
        hazard: "electromigration".into(),
        estimate: estimate.into(),
        figure: figure.into(),
        firmness: "Ledare's rough estimate".into(),
        basis: basis.into(),
        source: source.into(),
        missing: missing.into(),
        held: 2,
        ..EstimatedFigure::default()
    }
}

/// The toy block's report at a use at 125 °C, its limits there Ledare's
/// estimates: the column at 125 °C, which held its `via2` at 0.84 of its
/// limit, and licon's figure, which held its `contact` at 0.67 of 0.18 mA
/// (`_electromigration_reports`), the estimates' words sky130A's.
fn estimated_report() -> ElectromigrationReport {
    let mut found = report();
    found.temperature_c = 125.0;
    found.limits_c = 125.0;
    found.estimated_derating = 0.374;
    for net in &mut found.nets {
        let via = &mut net.layers[1];
        let worst = via.worst.get_or_insert_default();
        worst.value_ma = 0.15;
        worst.limit_ma = 0.17952;
        worst.ratio = 0.15 / 0.17952;
        via.estimate = "estimated_electromigration_at_125c".into();
        net.layers.push(LayerCurrent {
            layer: "contact".into(),
            estimate: "estimated_licon_electromigration".into(),
            worst: WireCurrent {
                value_ma: 0.12,
                cuts: 1,
                limit_ma: 0.18,
                ratio: 0.12 / 0.18,
                ..WireCurrent::default()
            }
            .into(),
            ..LayerCurrent::default()
        });
    }
    found.estimated = vec![
        figure(
            "estimated_electromigration_at_125c",
            "125 °C",
            "another PDK's formula",
            "GF180MCU's derating of its limits with temperature",
            "SKY130's standard cells' tech LEF, the one source of its limits, gives them at \
             90 C only",
        ),
        figure(
            "estimated_licon_electromigration",
            "125 °C: contact",
            "another PDK's figure",
            "GF180MCU's COMP contact",
            "SKY130's standard cells' tech LEF, the one source of its limits, gives licon none",
        ),
    ];
    found
}

/// The line of `found` on sky130A's answer, by what `listed` lists.
fn line_of(found: &ElectromigrationReport, listed: &Listed) -> Line {
    let (_, answers) = sky130a();
    let answer = &answers.electromigration;
    electromigration_line(
        found,
        &answer.source,
        answer.guideline,
        listed,
        &block(BLOCK),
    )
    .expect("a line")
}

/// The block's line where Ledare's estimates hold it, by what it takes of
/// them (ElectromigrationEstimatesTest's `_line`).
fn estimated_line(taken: Taken) -> Line {
    line_of(&estimated_report(), &listed(&[], &[], taken))
}

/// Mirror images that the solver doesn't put exactly level, both named;
/// the layer that no source limits, with the PDK's reason; and what the
/// spec refuses (`test_a_block_that_passes`, its Electromigration line).
#[test]
fn a_block_that_passes() {
    let line = line_of(&report(), &listed(&[], &[], Taken::default()));
    assert_eq!(
        line.result,
        "Worst 0.88 of its limit, `outn: via2` and `outp: via2`. `li` unchecked: no source \
         limits it. No activity: \"biased at DC\", as the spec says"
    );
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// What the block leaves unchecked is its own: the report's reason that
/// the check had nothing to read, Unchecked with the block's reason where
/// its exceptions file lists it, else a failure of the test, Not OK
/// (`test_what_the_block_leaves_unchecked_is_its_own`, its Electromigration
/// lines).
#[test]
fn what_the_block_leaves_unchecked_is_its_own() {
    let found = ElectromigrationReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        no_operating_point: "a fixture".into(),
        no_activity: "it simulates nothing".into(),
        unchecked: "its spec declares no DC state and no activity: a fixture; it simulates \
                    nothing"
            .into(),
        ..ElectromigrationReport::default()
    };
    let line = line_of(
        &found,
        &listed(&[], &["electromigration|a fixture"], Taken::default()),
    );
    assert_eq!(
        (
            line.check.as_str(),
            line.by.as_str(),
            line.result.as_str(),
            line.rating.as_known()
        ),
        (
            "Electromigration",
            "",
            "Unchecked, as its exceptions file lists: a fixture",
            Some(Rating::UNCHECKED)
        )
    );
    assert_eq!(
        (line.family.as_known(), line.key.as_str()),
        (Some(Family::ELECTROMIGRATION), "electromigration")
    );
    let unlisted = line_of(&found, &listed(&[], &[], Taken::default()));
    assert_eq!(unlisted.rating.as_known(), Some(Rating::NOT_OK));
    for line in [&line, &unlisted] {
        assert_eq!(problems(line), Vec::<String>::new(), "{line:?}");
    }
}

/// Each estimate rated against Ledare's, what checked it each by what it
/// holds (`test_each_is_rated_against_ledares_estimate`).
#[test]
fn each_is_rated_against_ledares_estimate() {
    let line = estimated_line(Taken::default());
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(
        line.resting,
        "the 125 °C limits against the PDK package's rough estimate; `contact` against the PDK \
         package's rough estimate"
    );
    assert_eq!(
        line.result,
        "Worst 0.84 of its limit, `outn: via2` and `outp: via2`. `li` unchecked: no source \
         limits it. No activity: \"biased at DC\", as the spec says"
    );
    assert!(
        line.by.contains(
            "; the 125 °C limits by the PDK package's rough estimate, from another PDK's formula, \
             GF180MCU's derating of its limits with temperature, as SKY130's standard cells' \
             tech LEF, the one source of its limits, gives them at 90 C only; `contact` by \
             the PDK package's rough estimate, from another PDK's figure, GF180MCU's COMP contact"
        ),
        "{}",
        line.by
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// A declined licon leaves its layer unchecked, the line Unchecked
/// (`test_a_declined_licon_leaves_its_layer_unchecked`).
#[test]
fn a_declined_licon_leaves_its_layer_unchecked() {
    let line = estimated_line(taking(
        &[("estimated_licon_electromigration", "a test's")],
        &[],
    ));
    assert_eq!(line.rating.as_known(), Some(Rating::UNCHECKED));
    assert!(
        line.result.contains(
            "`contact` unchecked: The PDK package's rough estimate declined, as its exceptions \
             file lists: a test's"
        ),
        "{}",
        line.result
    );
    assert_eq!(
        line.resting,
        "the 125 °C limits against the PDK package's rough estimate"
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// The block's own figures: licon's, held by the test, stricter or looser;
/// the column's derating, which the action held, named with Ledare's
/// (`test_the_blocks_own_figures`).
#[test]
fn the_blocks_own_figures() {
    let licon = "estimated_licon_electromigration";
    let column = "estimated_electromigration_at_125c";
    let line = estimated_line(taking(&[], &[(licon, "a test's", 0.1)]));
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result.contains("outn: contact is over its limit"),
        "{}",
        line.result
    );
    let line = estimated_line(taking(&[], &[(licon, "a test's", 0.3)]));
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(
        line.result.contains(
            "Its exceptions file gives 0.3 mA a contact in place of the PDK package's rough \
             estimate, 0.18 mA a contact: a test's"
        ),
        "{}",
        line.result
    );
    assert!(line.resting.contains(
        "`contact` against the block's own figure, in place of the PDK package's estimate"
    ));
    assert_eq!(problems(&line), Vec::<String>::new());
    let line = estimated_line(taking(&[], &[(column, "a test's", 0.5)]));
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(
        line.result.contains(
            "Its exceptions file gives 0.5 times the 90 °C limits in place of the PDK package's \
             rough estimate, 0.374 times the 90 °C limits: a test's"
        ),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
    let line = estimated_line(taking(&[], &[(column, "a test's", 0.374)]));
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(line.result.contains("own figure, 0.374"), "{}", line.result);
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// A report whose `via2` on `outp` is over its limit, two wires of it, one
/// in a placed child's cell, which the block lists with a bound; and a Not
/// OK line where it doesn't.
fn over_report() -> ElectromigrationReport {
    let mut found = report();
    let via = &mut found.nets[0].layers[1];
    let wire = |ratio: f64, x_um: f64, instance: &str, child: &str| WireCurrent {
        value_ma: 0.48 * ratio,
        limit_ma: 0.48,
        ratio,
        cuts: 2,
        figure: "rms".into(),
        x_um,
        y_um: 3.5,
        state: "midway".into(),
        condition: "ff, 125 °C, vdd 1.949 V".into(),
        instance: instance.into(),
        child: child.into(),
        ..WireCurrent::default()
    };
    via.worst = wire(1.25, 1.5, "", "").into();
    via.over = vec![
        wire(1.25, 1.5, "", ""),
        wire(1.1, 7.25, "X1", "//blocks/inv:inv"),
    ];
    found
}

/// What only the report decides, held from a known report: each layer's
/// worst then its other wires over the limit, in the report's order, one
/// item a wire, the worst's own among those over it (`LayerCurrent.over`)
/// no item of its own, each at its net and layer, its point, its instance
/// and that instance's child, with its figures, unit, state, condition and
/// what accepts it, the entry that the block lists of it.
#[test]
fn each_item_is_its_wire() {
    let line = line_of(
        &over_report(),
        &listed(
            &["electromigration|outp: via2|1.3|a test's"],
            &[],
            Taken::default(),
        ),
    );
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert_eq!(
        line.result,
        "Worst 1.2 of its limit, `outp: via2`. Accepts `outp: via2` (at most 1.3): a test's. \
         `li` unchecked: no source limits it. No activity: \"biased at DC\", as the spec says"
    );
    let shown: Vec<(&str, &str, bool, bool)> = line
        .items
        .iter()
        .map(|i| (i.item.as_str(), i.role.as_str(), i.held, i.over))
        .collect();
    assert_eq!(
        shown,
        [
            ("outp: li", WORST, false, false),
            ("outp: via2", WORST, true, true),
            ("outp: via2", OVER, true, true),
            ("outn: li", WORST, false, false),
            ("outn: via2", WORST, true, false),
        ]
    );
    let inner = &line.items[2];
    assert_eq!(
        (
            line.items[1].places[0].x_um,
            line.items[1].accepted_by.as_str()
        ),
        (Some(1.5), KNOWN_VIOLATION)
    );
    assert_eq!(inner.accepted_by, KNOWN_VIOLATION);
    assert_eq!(
        (
            inner.value,
            inner.limit,
            inner.ratio,
            inner.unit.as_str(),
            inner.state.as_str(),
            inner.condition.as_str(),
            inner.accepted.as_str(),
            inner.at_most
        ),
        (
            0.48 * 1.1,
            0.48,
            1.1,
            "mA per cut",
            "midway",
            "ff, 125 °C, vdd 1.949 V",
            "a test's",
            Some(1.3)
        )
    );
    let place = &inner.places[0];
    assert_eq!(
        (
            place.nets.as_slice(),
            place.layer.as_str(),
            place.cell.as_str(),
            place.child.as_str(),
            place.x_um,
            place.y_um
        ),
        (
            ["outp".to_string()].as_slice(),
            "via2",
            "X1",
            "//blocks/inv:inv",
            Some(7.25),
            Some(3.5)
        )
    );
    assert!(
        inner
            .detail
            .starts_with("0.528 mA a cut RMS, 2 cuts of via2"),
        "{}",
        inner.detail
    );
    assert_eq!(
        (inner.role.as_str(), inner.quantity.as_str()),
        (OVER, "rms")
    );
    assert_eq!(
        (line.items[0].role.as_str(), line.items[0].quantity.as_str()),
        (WORST, "")
    );
    assert_eq!(line.items[0].unchecked, NO_SOURCE);
    assert_eq!(
        (line.items[0].unit.as_str(), line.items[4].unit.as_str()),
        (PER_UM, PER_UM)
    );
    assert_eq!(problems(&line), Vec::<String>::new());
    let unlisted = line_of(&over_report(), &listed(&[], &[], Taken::default()));
    assert!(
        unlisted
            .result
            .starts_with("Fails: outp: via2 is over its limit")
    );
    assert_eq!(
        unlisted.items,
        line.items
            .iter()
            .map(|i| Item {
                accepted: String::new(),
                accepted_by: String::new(),
                at_most: None,
                ..i.clone()
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(problems(&unlisted), Vec::<String>::new());
}

/// A wire's figures, where the check judged it apart from the place that
/// it names, are the judged ones, which the line's worst reads.
#[test]
fn an_items_figures_are_the_judged_ones() {
    let mut found = report();
    let worst = found.nets[1].layers[1].worst.get_or_insert_default();
    worst.judged_value_ma = Some(0.47);
    worst.judged_limit_ma = Some(0.5);
    worst.judged_ratio = Some(0.94);
    let line = line_of(&found, &listed(&[], &[], Taken::default()));
    assert!(
        line.result
            .starts_with("Worst 0.94 of its limit, `outn: via2`."),
        "{}",
        line.result
    );
    let item = &line.items[3];
    assert_eq!((item.value, item.limit, item.ratio), (0.47, 0.5, 0.94));
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// Each mutation of a composed line's structure that leaves its words is a
/// problem of `problems`, named by `problem`.
fn caught(line: &Line, problem: &str, mutate: impl Fn(&mut Line)) {
    assert_eq!(problems(line), Vec::<String>::new(), "{line:?}");
    let mut changed = line.clone();
    mutate(&mut changed);
    let words = (
        &changed.check,
        &changed.by,
        &changed.result,
        &changed.resting,
    );
    assert_eq!(
        words,
        (&line.check, &line.by, &line.result, &line.resting),
        "{problem}"
    );
    let found = problems(&changed);
    assert!(found.iter().any(|p| p == problem), "{problem}: {found:?}");
}

/// An item's structure as its words and its other structure say it.
#[test]
fn an_items_structure_is_its_words() {
    let line = line_of(
        &over_report(),
        &listed(
            &["electromigration|outp: via2|1.3|a test's"],
            &[],
            Taken::default(),
        ),
    );
    caught(&line, "a wire over its limit isn't its layer's", |l| {
        l.items[1].over = false
    });
    caught(&line, "a worst's over isn't what the block accepts", |l| {
        l.items[0].over = true
    });
    // A wire of every field the worst's after it is a report's record of
    // it again (review of C1's fixes, finding 2): not refused.
    let mut own = line.clone();
    let mut copy = own.items[1].clone();
    copy.role = OVER.into();
    copy.unchecked.clear();
    own.items.insert(2, copy);
    assert_eq!(problems(&own), Vec::<String>::new());
    caught(&line, "a wire over its limit isn't its layer's", |l| {
        l.items[2].over = false;
    });
    caught(&line, "a wire over its limit isn't its layer's", |l| {
        l.items.swap(0, 2);
    });
    caught(&line, "an item's role is no wire's", |l| {
        l.items[0].role = "best".into();
    });
    caught(&line, "an item's held isn't its limit's", |l| {
        l.items[0].held = true
    });
    caught(&line, "an item has what no wire gives", |l| {
        l.items[1].least = true
    });
    caught(&line, "an item has what no wire gives", |l| {
        l.items[1].unit = "mA".into();
    });
    caught(&line, "an item's place isn't its wire's", |l| {
        l.items[1].places[0].layer = "via".into();
    });
    caught(&line, "an item's place isn't its wire's", |l| {
        l.items[1].places[0].x_um = None;
    });
    caught(&line, "its worst isn't its items'", |l| {
        l.items[1].ratio = 1.5
    });
    caught(
        &line,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| l.items[2].at_most = Some(1.2),
    );
    caught(
        &line,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| l.items[2].accepted = "another".into(),
    );
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[4].accepted = "a test's".into();
        l.items[4].accepted_by = KNOWN_VIOLATION.into();
    });
    caught(
        &line,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| l.items[2].accepted_by.clear(),
    );
    caught(&line, "what no source limits isn't its items'", |l| {
        l.items[1].unchecked = NO_SOURCE.into();
    });
    caught(
        &line,
        "what checked it isn't its source's, hooks' and estimates'",
        |l| {
            l.checked_by.get_or_insert_default().conditions = "ss".into();
        },
    );
    caught(
        &line,
        "what checked it isn't its source's, hooks' and estimates'",
        |l| {
            l.checked_by.get_or_insert_default().states.clear();
        },
    );
}

/// What it leaves unchecked, and its estimates, as their words and items
/// say them.
#[test]
fn what_it_leaves_out_and_rests_on_is_its_words() {
    let declined = estimated_line(taking(
        &[("estimated_licon_electromigration", "a test's")],
        &[],
    ));
    caught(&declined, "what the block declines isn't its items'", |l| {
        for item in l.items.iter_mut().filter(|i| i.item.ends_with(": contact")) {
            item.unchecked = String::new();
        }
    });
    caught(
        &declined,
        "what no source limits isn't said of its layers",
        |l| {
            for s in &mut l.sentences {
                if let Some(Says::LeftOut(left_out)) = &mut s.of
                    && left_out.whose.as_known() == Some(Whose::REPORT)
                {
                    left_out.what.push("li".into());
                }
            }
        },
    );
    caught(
        &declined,
        "what it leaves out is no one's that the line says",
        |l| {
            for s in &mut l.sentences {
                if let Some(Says::LeftOut(left_out)) = &mut s.of
                    && left_out.whose.as_known() == Some(Whose::BLOCK)
                {
                    left_out.whose = Whose::LEDARE.into();
                }
            }
        },
    );
    let held = estimated_line(Taken::default());
    caught(&held, "an estimate's shortfall isn't its items'", |l| {
        l.checked_by.get_or_insert_default().estimates[0].short = true;
    });
    caught(&held, "a clause isn't its estimate's", |l| {
        l.rests_on[0].kind = resting::Kind::AGAINST_OWN_FIGURE.into();
    });
    caught(&held, "a clause isn't its estimate's", |l| {
        l.rests_on[1].holds = "the 125 °C limits".into();
    });
    caught(&held, "a clause names no estimate that it held", |l| {
        l.rests_on[0].estimate = "another".into();
    });
    caught(
        &held,
        "what checked it isn't its source's, hooks' and estimates'",
        |l| {
            l.checked_by.get_or_insert_default().estimates[1].holds = "`via`".into();
        },
    );
    caught(
        &held,
        "what checked it isn't its source's, hooks' and estimates'",
        |l| {
            l.checked_by.get_or_insert_default().estimates[0].taken =
                held_estimate::Taken::DECLINED.into();
        },
    );
    let given = estimated_line(taking(
        &[],
        &[("estimated_licon_electromigration", "a test's", 0.3)],
    ));
    caught(&given, "a note isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[1].ledares[0].value = 0.2;
    });
    caught(&given, "a note isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[1].unit = "mA".into();
    });
    // Over the block's own figure, the column's estimate met by every wire
    // and cut that it holds.
    let over = estimated_line(taking(
        &[],
        &[("estimated_licon_electromigration", "a test's", 0.1)],
    ));
    assert_eq!(over.rating.as_known(), Some(Rating::NOT_OK));
    caught(&over, "a clause isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[1].short = false;
    });
}

/// The estimate held where a line is Not OK for another reason, met by
/// every wire and cut, a note of its own that the gate re-renders.
#[test]
fn an_estimate_that_every_wire_meets() {
    let mut found = estimated_report();
    let via = &mut found.nets[0].layers[2];
    via.over = vec![WireCurrent {
        value_ma: 0.2,
        cuts: 1,
        limit_ma: 0.18,
        ratio: 0.2 / 0.18,
        ..WireCurrent::default()
    }];
    via.worst = via.over[0].clone().into();
    let line = line_of(
        &found,
        &listed(
            &["electromigration|outp: contact|1.2|a test's"],
            &[],
            Taken::default(),
        ),
    );
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result.contains(
            "the 125 °C limits by the PDK package's rough estimate, which every wire and cut \
             that it holds meets"
        ),
        "{}",
        line.result
    );
    assert_eq!(
        line.resting,
        "`contact` against the PDK package's rough estimate"
    );
    caught(&line, "a note isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].holds = "`via2`".into();
    });
}

/// The family's place in the dispatcher: an arm of `own` whose line is
/// the hazard loop's, on sky130A's catalogue.
#[test]
fn the_familys_slot() {
    let (answers_bytes, answers) = sky130a();
    let mut on = ProcessInputs {
        pdk: "sky130A".into(),
        list: crate::lines::whole_table_tests::pdk_list("SKY130A_LIST"),
        answers,
        answers_bytes,
        listed: listed(&[], &[], Taken::default()),
        ..ProcessInputs::default()
    };
    let reports = &mut on.reports;
    reports.drc = Some(Default::default());
    reports.lvs = Some(Default::default());
    reports.matching = Some(Default::default());
    reports.symmetry = Some(Default::default());
    reports.signoff = Some(Default::default());
    reports.voltages = Some(Default::default());
    reports.electromigration = Some(report());
    reports.resistor_currents = Some(Default::default());
    reports.preferred_resistor_currents = Some(Default::default());
    reports.high_voltage_wells = Some(Default::default());
    reports.poly_currents = Some(Default::default());
    reports.narrow_poly = Some(Default::default());
    reports.hot_carriers = Some(Default::default());
    reports.diode_bias = Some(Default::default());
    reports.circuit = Some(Default::default());
    let mut on_block = block(BLOCK);
    // Without a spec, whose line, MR 8's, reads the spec's reports.
    on_block.layout = true;
    let found = slots(&on_block, &on).expect("slots");
    let slot = found
        .iter()
        .find(|slot| slot.key == "electromigration")
        .expect("a slot");
    let Composed::Listed(line) = &slot.composed else {
        panic!("{slot:?}");
    };
    assert_eq!(line.check, "Electromigration");
    assert!(
        line.result.starts_with("Worst 0.88 of its limit"),
        "{}",
        line.result
    );
}

/// What table.py raises is refused in its words, in its order: a figure
/// of 0 that holds a wire before an entry that isn't a net and a layer,
/// that before an override without a figure.
#[test]
fn what_table_py_raises_is_refused() {
    let mut zero = taking(
        &[],
        &[("estimated_licon_electromigration", "a test's", 0.0)],
    );
    let found = estimated_report();
    let refused = |taken: Taken, known: &[&str]| {
        let (_, answers) = sky130a();
        electromigration_line(
            &found,
            &answers.electromigration.source,
            false,
            &listed(known, &[], taken),
            &block(BLOCK),
        )
        .expect_err("refused")
    };
    assert_eq!(
        refused(zero.clone(), &["electromigration|vdd|1|w"]),
        "float division by zero"
    );
    assert_eq!(
        refused(Taken::default(), &["electromigration|vdd|1|w"]),
        "electromigration lists vdd, which isn't a net and a layer with the worst ratio to its \
         limit that it accepts"
    );
    zero.figures = Dict::new();
    assert_eq!(refused(zero, &[]), "'estimated_licon_electromigration'");
}

/// The review's must-fixes, each a mutation of a composed line that leaves
/// its words: a bound on an item that no acceptance names; a held worst over
/// its limit on a line not rated Not OK. And nothing of another family's
/// line; and each item's estimate, a report's alone, from a known report.
#[test]
fn the_reviews_mutations() {
    let line = line_of(&report(), &listed(&[], &[], Taken::default()));
    caught(&line, "an item's reason is named by no acceptance", |l| {
        l.items[1].at_most = Some(2.0);
    });
    caught(&line, "its rating isn't its items' over", |l| {
        l.items[3].over = true
    });
    let other = single("LVS", "", note("Matches"), Rating::OK);
    assert_eq!(problems(&other), Vec::<String>::new());
    let held = estimated_line(Taken::default());
    let estimates: Vec<&str> = held.items.iter().map(|i| i.estimate.as_str()).collect();
    assert_eq!(
        estimates,
        [
            "",
            "estimated_electromigration_at_125c",
            "estimated_licon_electromigration",
            "",
            "estimated_electromigration_at_125c",
            "estimated_licon_electromigration",
        ]
    );
}

/// The review of C1's electromigration cases (findings 1 and 4), each
/// through the whole gate: a layer's worst and a wire of its own at the
/// worst's point, of another width, both items, as table.py renders them;
/// the worst's own record among those over the limit no item of its own,
/// its child kept on the worst's; and each layer's shortfall held by what
/// the block accepts, so that clearing a second layer's over is refused. A
/// layer's worst listed twice is a report's of the layer twice, which
/// table.py renders (the MR 13 probe's duplicated nets), so the gate can't
/// refuse it.
#[test]
fn each_wire_once_and_each_layer_held() {
    let wire = |ratio: f64, x_um: f64| WireCurrent {
        value_ma: ratio,
        limit_ma: 1.0,
        ratio,
        x_um,
        instance: "X1".into(),
        state: "idle".into(),
        figure: "average".into(),
        ..WireCurrent::default()
    };
    let mut own = wire(1.5, 0.0);
    own.child = "//blocks/child:child".into();
    let mut report = ElectromigrationReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: vec!["the DC state idle".into()],
        states: vec!["idle".into()],
        conditions: "tt".into(),
        no_activity: "DC".into(),
        nets: vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![
                LayerCurrent {
                    layer: "m1".into(),
                    worst: wire(1.5, 0.0).into(),
                    over: vec![own],
                    ..LayerCurrent::default()
                },
                LayerCurrent {
                    layer: "m2".into(),
                    worst: wire(1.2, 1.0).into(),
                    over: vec![wire(1.2, 1.0)],
                    ..LayerCurrent::default()
                },
            ],
            ..NetCurrent::default()
        }],
        ..ElectromigrationReport::default()
    };
    let known = listed(
        &[
            "electromigration|vdd: m1|2|okay",
            "electromigration|vdd: m2|2|okay",
        ],
        &[],
        Taken::default(),
    );
    let line = line_of(&report, &known);
    let shown: Vec<(&str, &str, bool, &str)> = line
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.role.as_str(),
                i.over,
                i.places[0].child.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("vdd: m1", WORST, true, "//blocks/child:child"),
            ("vdd: m2", WORST, true, ""),
        ]
    );
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
    // Another wire at the worst's point, of another width: an item.
    let mut other = wire(1.2, 0.0);
    other.width_um = 2.0;
    report.nets[0].layers[0].over.push(other);
    let beside = line_of(&report, &known);
    assert_eq!(beside.items.len(), 3);
    assert_eq!(
        (beside.items[1].role.as_str(), beside.items[1].ratio),
        (OVER, 1.2)
    );
    assert_eq!(crate::gate::consistent_line(&beside), Vec::<String>::new());
    let refuses = |line: &Line, problem: &str| {
        let found = crate::gate::consistent_line(line);
        assert!(
            found.iter().any(|p| p.ends_with(problem)),
            "{problem}: {found:?}"
        );
    };
    let mut cleared = line.clone();
    cleared.items[1].over = false;
    refuses(&cleared, "a worst's over isn't what the block accepts");
    let mut twice = line.clone();
    twice.items.push(twice.items[1].clone());
    assert_eq!(crate::gate::consistent_line(&twice), Vec::<String>::new());
    // The worst's own record twice among those over the limit, as a
    // report may give it, which table.py renders (review of C1's fixes,
    // finding 2): the first is the worst's, the second an item of its own.
    let mut doubled = report.clone();
    doubled.nets[0].layers[0].over.truncate(1);
    let copy = doubled.nets[0].layers[0].over[0].clone();
    doubled.nets[0].layers[0].over.push(copy);
    let twice = line_of(&doubled, &known);
    assert_eq!(
        twice
            .items
            .iter()
            .map(|i| i.role.as_str())
            .collect::<Vec<_>>(),
        [WORST, OVER, WORST]
    );
    assert_eq!(crate::gate::consistent_line(&twice), Vec::<String>::new());
    let _ = refuses;
}

/// Every rule of the items' contract that an electromigration line meets,
/// on edge inputs (the re-check of C1's fixes): a net and a layer named
/// twice, a net whose name begins another's, the worst's record repeated
/// among those over the limit, points of NaN, -0 and an infinity, entries at
/// bounds of NaN, -0, 0 and infinity and of an empty reason. Each composed
/// line passes the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    let bounded = std::cell::Cell::new(0);
    let mut passing = 0;
    for special in [f64::NAN, -0.0, f64::INFINITY] {
        let wire = |ratio: f64| WireCurrent {
            value_ma: ratio,
            limit_ma: 1.0,
            ratio,
            x_um: special,
            y_um: -0.0,
            state: "idle".into(),
            figure: "average".into(),
            ..WireCurrent::default()
        };
        let layer = |name: &str, ratio: f64| LayerCurrent {
            layer: name.into(),
            worst: wire(ratio).into(),
            over: if ratio > 1.0 {
                vec![wire(ratio), wire(ratio)]
            } else {
                Vec::new()
            },
            ..LayerCurrent::default()
        };
        let net = |name: &str| NetCurrent {
            net: name.into(),
            layers: vec![layer("m1", 1.5), layer("m1", 0.5), layer("m2", 0.5)],
            ..NetCurrent::default()
        };
        let report = ElectromigrationReport {
            cell: "toy".into(),
            pdk: "sky130A".into(),
            declared: vec!["the DC state idle".into()],
            states: vec!["idle".into()],
            conditions: "tt".into(),
            no_activity: "DC".into(),
            nets: vec![net("vdd"), net("vdd"), net("vdd2")],
            ..ElectromigrationReport::default()
        };
        for bound in ["nan", "-0", "0", "inf", "-inf", "1", "2"] {
            let known = [
                format!("electromigration|vdd: m1|{bound}|"),
                format!("electromigration|vdd2: m1|{bound}|why"),
            ];
            let known: Vec<&str> = known.iter().map(String::as_str).collect();
            let line = line_of(&report, &listed(&known, &[], Taken::default()));
            passing += usize::from(!line.result.starts_with("Fails: "));
            assert_eq!(
                crate::gate::consistent_line(&line),
                Vec::<String>::new(),
                "{special} {bound}: {}",
                line.result
            );
            bounded.set(bounded.get() + crate::gate::bounds_are_held(&line));
        }
    }
    assert!(passing > 0, "no line that doesn't fail");
    assert!(bounded.get() > 0, "no bound held");
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): nets and layers named so and of a name that begins with one, at a state named so; entries of them of such reasons.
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
    let mut passing = 0;
    for name in crate::gate::HOSTILE {
        for why in crate::gate::HOSTILE {
            let wire = |ratio: f64| WireCurrent {
                value_ma: ratio,
                limit_ma: 1.0,
                ratio,
                x_um: 1.0,
                y_um: 2.0,
                state: name.into(),
                figure: "average".into(),
                ..WireCurrent::default()
            };
            let layer = |layer: &str, ratio: f64| LayerCurrent {
                layer: layer.into(),
                worst: wire(ratio).into(),
                over: if ratio > 1.0 {
                    vec![wire(ratio)]
                } else {
                    Vec::new()
                },
                ..LayerCurrent::default()
            };
            let net = |net: &str| NetCurrent {
                net: net.into(),
                layers: vec![layer(name, 1.5), layer("m1", 0.5)],
                ..NetCurrent::default()
            };
            let report = ElectromigrationReport {
                cell: "toy".into(),
                pdk: "sky130A".into(),
                declared: vec![format!("the DC state {name}")],
                states: vec![name.into()],
                conditions: "tt".into(),
                no_activity: "DC".into(),
                nets: vec![net(name), net(&format!("{name}1")), net("X11")],
                ..ElectromigrationReport::default()
            };
            let known = [
                format!("electromigration|{name}: {name}|2|{why}"),
                format!("electromigration|{name}1: {name}|2|{why}"),
                format!("electromigration|X11: {name}|2|{name}"),
            ];
            let known: Vec<&str> = known.iter().map(String::as_str).collect();
            let line = line_of(&report, &listed(&known, &[], Taken::default()));
            passing += usize::from(!line.result.starts_with("Fails: "));
            holds(&line, &format!("{name:?} {why:?}"));
        }
    }
    assert!(passing > 150, "{passing} lines that don't fail");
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

/// Electromigration's "What checked it", whose rebuilt clauses, base and
/// tail the gate strips and whose limits' column it reads (`problems`), of
/// a source, conditions and a state of any words, with Ledare's estimates
/// and without (the gate-words review's, of every word): each composed
/// line passes the whole gate.
#[test]
fn what_checked_it_of_any_words() {
    for w in kept_words() {
        for estimated in [false, true] {
            let mut report = if estimated {
                estimated_report()
            } else {
                report()
            };
            report.conditions = w.clone();
            report.states = vec![w.clone()];
            report.declared = vec![format!("the DC state {w}")];
            let line = electromigration_line(
                &report,
                &w,
                false,
                &listed(&[], &[], Taken::default()),
                &block(BLOCK),
            )
            .expect("a line");
            assert_eq!(
                crate::gate::consistent_line(&line),
                Vec::<String>::new(),
                "{w:?} {estimated}: {}",
                line.by
            );
        }
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, the source, the conditions, a state and the estimates' text, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, estimate_fields, holds_of_every_field};
    type R = (ElectromigrationReport, String);
    let mut fields: Vec<Field<R>> = vec![
        ("the source", Box::new(|r: &mut R, w: &str| r.1 = w.into())),
        (
            "the conditions",
            Box::new(|r: &mut R, w: &str| r.0.conditions = w.into()),
        ),
        (
            "a state",
            Box::new(|r: &mut R, w: &str| {
                r.0.states = vec![w.into()];
                r.0.declared = vec![format!("the DC state {w}")];
            }),
        ),
    ];
    fields.extend(estimate_fields(|r: &mut R| &mut r.0.estimated));
    let (_, answers) = sky130a();
    let base = (estimated_report(), answers.electromigration.source.clone());
    holds_of_every_field(&base, &fields, |(report, source)| {
        Ok(vec![electromigration_line(
            report,
            source,
            false,
            &listed(&[], &[], Taken::default()),
            &block(BLOCK),
        )?])
    });
}

/// Every double of the electromigration report's wires, the worst and those over its limit, that the gate reads, each set alone to NaN, -0, 0
/// and both infinities (`gate::SPECIAL`): each line that the composer makes
/// passes the whole gate.
#[test]
fn the_lines_of_every_double() {
    use crate::gate::{Double, holds_of_every_double};
    type R = ElectromigrationReport;
    fn each(r: &mut R, set: impl Fn(&mut WireCurrent)) {
        for net in &mut r.nets {
            for layer in &mut net.layers {
                set(layer.worst.get_or_insert_default());
                for wire in &mut layer.over {
                    set(wire);
                }
            }
        }
    }
    let fields: Vec<Double<R>> = vec![
        (
            "a wire's current",
            Box::new(|r: &mut R, v: f64| each(r, |w| w.value_ma = v)),
        ),
        (
            "a wire's limit",
            Box::new(|r: &mut R, v: f64| each(r, |w| w.limit_ma = v)),
        ),
        (
            "a wire's ratio",
            Box::new(|r: &mut R, v: f64| each(r, |w| w.ratio = v)),
        ),
        (
            "a wire's judged current",
            Box::new(|r: &mut R, v: f64| each(r, |w| w.judged_value_ma = Some(v))),
        ),
        (
            "a wire's judged limit",
            Box::new(|r: &mut R, v: f64| each(r, |w| w.judged_limit_ma = Some(v))),
        ),
        (
            "a wire's judged ratio",
            Box::new(|r: &mut R, v: f64| each(r, |w| w.judged_ratio = Some(v))),
        ),
        (
            "a wire's x",
            Box::new(|r: &mut R, v: f64| each(r, |w| w.x_um = v)),
        ),
        (
            "a wire's y",
            Box::new(|r: &mut R, v: f64| each(r, |w| w.y_um = v)),
        ),
    ];
    let (_, answers) = sky130a();
    for base in [report(), estimated_report(), over_report()] {
        let composed = holds_of_every_double(&base, &fields, |report| {
            Ok(vec![electromigration_line(
                report,
                &answers.electromigration.source,
                false,
                &listed(&[], &[], Taken::default()),
                &block(BLOCK),
            )?])
        });
        assert!(composed.iter().any(|(_, n)| *n > 0), "{composed:?}");
    }
}

/// A layer whose worst, 1.25 of its limit, an entry accepts at 2, beside
/// another wire over its limit at 3 (the bound branch's review): the test
/// judges the worst alone, so the other wire's item is accepted beyond its
/// bound, as table.py renders it, and the line passes the whole gate
/// (signoff_table.proto's `Bound.RATIO`).
#[test]
fn another_wire_beyond_the_bound() {
    let wire = |ratio: f64, x: f64| WireCurrent {
        value_ma: ratio,
        limit_ma: 1.0,
        ratio,
        x_um: x,
        state: "idle".into(),
        figure: "average".into(),
        ..WireCurrent::default()
    };
    let report = ElectromigrationReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: vec!["the DC state idle".into()],
        states: vec!["idle".into()],
        conditions: "tt".into(),
        no_activity: "DC".into(),
        nets: vec![NetCurrent {
            net: "vdd".into(),
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: wire(1.25, 0.0).into(),
                over: vec![wire(1.25, 0.0), wire(3.0, 1.0)],
                ..LayerCurrent::default()
            }],
            ..NetCurrent::default()
        }],
        ..ElectromigrationReport::default()
    };
    let line = line_of(
        &report,
        &listed(&["electromigration|vdd: m1|2|w"], &[], Taken::default()),
    );
    assert!(
        line.result.contains("Accepts `vdd: m1` (at most 2): w"),
        "{}",
        line.result
    );
    let beyond: Vec<f64> = line
        .items
        .iter()
        .filter(|i| i.at_most.is_some() && i.ratio > 2.0)
        .map(|i| i.ratio)
        .collect();
    assert_eq!(beyond, [3.0]);
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
}
