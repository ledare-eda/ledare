// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage rows' words, as table.py wrote them: table_test.py's cases of the
//! voltages, of the crate's split (`voltages_lines`), which holds and
//! judges the report by the crate `voltages_reading` as table.py's does;
//! the row's branches that no case reaches, and its structure, some of a
//! row given `voltages_line` by hand (`by_hand`); and the circuit's
//! inventory of the rows that apply.

use std::collections::{BTreeMap, BTreeSet};

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Dict, Entry, Taken};
use pdk_rust_proto::ledare::voltage_figures::Kind;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Part, ProcessTable, SignoffTable, held_estimate, sentence::Of as Says,
};
use symmetry_report_rust_proto::ledare::{GroupParasitics, ParasiticRule, SymmetryReport};
use voltages_reading::{TransientFigure, apply_held, hold, known_issues};
use voltages_report_rust_proto::ledare::{ForwardBiasStatement, TimePast, VoltageCause};

use super::*;
use crate::arguments::Estimate;
use crate::gate::consistent;
use crate::heading::{marked, summary};
use crate::lines::Slot;

const GATE_BODY: &str = "estimated_gate_body_voltage";
const SKY130A: &str = "sky130A";

/// table_test.py's toy block on sky130A: its devices' voltages, two
/// devices at the DC state midway, which pass (`_reports().voltages`).
fn toy() -> Report {
    let terminal = |item: &str, quantity: &str, volts: f64, limit_v: f64, ratio: f64| Finding {
        item: item.into(),
        quantity: quantity.into(),
        volts,
        limit_v,
        ratio,
        sources: vec!["SkyWater's ranges".into()],
        ..Finding::default()
    };
    Report {
        cell: "toy".into(),
        pdk: SKY130A.into(),
        device_count: 2,
        declared: vec!["the DC state midway".into()],
        no_activity: "biased at DC".into(),
        kind: Kind::MODEL_VALIDITY.into(),
        source: "SkyWater's ranges".into(),
        conditions: "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V".into(),
        supply_v: 1.949,
        states: vec!["midway".into()],
        supplies: vec![terminal("core: supply", "", 1.949, 1.95, 0.99949)],
        terminals: vec![
            terminal("M1: reverse V_DB", "reverse V_DB", 1.949, 1.95, 0.99949),
            Finding {
                unchecked: "SkyWater's ranges give none".into(),
                sources: Vec::new(),
                ..terminal("M1: V_GB", "V_GB", 1.4, 0.0, 0.0)
            },
            terminal("M2: V_GS", "V_GS", 0.9, 1.95, 0.46),
        ],
        ..Report::default()
    }
}

/// sky130A's estimate of a MOSFET's gate-to-body voltage, of a class and
/// polarity, with how many items it held, as its report says it.
fn gate_body(figure: &str, held: i32) -> EstimatedFigure {
    EstimatedFigure {
        hazard: "voltages".into(),
        figure: figure.into(),
        field: "gate_body".into(),
        estimate: GATE_BODY.into(),
        firmness: "Ledare's rough estimate".into(),
        basis: "another PDK's rule".into(),
        source: "GF180MCU's gate maximum to any node, and IHP's VGB_MAX".into(),
        missing: "SkyWater's ranges give none".into(),
        held,
        ..EstimatedFigure::default()
    }
}

/// The toy block's report where Ledare's estimate holds its NMOS's |V_GB|,
/// within it (`_estimated_reports().voltages`).
fn estimated_toy() -> Report {
    let mut report = toy();
    let gate = &mut report.terminals[1];
    gate.unchecked.clear();
    gate.device_class = "core".into();
    gate.kind = "nmos".into();
    gate.limit_v = 1.95;
    gate.ratio = 1.4 / 1.95;
    gate.beyond_v = 1.4;
    gate.estimate = GATE_BODY.into();
    report.estimated = [
        "core: nmos",
        "core: pmos",
        "thick_oxide: nmos",
        "thick_oxide: pmos",
    ]
    .iter()
    .map(|figure| gate_body(figure, i32::from(*figure == "core: nmos")))
    .collect();
    report
}

/// A block whose voltage check reads sky130A's estimate of |V_GB|.
fn block() -> Block {
    Block {
        estimates: vec![Estimate {
            name: GATE_BODY.into(),
            pdks: vec![SKY130A.into()],
            answers: "voltages".into(),
            unit: "V".into(),
        }],
        readers: vec![("voltages".into(), vec!["voltages".into()])],
        ..Block::default()
    }
}

/// What the block lists of the voltages on the row, `<item>|<at_most>|<why>`
/// as table_test.py's `known` gives it, "" for no bound, and what it takes
/// of Ledare's estimates.
fn listed(known: &[&str], taken: Taken) -> Listed {
    let mut entries: Dict<Entry> = Dict::new();
    for line in known {
        let [item, at_most, why] = line.splitn(3, '|').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        entries.set(
            item,
            Entry {
                why: why.to_string(),
                at_most: (!at_most.is_empty()).then(|| at_most.parse().unwrap()),
            },
        );
    }
    let mut listed_entries = Dict::new();
    listed_entries.set("voltages", entries);
    Listed {
        listed_entries,
        taken,
        ..Listed::default()
    }
}

/// The block's own figure for `core`'s transients, as its exceptions file
/// gives it (`--transient-figures`).
fn core_figure(peak: f64, duty: f64, why: &str) -> Dict<listing::TransientFigure> {
    let mut figures = Dict::new();
    figures.set(
        "core",
        listing::TransientFigure {
            peak,
            duty,
            why: why.to_string(),
        },
    );
    figures
}

/// What the block lists and takes, as `listed` gives them, with its own
/// figures for its classes' transients.
fn listed_with(known: &[&str], taken: Taken, figures: &Dict<listing::TransientFigure>) -> Listed {
    Listed {
        transient_figures: figures.clone(),
        ..listed(known, taken)
    }
}

/// What the block takes of sky130A's estimate of |V_GB|: its own figure of
/// `core: nmos`, with why.
fn overridden(why: &str, figure: f64) -> Taken {
    let mut taken = Taken::default();
    taken.overridden.set(GATE_BODY, why.to_string());
    let mut own = Dict::new();
    own.set("core: nmos", figure);
    taken.figures.set(GATE_BODY, own);
    taken
}

/// Ledare's estimated figure of each finding that an estimate held, as the
/// action held it, for a call of `voltages_line` of a report of the test's.
fn estimated_of(report: &Report) -> BTreeMap<(String, String), f64> {
    report
        .terminals
        .iter()
        .chain(&report.transients)
        .filter(|f| !f.estimate.is_empty() && f.unchecked.is_empty())
        .map(|f| ((f.estimate.clone(), figure_of(f)), f.limit_v))
        .collect()
}

/// The toy block's rows of `report`, as the split gives them, held and
/// judged by what `listed` lists and takes, each row of its own listing,
/// of a caller without the circuit (`voltages_lines`), each as `Slot::line`
/// marks it.
fn split(report: &Report, listed: &Listed) -> Vec<Line> {
    voltages_lines(report, &block(), listed, None)
        .unwrap()
        .into_iter()
        .map(|mut line| {
            marked(&mut line);
            line
        })
        .collect()
}

/// The row of `part`, an Unlisted one among them (table_test.py's
/// `_voltage_row`).
fn voltage_row(report: &Report, listed: &Listed, part: &str) -> Line {
    split(report, listed)
        .into_iter()
        .find(|line| line.part == part)
        .unwrap_or_else(|| panic!("no row of {part}"))
}

/// The rows that the table lists, the Unlisted left out (table_test.py's
/// `_results`, of the voltages).
fn listed_rows(report: &Report, listed: &Listed) -> Vec<Line> {
    split(report, listed)
        .into_iter()
        .filter(|line| line.rating.as_known() != Some(UNLISTED))
        .collect()
}

/// `voltages_line` of `report`'s findings of `part`, given by hand with
/// `listed` and no problems: a row's own inputs, of a state that the split
/// gives only of a report whose ratios the probe mutates, an entry's bound
/// of 0 that the row's items meet.
fn by_hand(report: &Report, listed: &Listed, part: &str) -> Line {
    let mut row = report.clone();
    row.supplies.retain(|_| part == "supply");
    row.terminals.retain(|f| voltage_part(&f.quantity) == part);
    row.transients.retain(|f| voltage_part(&f.quantity) == part);
    voltages_line(&row, &block(), listed, part, &[], &BTreeMap::new()).expect("a row")
}

/// `report` as the split holds and judges it, by the crate's own, of what
/// `listed` takes of no estimate and lists: `hold` of its own figures for
/// its classes' transients, whose events `apply_held` makes on a copy, and
/// the copy marked by `known_issues`.
fn judged(report: &Report, listed: &Listed) -> Report {
    let mut figures = Dict::new();
    for (class, figure) in &listed.transient_figures.items {
        figures.set(
            class,
            TransientFigure {
                peak: figure.peak,
                duty: figure.duty,
                why: figure.why.clone(),
            },
        );
    }
    let mut held = report.clone();
    apply_held(&mut held, &hold(report, &Taken::default(), &figures).events);
    let entries: Vec<(String, pool_reading::Listed)> = listed
        .entries("voltages")
        .items
        .into_iter()
        .map(|(item, entry)| {
            let why = entry.why;
            let at_most = entry.at_most;
            (item, pool_reading::Listed { why, at_most })
        })
        .collect();
    known_issues(&mut held, &entries, &mut Vec::new()).unwrap();
    held
}

/// table_test.py's "voltage sources belong only to their quantities": each
/// row names the sources of its own findings' figures, those that the PDK
/// publishes, never the report's joined summary nor a source that an
/// estimate's finding carries, and Ledare's estimate on the row that it
/// holds.
#[test]
fn voltage_sources_belong_only_to_their_quantities() {
    let mut report = estimated_toy();
    report.source = "a joined summary that no row should copy".into();
    report.supplies[0].sources = vec!["Supply rules".into()];
    for finding in &mut report.terminals {
        finding.sources = vec![if finding.quantity.starts_with("reverse ") {
            "Junction rules".into()
        } else {
            "Gate rules".into()
        }];
        if !finding.estimate.is_empty() {
            finding.sources = vec!["not a PDK figure's source".into()];
        }
    }
    report.terminals.push(Finding {
        item: "C1: V_AB".into(),
        quantity: "V_AB".into(),
        kind: "capacitor".into(),
        device_class: "mim".into(),
        volts: 1.0,
        limit_v: 6.6,
        ratio: 1.0 / 6.6,
        sources: vec!["MIM specifications, 6.2(c)".into()],
        ..Finding::default()
    });
    let sources = [
        ("supply", "Supply rules"),
        ("gate and channel", "Gate rules"),
        ("junctions", "Junction rules"),
        ("passives", "MIM specifications, 6.2(c)"),
    ];
    for (part, source) in sources {
        let line = voltage_row(&report, &listed(&[], Taken::default()), part);
        let by = &line.by;
        assert!(by.contains(source), "{part}: {by}");
        assert!(!by.contains(&report.source), "{part}: {by}");
        assert!(!by.contains("not a PDK figure's source"), "{part}: {by}");
        for (_, other) in sources {
            if other != source {
                assert!(!by.contains(other), "{part}: {by}");
            }
        }
        assert_eq!(
            by.contains("the PDK package's rough estimate"),
            part == "gate and channel",
            "{part}: {by}"
        );
        assert_eq!(
            line.checked_by
                .sources
                .iter()
                .map(|s| s.words.as_str())
                .collect::<Vec<_>>(),
            [source],
        );
    }
}

/// table_test.py's "voltage transients do not copy DC hooks or refusals":
/// Transients names the activities alone, the DC rows the DC states alone,
/// and Transients doesn't say that the spec refuses a DC state.
#[test]
fn voltage_transients_do_not_copy_dc_hooks_or_refusals() {
    let mut report = toy();
    report.activities = vec!["cycling".into()];
    report.no_activity.clear();
    report.transients.push(Finding {
        item: "M3: V_DS".into(),
        quantity: "V_DS".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        volts: 2.1,
        limit_v: 1.95,
        ratio: 2.1 / 1.95,
        beyond_v: 2.096,
        over: true,
        time_s: Some(1e-9),
        past: TimePast {
            fraction: 0.02,
            ..TimePast::default()
        }
        .into(),
        ..Finding::default()
    });
    let figure = core_figure(1.1, 0.05, "brief excursion");
    let by_part = |report: &Report| -> BTreeMap<String, Line> {
        let listed = listed_with(&[], Taken::default(), &figure);
        split(report, &listed)
            .into_iter()
            .map(|line| (line.part.clone(), line))
            .collect()
    };
    let found = by_part(&report);
    let transient = &found["transients"];
    assert!(
        transient.by.contains("activity cycling"),
        "{}",
        transient.by
    );
    assert!(!transient.by.contains("midway"), "{}", transient.by);
    assert!(!found["gate and channel"].by.contains("cycling"));
    assert!(!found["supply"].by.contains("activity"));
    report.no_operating_point = "switching only".into();
    report.terminals.clear();
    report.states.clear();
    let transient = &by_part(&report)["transients"];
    assert!(
        !transient.result.contains("No DC state"),
        "{}",
        transient.result
    );
    assert!(transient.result.contains("Its activities put 1 item past"));
}

/// table_test.py's "voltage override does not relabel another class or
/// row": the block's own figure of the NMOS's |V_GB| is the gate row's
/// alone, a PMOS's transient on Transients is still against Ledare's
/// estimate, and a second class on the gate row keeps its basis.
#[test]
fn voltage_override_does_not_relabel_another_class_or_row() {
    let mut report = estimated_toy();
    for estimate in &mut report.estimated {
        if estimate.figure == "core: pmos" {
            estimate.held = 1;
        }
    }
    report.transients.push(Finding {
        item: "M3: V_GB".into(),
        quantity: "V_GB".into(),
        device_class: "core".into(),
        kind: "pmos".into(),
        volts: 2.0,
        limit_v: 1.95,
        ratio: 2.0 / 1.95,
        beyond_v: 1.996,
        over: true,
        time_s: Some(1e-9),
        estimate: GATE_BODY.into(),
        past: TimePast {
            fraction: 0.02,
            ..TimePast::default()
        }
        .into(),
        ..Finding::default()
    });
    let taken = overridden("NMOS only", 2.0);
    let figure = core_figure(1.1, 0.05, "brief");
    let listed = listed_with(&[], taken, &figure);
    let row_line = |report: &Report, part: &str| voltage_row(report, &listed, part);
    let (gate, transient) = (
        row_line(&report, "gate and channel"),
        row_line(&report, "transients"),
    );
    assert!(
        gate.resting.contains("against the block's own figure"),
        "{}",
        gate.resting
    );
    assert!(
        transient
            .resting
            .contains("against the PDK package's rough estimate"),
        "{}",
        transient.resting
    );
    assert!(
        !transient
            .by
            .contains("by the block's own figure, in place of the PDK package")
    );
    assert!(!transient.result.contains("NMOS only"));
    assert!(!transient.result.contains("core: nmos"));
    // A second class on the same quantity row keeps its original basis.
    report.terminals.push(Finding {
        item: "M4: V_GB".into(),
        quantity: "V_GB".into(),
        device_class: "core".into(),
        kind: "pmos".into(),
        volts: 1.4,
        limit_v: 1.95,
        ratio: 1.4 / 1.95,
        beyond_v: 1.4,
        estimate: GATE_BODY.into(),
        ..Finding::default()
    });
    let gate = row_line(&report, "gate and channel");
    assert!(
        gate.resting
            .contains("against the PDK package's rough estimate")
    );
    assert!(gate.resting.contains("against the block's own figure"));
    assert!(
        gate.by
            .contains("`core: pmos` by the PDK package's rough estimate"),
        "{}",
        gate.by
    );
    assert!(
        gate.by.contains("`core: nmos` by the block's own figure"),
        "{}",
        gate.by
    );
    let taken: Vec<held_estimate::Taken> = gate
        .checked_by
        .estimates
        .iter()
        .map(|e| e.taken.as_known().unwrap())
        .collect();
    assert_eq!(
        taken,
        [
            held_estimate::Taken::AS_LEDARES,
            held_estimate::Taken::OVERRIDDEN
        ]
    );
}

/// table_test.py's "the voltages line names the block's forward-biased
/// junctions": a stated junction past its figure is said marked and ringed,
/// the row OK; a statement of which the bench gives no evidence fails, Not
/// OK, and where listed is said so, with the entry's reason, Not OK still.
#[test]
fn the_voltages_line_names_the_block_s_forward_biased_junctions() {
    let mut report = toy();
    report.latchup_marked = true;
    report.terminals.push(Finding {
        item: "M2: forward V_SB".into(),
        device: "M2".into(),
        kind: "nmos".into(),
        quantity: "forward V_SB".into(),
        volts: 0.5,
        limit_v: 0.35,
        ratio: 0.5 / 0.35,
        over: true,
        beyond_v: 0.5,
        ..Finding::default()
    });
    report.forward_biased.push(ForwardBiasStatement {
        item: "M2: forward V_SB".into(),
        why: "a pad's".into(),
        ..ForwardBiasStatement::default()
    });
    let row = |report: &Report, known: &[&str]| {
        voltage_row(report, &listed(known, Taken::default()), "junctions")
    };
    let stated = row(&report, &[]);
    assert_eq!(stated.rating, Rating::OK, "{}", stated.result);
    assert!(
        stated
            .result
            .contains("`M2: forward V_SB` stated forward-biased, marked and ringed"),
        "{}",
        stated.result
    );
    assert!(!stated.result.contains("tolerance"));
    report.forward_biased.push(ForwardBiasStatement {
        item: "M1: forward V_DB".into(),
        why: "a pad's".into(),
        ..ForwardBiasStatement::default()
    });
    let stale = row(&report, &[]);
    assert_eq!(stale.rating, Rating::NOT_OK);
    assert!(
        stale.result.starts_with("Fails: M1: forward V_DB is "),
        "{}",
        stale.result
    );
    assert!(
        stale
            .result
            .contains("no condition of the bench forward-biases it")
    );
    // Its problems decide a failing row, which names no stated junction,
    // though its item is its statement's.
    assert_eq!(inconsistent(&stale), Vec::<String>::new());
    let listed = row(&report, &["M1: forward V_DB|1|no bench drives the pad"]);
    assert_eq!(listed.rating, Rating::NOT_OK);
    assert!(
        listed
            .result
            .contains("for which the bench gives no evidence, accepted: no bench drives the pad"),
        "{}",
        listed.result
    );
}

/// Two items over their figures at the DC states, each listed.
fn over(report: &mut Report, items: &[&str]) {
    for item in items {
        report.terminals.push(Finding {
            item: item.to_string(),
            quantity: "V_DS".into(),
            volts: 2.0,
            limit_v: 1.95,
            ratio: 1.02,
            over: true,
            ..Finding::default()
        });
    }
}

/// table_test.py's "the items at the worst ratio": those over their figures
/// first, each in natural order, M9 before M10.
#[test]
fn the_items_at_the_worst_ratio() {
    let mut report = toy();
    over(&mut report, &["M10: V_DS", "M9: V_DS"]);
    let known = ["M10: V_DS|1.05|kicked", "M9: V_DS|1.05|kicked"];
    let line = voltage_row(
        &report,
        &listed(&known, Taken::default()),
        "gate and channel",
    );
    assert!(
        line.result
            .starts_with("Worst 1.0 of 1.95 V, `M9: V_DS` and `M10: V_DS`"),
        "{}",
        line.result
    );
}

/// table_test.py's "a Not OK line's worst is of what falls short": not an
/// item that meets its figure within the tolerance of the analysis that
/// gave it at a higher ratio, a forward bias on the junctions' row.
#[test]
fn a_not_ok_lines_worst_is_of_what_falls_short() {
    let mut report = toy();
    over(&mut report, &["M9: V_DS"]);
    report.terminals.push(Finding {
        item: "M3: forward V_DB".into(),
        quantity: "forward V_DB".into(),
        volts: 0.107,
        limit_v: 0.1,
        ratio: 1.07,
        ..Finding::default()
    });
    let line = voltage_row(
        &report,
        &listed(&["M9: V_DS|1.05|kicked"], Taken::default()),
        "gate and channel",
    );
    assert_eq!(line.rating, Rating::NOT_OK);
    assert!(
        line.result
            .starts_with("Worst 1.0 of 1.95 V, `M9: V_DS`. Accepts"),
        "{}",
        line.result
    );
    assert!(!line.result.contains("forward V_DB"));
}

/// table_test.py's "a worst within its tolerance says that it meets it":
/// alone at a ratio that reads above 1, or beside items at most their
/// figures at one that reads 1.0; and a Not OK line names it nowhere.
#[test]
fn a_worst_within_its_tolerance_says_that_it_meets_it() {
    let mut report = toy();
    report.terminals.push(Finding {
        item: "M3: forward V_DB".into(),
        quantity: "forward V_DB".into(),
        volts: 0.107,
        limit_v: 0.1,
        ratio: 1.07,
        ..Finding::default()
    });
    let none = listed(&[], Taken::default());
    let junctions = |report: &Report, listed: &Listed| voltage_row(report, listed, "junctions");
    let line = junctions(&report, &none);
    assert_eq!(line.rating, Rating::OK);
    assert!(
        line.result.starts_with(
            "Worst 1.1 of 0.1 V, `M3: forward V_DB`, which meets it within the tolerance of \
             the analysis that gave it. "
        ),
        "{}",
        line.result
    );
    let within = report.terminals.len() - 1;
    report.terminals[within].volts = 0.1004;
    report.terminals[within].ratio = 1.004;
    let line = junctions(&report, &none);
    assert!(
        line.result.starts_with(
            "Worst 1.0 of their figures, `M1: reverse V_DB` and `M3: forward V_DB`; `M3: \
             forward V_DB` meets it within the tolerance of the analysis that gave it. "
        ),
        "{}",
        line.result
    );
    report.terminals[within].volts = 0.107;
    report.terminals[within].ratio = 1.07;
    let mut over = report.terminals[within].clone();
    over.item = "M4: forward V_DB".into();
    over.ratio = 1.12;
    over.over = true;
    report.terminals.push(over);
    let line = junctions(
        &report,
        &listed(&["M4: forward V_DB|1.15|kicked"], Taken::default()),
    );
    assert_eq!(line.rating, Rating::NOT_OK);
    assert!(
        line.result
            .starts_with("Worst 1.1 of 0.1 V, `M4: forward V_DB`. Accepts"),
        "{}",
        line.result
    );
    assert!(!line.result.contains("M3: forward V_DB"));
}

/// table_test.py's "a node and its cause that the block accepts": the node
/// that puts items over their figures, by a cause, with its why and bound.
#[test]
fn a_node_and_its_cause_that_the_block_accepts() {
    let mut report = toy();
    for item in ["M3: V_DS", "M4: V_GD"] {
        report.transients.push(Finding {
            item: item.into(),
            quantity: item.split(": ").nth(1).unwrap().into(),
            volts: 2.1,
            limit_v: 1.95,
            ratio: 1.077,
            over: true,
            state: "cycling".into(),
            time_s: Some(1e-9),
            causes: vec![VoltageCause {
                node: "x".into(),
                beyond_v: 0.15,
                volts: 2.1,
                ..VoltageCause::default()
            }],
            ..Finding::default()
        });
    }
    let line = voltage_row(
        &report,
        &listed(
            &["x: overshoot|1.09|kicked past the rail"],
            Taken::default(),
        ),
        "gate and channel",
    );
    assert!(
        line.result
            .contains("Accepts `x: overshoot` (at most 1.09): kicked past the rail"),
        "{}",
        line.result
    );
    let nets: Vec<&str> = line
        .items
        .iter()
        .flat_map(|item| item.places.iter().flat_map(|p| p.nets.iter()))
        .map(String::as_str)
        .collect();
    assert_eq!(nets, ["x", "x"]);
}

/// The toy block's report, its activity putting two items past their DC
/// figures, the second for `longest` of a period, and, where `forward`, a
/// PMOS's forward bias (table_test.py's `kicked`).
fn kicked(longest: f64, forward: bool) -> Report {
    let mut report = toy();
    let mut kicks = vec![
        ("M3: V_GS", 2.1, 1.95, 0.03),
        ("M4: V_DS", 2.0, 1.95, longest),
    ];
    if forward {
        kicks.push(("M5: forward V_DB", 0.15, 0.1, 0.01));
    }
    for (item, volts, limit, fraction) in kicks {
        let (device, quantity) = item.split_once(": ").unwrap();
        report.transients.push(Finding {
            item: item.into(),
            device: device.into(),
            device_class: "core".into(),
            kind: if device == "M5" { "pmos" } else { "nmos" }.into(),
            quantity: quantity.into(),
            volts,
            beyond_v: volts - 0.004,
            limit_v: limit,
            ratio: volts / limit,
            over: true,
            state: "cycling".into(),
            condition: "ss".into(),
            time_s: Some(1e-9),
            past: TimePast {
                fraction,
                seconds: fraction * 2e-9,
                state: "cycling".into(),
                ..TimePast::default()
            }
            .into(),
            ..Finding::default()
        });
    }
    report
}

/// Every row of `report` that the table lists, of the block's own `figure`
/// and judged by `known` (table_test.py's `_results` of the voltages).
fn rows(report: &Report, known: &[&str], figure: &Dict<listing::TransientFigure>) -> Vec<Line> {
    listed_rows(report, &listed_with(known, Taken::default(), figure))
}

fn row<'a>(rows: &'a [Line], part: &str) -> &'a Line {
    rows.iter()
        .find(|line| line.part == part)
        .unwrap_or_else(|| panic!("no row of {part}"))
}

/// table_test.py's "transients against the block's own figure": the items
/// of a class over their DC figures over the activities' periods that the
/// block's own figure holds: rated against it where they meet it, said
/// apart with the figure and why, and counted in the process's heading; a
/// row Not OK for what the figure doesn't hold, a forward bias, plainly; one
/// Not OK for an item beyond the figure, against it.
#[test]
fn transients_against_the_blocks_own_figure() {
    let figure = core_figure(1.1, 0.05, "the models a little past them");
    let found = rows(&kicked(0.02, false), &[], &figure);
    let line = row(&found, "transients");
    assert_eq!(
        (line.rating.as_known().unwrap(), line.resting.as_str()),
        (Rating::OK, "transients against the block's own figure")
    );
    assert!(
        line.result.contains(
            "Its activities put 2 items past 1.95 V, within the block's own figure for \
             `core`'s transients, at most 1.1 of the figure that holds each at DC for at most \
             5 % of a period: worst 1.08 of 1.95 V, `M3: V_GS`, and past it for at most 3 % of \
             a period, `M3: V_GS`. A `transient_figure` entry in its exceptions file gives it in \
             place of the DC figure: the models a little past them"
        ),
        "{}",
        line.result
    );
    assert!(!line.result.contains("Worst 1.1"));
    assert!(
        line.by.ends_with(
            "; the transients of `core` by the block's own figure, in place of the figures \
             that hold them at DC"
        ),
        "{}",
        line.by
    );
    assert!(
        summary(&found)
            .0
            .contains("OK (1 with transients against the block's own figure)"),
        "{}",
        summary(&found).0
    );
    // One item, said so.
    let mut alone = kicked(0.02, false);
    alone.transients.remove(1);
    assert!(
        row(&rows(&alone, &[], &figure), "transients")
            .result
            .contains("Its activities put 1 item past 1.95 V,")
    );
    // Without its figure, the same report fails, its items unlisted.
    assert_eq!(
        row(
            &rows(&kicked(0.02, false), &[], &Dict::new()),
            "gate and channel"
        )
        .rating,
        Rating::NOT_OK
    );
    let listed = ["M5: forward V_DB|1.6|a forward bias"];
    let found = rows(&kicked(0.02, true), &listed, &figure);
    assert_eq!(row(&found, "junctions").rating, Rating::NOT_OK);
    assert_eq!(row(&found, "junctions").resting, "");
    let line = row(&found, "transients");
    assert_eq!(line.rating, Rating::OK);
    assert!(line.result.contains("within the block's own figure"));
    assert!(
        summary(&found)
            .0
            .contains("1 with transients against the block's own figure"),
        "{}",
        summary(&found).0
    );
    let found = rows(
        &kicked(0.08, true),
        &[listed[0], "M4: V_DS|1.03|longer"],
        &figure,
    );
    let line = row(&found, "transients");
    assert_eq!(
        (line.rating.as_known().unwrap(), line.resting.as_str()),
        (Rating::NOT_OK, "transients against the block's own figure")
    );
    assert!(
        line.result
            .contains("`M4: V_DS` beyond the block's own figure for `core`'s transients"),
        "{}",
        line.result
    );
}

/// table_test.py's "voltage estimates are counted on each row that holds
/// them": Ledare's estimate of |V_GB| holds a DC state's item on the gate
/// row and an activity's on Transients, which the heading counts on each.
#[test]
fn voltage_estimates_are_counted_on_each_row_that_holds_them() {
    let mut report = estimated_toy();
    let mut transient = report
        .terminals
        .iter()
        .find(|f| f.quantity == "V_GB")
        .unwrap()
        .clone();
    transient.volts = 2.1;
    transient.beyond_v = 2.096;
    transient.ratio = 2.1 / 1.95;
    transient.over = true;
    transient.time_s = Some(1e-9);
    transient.past = TimePast {
        fraction: 0.02,
        ..TimePast::default()
    }
    .into();
    report.transients.push(transient);
    let found = rows(&report, &[], &core_figure(1.1, 0.05, "the block's claim"));
    assert_eq!(
        found
            .iter()
            .filter(|line| line
                .resting
                .contains("against the PDK package's rough estimate"))
            .count(),
        2
    );
    assert!(
        summary(&found).0.contains(
            "2 against the PDK package's estimates, 1 with transients against the block's own figure"
        ),
        "{}",
        summary(&found).0
    );
}

// The row's branches that table_test.py's cases reach through the split
// alone, or not at all.

/// A row that its problems fail says them, and rests only on the estimates
/// of which an item falls short; one that the block opts out of says why,
/// Unchecked, or the report's reason alone, Unlisted; and one of a block
/// without a device has nothing at risk.
#[test]
fn a_failing_an_opted_out_and_an_empty_row() {
    let report = estimated_toy();
    let estimated = estimated_of(&report);
    // The row's own function, of its report as given, and its problems.
    let failed = voltages_line(
        &report,
        &block(),
        &listed(&[], Taken::default()),
        "gate and channel",
        &["one".into(), "two".into()],
        &estimated,
    )
    .unwrap();
    assert_eq!(failed.rating, Rating::NOT_OK);
    assert_eq!(failed.result, "Fails: one; two");
    assert_eq!(failed.resting, "");
    assert!(
        failed
            .by
            .contains("`V_GB` by the PDK package's rough estimate"),
        "{}",
        failed.by
    );
    let mut unchecked = toy();
    unchecked.unchecked = "no spec".into();
    let mut opted = listed(&[], Taken::default());
    opted.listed_unchecked.set("voltages", "no spec yet".into());
    let line = voltages_line(
        &unchecked,
        &block(),
        &opted,
        "supply",
        &[],
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(
        (
            line.rating.as_known().unwrap(),
            line.result.as_str(),
            line.by.as_str()
        ),
        (
            Rating::UNCHECKED,
            "Unchecked, as its exceptions file lists: no spec yet",
            ""
        )
    );
    let line = voltages_line(
        &unchecked,
        &block(),
        &Listed::default(),
        "supply",
        &[],
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(line.rating.as_known(), Some(UNLISTED));
    assert_eq!(line.result, "no spec");
    let none = Report {
        device_count: 0,
        ..toy()
    };
    let line = voltages_line(
        &none,
        &block(),
        &Listed::default(),
        "supply",
        &[],
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(
        (
            line.rating.as_known().unwrap(),
            line.result.as_str(),
            line.by.as_str()
        ),
        (Rating::OK, "No device", "Circuit inventory: no device")
    );
}

/// The supply's row names the use's highest supply and no hook; a row that
/// no figure holds an item of is Unlisted; a declined estimate leaves its
/// items unchecked, the block's reason, and the row Unchecked; and a row
/// Not OK for the PDK's figures says that every item of an estimate meets
/// it.
#[test]
fn a_supply_a_declined_estimate_and_an_estimate_met() {
    let report = estimated_toy();
    let supply = voltage_row(&report, &listed(&[], Taken::default()), "supply");
    assert_eq!(
        supply.by,
        "SkyWater's ranges (model validity, not limits for a device's life): the use's highest \
         supply, 1.949 V, against each class"
    );
    assert_eq!(supply.result, "Worst 1.0 of 1.95 V, `core: supply`");
    assert_eq!(supply.rating, Rating::OK);
    let mut unheld = toy();
    unheld.terminals.truncate(2);
    unheld.terminals.remove(0);
    let line = voltage_row(&unheld, &Listed::default(), "gate and channel");
    assert_eq!(line.rating.as_known(), Some(UNLISTED));
    assert_eq!(
        line.result,
        "`V_GB` unchecked: SkyWater's ranges give none. No activity: \"biased at DC\", as the \
         spec says"
    );
    let mut declined = Taken::default();
    declined
        .declined
        .set(GATE_BODY, "too rough for it".to_string());
    let line = voltage_row(&report, &listed(&[], declined), "gate and channel");
    assert_eq!(line.rating, Rating::UNCHECKED);
    assert!(
        line.result.contains(
            "`V_GB` unchecked: The PDK package's rough estimate declined, as its exceptions file \
             lists: too rough for it. No activity"
        ),
        "{}",
        line.result
    );
    assert!(
        !line.by.contains("the PDK package's rough estimate"),
        "{}",
        line.by
    );
    let left_out: Vec<Whose> = line
        .sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Says::LeftOut(left_out)) => left_out.whose.as_known(),
            _ => None,
        })
        .collect();
    assert_eq!(left_out, [Whose::BLOCK, Whose::SPEC]);
    let mut short = estimated_toy();
    over(&mut short, &["M9: V_DS"]);
    let line = voltage_row(
        &short,
        &listed(&["M9: V_DS|1.05|kicked"], Taken::default()),
        "gate and channel",
    );
    assert_eq!(line.rating, Rating::NOT_OK);
    assert_eq!(line.resting, "");
    assert!(
        line.result.ends_with(
            "`V_GB` by the PDK package's rough estimate, which every item that it holds meets"
        ),
        "{}",
        line.result
    );
}

/// The block's own figure in place of Ledare's estimate: said with both
/// figures and why, held against it, and refused where the block gives no
/// reason for it, in Python's words.
#[test]
fn an_estimate_overridden_and_its_refusal() {
    let report = estimated_toy();
    let taken = overridden("measured on silicon", 2.0);
    let line = voltage_row(&report, &listed(&[], taken.clone()), "gate and channel");
    assert_eq!(line.rating, Rating::OK);
    assert_eq!(
        line.resting,
        "V_GB against the block's own figure, in place of the PDK package's estimate"
    );
    assert!(
        line.result.contains(
            "Its exceptions file gives 2 V for core: nmos in place of the PDK package's rough \
             estimate, 1.95 V for core: nmos: measured on silicon"
        ),
        "{}",
        line.result
    );
    let given = &line.checked_by.estimates[0];
    assert_eq!(
        (
            given.ledares[0].value,
            given.blocks[0].value,
            given.unit.as_str()
        ),
        (1.95, 2.0, "V")
    );
    let mut reasonless = taken;
    reasonless.overridden = Dict::new();
    reasonless.overridden.set("another", "why".to_string());
    assert_eq!(
        voltages_lines(&report, &block(), &listed(&[], reasonless), None),
        Err("'estimated_gate_body_voltage'".to_string())
    );
}

/// A one-part table of `line`, as `Slot::line` takes it.
fn table_of(line: &Line) -> SignoffTable {
    let marked = Slot::line(line.clone()).listed().cloned().unwrap();
    let lines = vec![marked];
    let (summary, counts) = summary(&lines);
    let processes = vec![ProcessTable {
        pdk: SKY130A.into(),
        parts: vec![Part {
            basis: Basis::RULE.into(),
            summary,
            counts,
            lines,
            ..Part::default()
        }],
        ..ProcessTable::default()
    }];
    let introduction = crate::render::introduction(&processes);
    SignoffTable {
        processes,
        introduction,
        ..SignoffTable::default()
    }
}

/// A row's structure holds its own words: what checked it its sources',
/// their kind's, what it measured and the hooks and the conditions read,
/// the junctions stated forward-biased their acceptance's, each item that
/// its worst names among its items, and each estimate that its rating
/// rests on among those that checked it (`inconsistent`); and the hooks
/// said in what checked it, as `gate::consistent` holds every line's.
#[test]
fn a_row_s_structure_holds_its_words() {
    let figure = core_figure(1.1, 0.05, "brief");
    for line in rows(&kicked(0.08, true), &["M5: forward V_DB|1.6|a"], &figure) {
        assert_eq!(inconsistent(&line), Vec::<String>::new(), "{}", line.check);
        assert_eq!(
            consistent(&table_of(&line)),
            Vec::<String>::new(),
            "{}",
            line.check
        );
    }
    let gate = || voltage_row(&estimated_toy(), &Listed::default(), "gate and channel");
    assert_eq!(inconsistent(&gate()), Vec::<String>::new());
    assert_eq!(consistent(&table_of(&gate())), Vec::<String>::new());
    // A 0 and a -0 bound, one clause in the first's words (the probe's), of
    // a row given by hand, as no item of the split's is within them.
    let zeros = listed(
        &["fn: overshoot|-0|w2", "outn: overshoot|0|w2"],
        Taken::default(),
    );
    let line = by_hand(&estimated_toy(), &zeros, "gate and channel");
    assert!(
        line.result
            .contains("Accepts `fn: overshoot` and `outn: overshoot` (each at most -0): w2"),
        "{}",
        line.result
    );
    assert_eq!(consistent(&table_of(&line)), Vec::<String>::new());
    let mut line = gate();
    line.items.clear();
    line.checked_by = CheckedBy::default().into();
    line.part = "supply".into();
    assert_eq!(
        inconsistent(&line),
        [
            "its check isn't its part's",
            "what follows its rating names an estimate that didn't check it",
            "its worst isn't its items'",
            "what follows its rating, `V_GB against the PDK package's rough estimate`, isn't its kind's",
        ]
    );
    let names: BTreeSet<&str> = line.rests_on.iter().map(|r| r.estimate.as_str()).collect();
    assert_eq!(names, BTreeSet::from([GATE_BODY]));
    let mut line = gate();
    line.by = line.by.replace("midway", "typical");
    assert_eq!(
        inconsistent(&line),
        ["what checked it isn't its structure's"]
    );
    assert_eq!(
        consistent(&table_of(&line)),
        [
            "sky130A Voltages: gate and channel: what checked it doesn't say its hooks",
            "sky130A Voltages: gate and channel: what checked it isn't its structure's",
        ]
    );
    // A junction stated forward-biased, named so.
    let mut report = toy();
    report.terminals.push(Finding {
        item: "M2: forward V_SB".into(),
        quantity: "forward V_SB".into(),
        volts: 0.5,
        limit_v: 0.35,
        ratio: 0.5 / 0.35,
        stated: "a pad's".into(),
        ..Finding::default()
    });
    let mut line = voltage_row(&report, &Listed::default(), "junctions");
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    let stated = line
        .sentences
        .iter_mut()
        .find(|s| matches!(&s.of, Some(Says::Acceptance(a)) if a.statement == FORWARD_BIAS))
        .unwrap();
    assert_eq!(
        stated.words,
        "`M2: forward V_SB` stated forward-biased, marked and ringed"
    );
    stated.words = "`M3: forward V_SB` stated forward-biased, marked and ringed".into();
    assert_eq!(
        inconsistent(&line),
        ["its stated junctions' words aren't their acceptance's"]
    );
}

/// A row's items are its report's findings, in the report's order, the
/// use's supply against each class, then the DC states', then the
/// activities', each of the finding's own fields.
#[test]
fn a_row_s_items_are_its_report_s_findings_in_its_order() {
    // M5's junction is the statement's, which the block lists no entry of.
    let known = ["M4: V_DS|1.03|longer"];
    let listed = listed_with(&known, Taken::default(), &core_figure(1.1, 0.05, "brief"));
    let mut report = kicked(0.08, true);
    report.latchup_marked = true;
    report.forward_biased.push(ForwardBiasStatement {
        item: "M5: forward V_DB".into(),
        why: "a pad's".into(),
        ..ForwardBiasStatement::default()
    });
    let held = judged(&report, &listed);
    let rows = split(&report, &listed);
    // Each finding the item of one row alone, each row's in the report's
    // order, of its own fields.
    let mut next = vec![0; rows.len()];
    for f in held
        .supplies
        .iter()
        .chain(&held.terminals)
        .chain(&held.transients)
    {
        let is = |item: &Item| {
            let met = f.transient_figure.as_option().filter(|t| t.met);
            // Why, what accepts it, the entry's name where it isn't the
            // item's own, and the entry's bound as the row lists it (each of
            // `known` states one, which the test marks the finding with).
            let (why, by, named, at_most) = match (f.stated.is_empty(), met) {
                (false, _) => (f.stated.as_str(), FORWARD_BIAS, "", None),
                (true, Some(t)) => (t.why.as_str(), OWN_FIGURE, "", None),
                (true, None) if !f.known_by.is_empty() => {
                    let named = if f.known_by == f.item {
                        ""
                    } else {
                        f.known_by.as_str()
                    };
                    (f.known.as_str(), KNOWN_VIOLATION, named, Some(f.at_most))
                }
                _ => ("", "", "", None),
            };
            item.accepted_as == named
                && (
                    item.item.as_str(),
                    item.quantity.as_str(),
                    item.value,
                    item.limit,
                    item.ratio,
                    item.over,
                    item.least,
                ) == (
                    f.item.as_str(),
                    f.quantity.as_str(),
                    f.volts,
                    f.limit_v,
                    f.ratio,
                    f.over,
                    false,
                )
                && (
                    item.state.as_str(),
                    item.condition.as_str(),
                    item.time_s,
                    item.accepted.as_str(),
                    item.accepted_by.as_str(),
                    item.at_most,
                    item.estimate.as_str(),
                    item.unchecked.as_str(),
                ) == (
                    f.state.as_str(),
                    f.condition.as_str(),
                    f.time_s,
                    why,
                    by,
                    at_most,
                    f.estimate.as_str(),
                    f.unchecked.as_str(),
                )
        };
        let at: Vec<usize> = (0..rows.len())
            .filter(|&r| rows[r].items.get(next[r]).is_some_and(is))
            .collect();
        assert_eq!(at.len(), 1, "{}: {at:?}", f.item);
        next[at[0]] += 1;
    }
    for (row, next) in rows.iter().zip(next) {
        assert_eq!(row.items.len(), next, "{}", row.check);
    }
    // The stated junction is its statement's, with its reason.
    let junctions = row(&rows, "junctions");
    let stated = junctions
        .items
        .iter()
        .find(|i| i.item == "M5: forward V_DB")
        .unwrap();
    assert_eq!(
        (stated.accepted.as_str(), stated.accepted_by.as_str()),
        ("a pad's", FORWARD_BIAS)
    );
    let reasons: Vec<(&str, &str)> = junctions
        .sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Says::Acceptance(a)) if a.statement == FORWARD_BIAS => Some(a),
            _ => None,
        })
        .flat_map(|a| a.items.iter().map(|i| (i.item.as_str(), i.why.as_str())))
        .collect();
    assert_eq!(reasons, [("M5: forward V_DB", "a pad's")]);
    assert_eq!(inconsistent(junctions), Vec::<String>::new());
}

/// The structure is the view's contract: each kind of it that the words
/// don't say, mutated with the words left as they are, fails
/// `inconsistent`: an item's figure as a least; the worst's ratio, an item
/// at it, and the order of those over their figures; an accepted item's
/// bound; a clause of what follows the rating of another kind, or of
/// another firmness; and a quantity left unchecked of another's reason.
#[test]
fn a_row_s_structure_mutated_without_its_words_fails() {
    let says = |line: &Line, problem: &str| {
        let found = inconsistent(line);
        assert!(found.iter().any(|p| p.contains(problem)), "{found:?}");
    };
    let figure = core_figure(1.1, 0.05, "the models a little past them");
    let found = rows(&kicked(0.02, true), &["M5: forward V_DB|1.6|a"], &figure);
    let junctions = row(&found, "junctions").clone();
    assert_eq!(inconsistent(&junctions), Vec::<String>::new());
    let mut line = junctions.clone();
    line.items[0].least = true;
    says(&line, "an item's figure isn't a most in volts");
    let mut line = junctions.clone();
    worst_of(&mut line).ratio += 1e-12;
    says(&line, "its worst isn't its items'");
    let mut line = junctions.clone();
    let named = worst_of(&mut line).items[0].clone();
    for item in &mut line.items {
        if item.item == named {
            item.ratio = 9.0;
        }
    }
    says(&line, "its worst isn't its items'");
    // A non-worst item over its figure past the worst's moves the worst;
    // one within it, which an item over decides, moves nothing.
    let mut line = junctions.clone();
    let other = line
        .items
        .iter()
        .position(|i| i.item == "M1: reverse V_DB")
        .unwrap();
    line.items[other].ratio = 5.0;
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    line.items[other].over = true;
    says(&line, "its worst isn't its items'");
    // `held` is of the figure (`figure_holds`); `over` is the report's
    // own, as the composer and the voltage check's test take it.
    let mut line = junctions.clone();
    line.items[other].held = false;
    says(&line, "an item is held where no figure holds it");
    let mut line = junctions.clone();
    for item in &mut line.items {
        if item.item == "M5: forward V_DB" && item.at_most.is_some() {
            item.at_most = Some(1.5);
        }
    }
    says(
        &line,
        "an item that `M5: forward V_DB` accepts isn't of its reason and bound",
    );
    let mut line = junctions.clone();
    for item in &mut line.items {
        if item.item == "M5: forward V_DB" && item.at_most.is_some() {
            item.accepted = "another reason".into();
        }
    }
    says(
        &line,
        "an item that `M5: forward V_DB` accepts isn't of its reason and bound",
    );
    // Items over their figures first: one over and one within, at 1.0.
    let mut report = toy();
    report.terminals[2].ratio = 0.99949;
    report.terminals.push(Finding {
        item: "M9: V_DS".into(),
        quantity: "V_DS".into(),
        volts: 1.95,
        limit_v: 1.95,
        ratio: 1.000_000_000_1,
        over: true,
        ..Finding::default()
    });
    let accepting = listed(&["M9: V_DS|1.05|at its figure"], Taken::default());
    let mut line = voltage_row(&report, &accepting, "gate and channel");
    assert!(
        line.result
            .starts_with("Worst 1.0 of 1.95 V, `M9: V_DS` and `M2: V_GS`"),
        "{}",
        line.result
    );
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    for item in &mut line.items {
        item.over = item.item == "M2: V_GS";
    }
    says(&line, "its worst isn't its items'");
    // What follows the rating, of its estimate as it checked the row.
    let gate = voltage_row(&estimated_toy(), &Listed::default(), "gate and channel");
    let mut line = gate.clone();
    line.rests_on[0].kind = resting::Kind::AGAINST_OWN_FIGURE.into();
    says(&line, "isn't its kind's");
    let mut line = gate.clone();
    line.checked_by.get_or_insert_default().estimates[0].firmness = "Ledare's estimate".into();
    says(&line, "isn't its kind's");
    // A quantity left unchecked, the block's where it declines the
    // estimate.
    let mut declined = Taken::default();
    declined
        .declined
        .set(GATE_BODY, "too rough for it".to_string());
    let report = estimated_toy();
    let mut line = voltage_row(&report, &listed(&[], declined), "gate and channel");
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    for sentence in &mut line.sentences {
        if let Some(Says::LeftOut(left_out)) = &mut sentence.of
            && left_out.whose == Whose::BLOCK
        {
            left_out.whose = Whose::REPORT.into();
        }
    }
    says(&line, "unchecked isn't BLOCK's");
}

/// The worst of `line`'s sentences.
fn worst_of(line: &mut Line) -> &mut signoff_table_rust_proto::ledare::signoff::table::Worst {
    line.sentences
        .iter_mut()
        .find_map(|s| match &mut s.of {
            Some(Says::Worst(worst)) => Some(&mut **worst),
            _ => None,
        })
        .unwrap()
}

/// A bound accepted is the entry's to the bit, as the row lists it, not as
/// the check marks the finding (`at_most`, 0 of an entry of none or -0): a
/// -0 of an entry is its items' -0, which a 0 on the item isn't. The row is
/// given by hand, its item marked as the check marks it, as no item of the
/// split's over its figure is within a bound of 0.
#[test]
fn an_accepted_bound_is_the_entry_s_to_the_bit() {
    let mut report = toy();
    over(&mut report, &["M9: V_DS"]);
    let marked = report.terminals.last_mut().unwrap();
    marked.known = "kicked".into();
    marked.known_by = "M9: V_DS".into();
    marked.at_most = 0.0;
    let line = by_hand(
        &report,
        &listed(&["M9: V_DS|-0|kicked"], Taken::default()),
        "gate and channel",
    );
    let item = line.items.iter().find(|i| i.item == "M9: V_DS").unwrap();
    assert_eq!(item.at_most.map(f64::to_bits), Some((-0.0f64).to_bits()));
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    let mut line = line.clone();
    for item in &mut line.items {
        if item.item == "M9: V_DS" {
            item.at_most = Some(0.0);
        }
    }
    assert_eq!(
        inconsistent(&line),
        ["an item that `M9: V_DS` accepts isn't of its reason and bound"]
    );
}

/// A junction that the block states forward-biased is accepted by its
/// statement, on the item and on the acceptance's item alike, with the
/// statement's reason, which the words don't say; either changed alone
/// fails.
#[test]
fn a_stated_junction_carries_its_statement_s_reason() {
    let mut report = toy();
    report.latchup_marked = true;
    report.terminals.push(Finding {
        item: "M2: forward V_SB".into(),
        device: "M2".into(),
        kind: "nmos".into(),
        quantity: "forward V_SB".into(),
        volts: 0.5,
        limit_v: 0.35,
        ratio: 0.5 / 0.35,
        over: true,
        beyond_v: 0.5,
        ..Finding::default()
    });
    report.forward_biased.push(ForwardBiasStatement {
        item: "M2: forward V_SB".into(),
        why: "a pad's ESD diode".into(),
        ..ForwardBiasStatement::default()
    });
    let line = voltage_row(&report, &Listed::default(), "junctions");
    let item = line
        .items
        .iter()
        .find(|i| i.item == "M2: forward V_SB")
        .unwrap();
    assert_eq!(
        (
            item.accepted.as_str(),
            item.accepted_by.as_str(),
            item.at_most
        ),
        ("a pad's ESD diode", FORWARD_BIAS, None)
    );
    assert!(
        !line.result.contains("a pad's ESD diode"),
        "{}",
        line.result
    );
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    let mut changed = line.clone();
    stated_of(&mut changed).why = "another".into();
    assert!(
        inconsistent(&changed)
            .iter()
            .any(|p| p.contains("isn't of its reason and bound")),
        "{:?}",
        inconsistent(&changed)
    );
    let mut changed = line.clone();
    for item in &mut changed.items {
        if item.item == "M2: forward V_SB" {
            item.accepted.clear();
            item.accepted_by.clear();
        }
    }
    assert!(
        inconsistent(&changed)
            .iter()
            .any(|p| p.contains("its stated junctions' items aren't their acceptance's")),
        "{:?}",
        inconsistent(&changed)
    );
}

/// A quantity left unchecked is the block's where an item of its reason
/// carries an estimate that the block declines, of the row's structure,
/// never by its words: a report's reason that reads as a decline is the
/// report's (MR 10's review).
#[test]
fn an_unchecked_quantity_s_owner_is_of_the_structure() {
    let mut report = toy();
    report.terminals[1].unchecked =
        "Model declined, as its exceptions file lists: too rough".into();
    let line = voltage_row(&report, &Listed::default(), "gate and channel");
    let owners: Vec<Whose> = line
        .sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Says::LeftOut(l)) if l.what != [CHECK] && l.whose != Whose::SPEC => {
                l.whose.as_known()
            }
            _ => None,
        })
        .collect();
    assert_eq!(owners, [Whose::REPORT]);
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    // A decline of an estimate that the report counts none held is the
    // block's, said so in what checked it.
    let mut report = estimated_toy();
    for e in &mut report.estimated {
        e.held = 0;
    }
    let mut declined = Taken::default();
    declined
        .declined
        .set(GATE_BODY, "too rough for it".to_string());
    let line = voltage_row(&report, &listed(&[], declined), "gate and channel");
    let taken: Vec<(&str, held_estimate::Taken)> = line
        .checked_by
        .estimates
        .iter()
        .map(|e| (e.estimate.as_str(), e.taken.as_known().unwrap()))
        .collect();
    assert_eq!(taken, [(GATE_BODY, held_estimate::Taken::DECLINED)]);
    assert_eq!(inconsistent(&line), Vec::<String>::new());
}

/// The hooks that a line read are held in what checked it of the families
/// whose words write them so alone: a line of the drops', which names its
/// typical state otherwise, passes (MR 10's review).
#[test]
fn the_hooks_are_held_of_the_families_that_write_them() {
    let report = SymmetryReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        symmetric: true,
        typical_state: "the DC state midway".into(),
        groups: vec![GroupParasitics {
            group: "M1/M2".into(),
            members: vec!["M1".into(), "M2".into()],
            level: "precise".into(),
            rules: vec![ParasiticRule {
                rule: "wiring_drop_match".into(),
                compared: 1,
                ..ParasiticRule::default()
            }],
            ..GroupParasitics::default()
        }],
        ..SymmetryReport::default()
    };
    let (_, drops) = crate::symmetry::symmetry_lines(&report, &Listed::default()).unwrap();
    assert_eq!(drops.checked_by.states, ["midway"]);
    assert_eq!(consistent(&table_of(&drops)), Vec::<String>::new());
    let mut voltages = voltage_row(&estimated_toy(), &Listed::default(), "gate and channel");
    voltages.by = voltages.by.replace("the DC state midway", "midway");
    assert!(
        consistent(&table_of(&voltages))
            .iter()
            .any(|p| p.ends_with("what checked it doesn't say its hooks")),
        "{:?}",
        consistent(&table_of(&voltages))
    );
}

/// The first item of `line`'s acceptance of its stated junctions.
fn stated_of(line: &mut Line) -> &mut AcceptedItem {
    line.sentences
        .iter_mut()
        .find_map(|s| match &mut s.of {
            Some(Says::Acceptance(a)) if a.statement == FORWARD_BIAS => Some(&mut a.items[0]),
            _ => None,
        })
        .unwrap()
}

/// A junction is named stated by its item's judged finding, as the row's
/// words name it: an item stated at a DC state whose activity's finding,
/// within its figure, is worse, isn't, though its stated finding's item is
/// its statement's (the probe's).
#[test]
fn a_stated_junction_is_its_judged_finding_s() {
    let mut report = toy();
    report.latchup_marked = true;
    let stated = Finding {
        item: "M2: forward V_SB".into(),
        device: "M2".into(),
        kind: "nmos".into(),
        quantity: "forward V_SB".into(),
        volts: 0.5,
        limit_v: 0.35,
        ratio: 0.5 / 0.35,
        over: true,
        beyond_v: 0.5,
        ..Finding::default()
    };
    report.terminals.push(stated.clone());
    report.transients.push(Finding {
        ratio: 2.0,
        over: false,
        time_s: Some(1e-9),
        ..stated
    });
    report.forward_biased.push(ForwardBiasStatement {
        item: "M2: forward V_SB".into(),
        why: "a pad's".into(),
        ..ForwardBiasStatement::default()
    });
    let line = voltage_row(&report, &Listed::default(), "junctions");
    assert!(
        !line.result.contains("marked and ringed"),
        "{}",
        line.result
    );
    assert_eq!(
        line.items
            .iter()
            .filter(|i| i.accepted_by == FORWARD_BIAS)
            .count(),
        1
    );
    assert_eq!(inconsistent(&line), Vec::<String>::new());
}

/// What accepts an item and why are its kind's: a node's entry accepts an
/// item of another name, said by name with its reason and bound; the entry
/// of its own name, by none; and an item that something accepts without a
/// reason is refused, as no source of one gives an empty reason.
#[test]
fn what_accepts_an_item_and_why() {
    let mut report = toy();
    report.transients.push(Finding {
        item: "M3: V_DS".into(),
        quantity: "V_DS".into(),
        volts: 2.1,
        limit_v: 1.95,
        ratio: 1.077,
        over: true,
        time_s: Some(1e-9),
        causes: vec![VoltageCause {
            node: "x".into(),
            beyond_v: 0.15,
            volts: 2.1,
            ..VoltageCause::default()
        }],
        ..Finding::default()
    });
    over(&mut report, &["M9: V_DS"]);
    let known = [
        "x: overshoot|1.09|kicked past the rail",
        "M9: V_DS|1.05|kicked",
    ];
    let line = voltage_row(
        &report,
        &listed(&known, Taken::default()),
        "gate and channel",
    );
    let of = |name: &str| line.items.iter().find(|i| i.item == name).unwrap();
    // Another item's entry, by its name, and its own.
    assert_eq!(
        (
            of("M3: V_DS").accepted.as_str(),
            of("M3: V_DS").accepted_by.as_str(),
            of("M3: V_DS").accepted_as.as_str(),
            of("M3: V_DS").at_most
        ),
        (
            "kicked past the rail",
            KNOWN_VIOLATION,
            "x: overshoot",
            Some(1.09)
        )
    );
    assert_eq!(
        (
            of("M9: V_DS").accepted.as_str(),
            of("M9: V_DS").accepted_by.as_str(),
            of("M9: V_DS").accepted_as.as_str(),
            of("M9: V_DS").at_most
        ),
        ("kicked", KNOWN_VIOLATION, "", Some(1.05))
    );
    assert_eq!(
        (
            of("M2: V_GS").accepted.as_str(),
            of("M2: V_GS").accepted_by.as_str(),
            of("M2: V_GS").at_most
        ),
        ("", "", None)
    );
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    let mut changed = line.clone();
    for item in &mut changed.items {
        if item.item == "M3: V_DS" {
            item.accepted.clear();
        }
    }
    assert!(
        inconsistent(&changed)
            .iter()
            .any(|p| p == "an item that `x: overshoot` accepts isn't of its reason and bound"),
        "{:?}",
        inconsistent(&changed)
    );
    // A reason where nothing accepts the item is of no kind.
    let mut changed = line.clone();
    for item in &mut changed.items {
        if item.item == "M2: V_GS" {
            item.accepted = "a reason".into();
        }
    }
    assert!(
        inconsistent(&changed)
            .iter()
            .any(|p| p == "an item's acceptance isn't of its kind"),
        "{:?}",
        inconsistent(&changed)
    );
}

/// An empty reason, which a report may carry though the listings and the
/// circuit's validation refuse it, renders as table.py renders it and is
/// consistent: an entry's, "Accepts `M9: V_DS` (at most 1.05):", its item
/// accepted with no reason and its bound; the block's own figure's, whose
/// sentence ends after its colon, "...in place of the DC figure:. No
/// activity" as `_join` joins it, its items accepted by it with no reason;
/// and a statement's, which states nothing, as `hold` marks its junction
/// with the empty reason, so that the junction is held, not stated (MR 10's
/// re-check).
#[test]
fn an_empty_reason_renders_as_table_py_renders_it() {
    let mut report = toy();
    over(&mut report, &["M9: V_DS"]);
    let line = voltage_row(
        &report,
        &listed(&["M9: V_DS|1.05|"], Taken::default()),
        "gate and channel",
    );
    assert!(
        line.result.contains("Accepts `M9: V_DS` (at most 1.05):"),
        "{}",
        line.result
    );
    let item = line.items.iter().find(|i| i.item == "M9: V_DS").unwrap();
    assert_eq!(
        (
            item.accepted.as_str(),
            item.accepted_by.as_str(),
            item.at_most
        ),
        ("", KNOWN_VIOLATION, Some(1.05))
    );
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    assert_eq!(consistent(&table_of(&line)), Vec::<String>::new());
    // The block's own figure with no reason.
    let figure = core_figure(1.1, 0.05, "");
    let transients = row(&rows(&kicked(0.02, false), &[], &figure), "transients").clone();
    assert!(
        transients.result.contains(
            "A `transient_figure` entry in its exceptions file gives it in place of the DC \
                 figure:. No activity"
        ),
        "{}",
        transients.result
    );
    assert!(
        transients
            .items
            .iter()
            .filter(|i| i.accepted_by == OWN_FIGURE)
            .all(|i| i.accepted.is_empty())
    );
    assert_eq!(inconsistent(&transients), Vec::<String>::new());
    assert_eq!(consistent(&table_of(&transients)), Vec::<String>::new());
    // A statement with no reason.
    let mut report = toy();
    report.latchup_marked = true;
    report.terminals.push(Finding {
        item: "M2: forward V_SB".into(),
        device: "M2".into(),
        kind: "nmos".into(),
        quantity: "forward V_SB".into(),
        volts: 0.5,
        limit_v: 0.35,
        ratio: 0.5 / 0.35,
        over: true,
        beyond_v: 0.5,
        ..Finding::default()
    });
    report.forward_biased.push(ForwardBiasStatement {
        item: "M2: forward V_SB".into(),
        ..ForwardBiasStatement::default()
    });
    let line = voltage_row(&report, &Listed::default(), "junctions");
    assert!(
        !line.result.contains("stated forward-biased"),
        "{}",
        line.result
    );
    let item = line
        .items
        .iter()
        .find(|i| i.item == "M2: forward V_SB")
        .unwrap();
    assert_eq!(
        (item.accepted.as_str(), item.accepted_by.as_str(), item.over),
        ("", "", false)
    );
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    assert_eq!(consistent(&table_of(&line)), Vec::<String>::new());
}

/// A bound is an entry's of the row's listing: an item that nothing
/// accepts, given a bound with the words left as they are, fails (MR 10's
/// second re-check); and an item that an entry marks, which the row
/// doesn't list, as the split lists the entry on the rows of the findings
/// that it covers over their figures alone, is accepted by nothing on its
/// row: an item within its figure at a DC state and over the block's own
/// figure for its class's transients, on Transients (MR 11's review).
#[test]
fn a_bound_is_an_entry_s_of_the_row() {
    let line = voltage_row(&toy(), &Listed::default(), "gate and channel");
    assert_eq!(inconsistent(&line), Vec::<String>::new());
    let mut orphan = line.clone();
    for item in &mut orphan.items {
        if item.item == "M2: V_GS" {
            item.at_most = Some(1.05);
        }
    }
    assert_eq!(
        inconsistent(&orphan),
        ["an item's acceptance isn't of its kind"]
    );
    let mut orphan = line.clone();
    for item in &mut orphan.items {
        if item.item == "M2: V_GS" {
            item.accepted_by = KNOWN_VIOLATION.into();
            item.accepted_as = "x: overshoot".into();
            item.accepted = "kicked".into();
            item.at_most = Some(1.05);
        }
    }
    assert_eq!(
        inconsistent(&orphan),
        ["an item's bound is no entry's of the row, `M2: V_GS`'s"]
    );
    // An entry that the row doesn't list accepts nothing on it.
    let mut report = kicked(0.08, false);
    report.terminals.push(Finding {
        item: "M4: V_DS".into(),
        device: "M4".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        quantity: "V_DS".into(),
        volts: 0.9,
        limit_v: 1.95,
        ratio: 0.9 / 1.95,
        sources: vec!["SkyWater's ranges".into()],
        ..Finding::default()
    });
    let listed = listed_with(
        &["M4: V_DS|1.03|longer"],
        Taken::default(),
        &core_figure(1.1, 0.05, "brief"),
    );
    // The test marks both of the item's findings, the one within its
    // figure too.
    let held = judged(&report, &listed);
    let marked: Vec<(&str, bool)> = held
        .terminals
        .iter()
        .chain(&held.transients)
        .filter(|f| f.item == "M4: V_DS")
        .map(|f| (f.known_by.as_str(), f.over))
        .collect();
    assert_eq!(marked, [("M4: V_DS", false), ("M4: V_DS", true)]);
    let found = split(&report, &listed);
    let item_of = |part: &str| -> (String, String, Option<f64>) {
        let line = found.iter().find(|line| line.part == part).unwrap();
        assert_eq!(inconsistent(line), Vec::<String>::new(), "{part}");
        assert_eq!(consistent(&table_of(line)), Vec::<String>::new(), "{part}");
        let item = line.items.iter().find(|i| i.item == "M4: V_DS").unwrap();
        (
            item.accepted.clone(),
            item.accepted_by.clone(),
            item.at_most,
        )
    };
    assert_eq!(
        item_of("gate and channel"),
        (String::new(), String::new(), None)
    );
    assert_eq!(
        item_of("transients"),
        (
            "longer".to_string(),
            KNOWN_VIOLATION.to_string(),
            Some(1.03)
        )
    );
}

// table_test.py's cases of the split (MR 11), and the inventory's walk.

/// The toy block's block, of gf180mcuD's estimate of a junction's forward
/// bias too.
fn forward_block() -> Block {
    let mut found = block();
    found.estimates.push(Estimate {
        name: "estimated_forward_bias".into(),
        pdks: vec!["gf180mcuD".into()],
        answers: "voltages".into(),
        unit: "V".into(),
    });
    found
}

/// A package of `modules`, each its name, the instances' modules that it
/// places and the kinds of its devices, the first the top.
fn package(modules: &[(&str, &[&str], &[&str])]) -> Package {
    let device = |kind: &str| circuit_rust_proto::ledare::Device {
        name: kind.into(),
        kind: Some(match kind {
            "mosfet" => device::Kind::Mosfet(Box::default()),
            "pdk_resistor" => device::Kind::PdkResistor(Box::default()),
            "pdk_capacitor" => device::Kind::PdkCapacitor(Box::default()),
            "pdk_diode" => device::Kind::PdkDiode(Box::default()),
            other => panic!("{other}"),
        }),
        ..Default::default()
    };
    Package {
        top: modules[0].0.into(),
        modules: modules
            .iter()
            .map(|(name, places, devices)| Module {
                name: name.to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: places
                        .iter()
                        .enumerate()
                        .map(|(at, placed)| circuit_rust_proto::ledare::Instance {
                            name: format!("X{at}"),
                            module: placed.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    devices: devices.iter().map(|kind| device(kind)).collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// table_test.py's "an estimate error fails only its voltage row": the
/// block's own figure of |V_GB| at the estimate's own figure fails the gate
/// row alone.
#[test]
fn an_estimate_error_fails_only_its_voltage_row() {
    let taken = overridden("the block's claim", 1.95);
    let found = listed_rows(&estimated_toy(), &listed(&[], taken));
    let gate = row(&found, "gate and channel");
    assert_eq!(gate.rating, Rating::NOT_OK);
    assert!(gate.result.contains("own figure"), "{}", gate.result);
    for line in &found {
        if line.part != "gate and channel" {
            assert_eq!(line.rating, Rating::OK, "{}", line.check);
            assert!(!line.result.contains("Fails:"), "{}", line.result);
        }
    }
}

/// table_test.py's "an estimate error shared by quantities appears once on
/// its row": both forward biases of one class, held to the estimate's own
/// figure, fail Junctions once.
#[test]
fn an_estimate_error_shared_by_quantities_appears_once_on_its_row() {
    let mut report = Report {
        pdk: "gf180mcuD".into(),
        device_count: 1,
        declared: vec!["the DC state midway".into()],
        states: vec!["midway".into()],
        estimated: vec![EstimatedFigure {
            hazard: "voltages".into(),
            figure: "core: nmos".into(),
            field: "forward_bias".into(),
            estimate: "estimated_forward_bias".into(),
            firmness: "Ledare's rough estimate".into(),
            held: 2,
            ..EstimatedFigure::default()
        }],
        ..Report::default()
    };
    for quantity in ["forward V_SB", "forward V_DB"] {
        report.terminals.push(Finding {
            item: format!("M1: {quantity}"),
            kind: "nmos".into(),
            device_class: "core".into(),
            quantity: quantity.into(),
            limit_v: 0.3,
            estimate: "estimated_forward_bias".into(),
            ..Finding::default()
        });
    }
    let mut taken = Taken::default();
    taken
        .overridden
        .set("estimated_forward_bias", "the block's claim".to_string());
    let mut own = Dict::new();
    own.set("core: nmos", 0.3);
    taken.figures.set("estimated_forward_bias", own);
    let line = voltages_lines(&report, &forward_block(), &listed(&[], taken), None)
        .unwrap()
        .into_iter()
        .find(|line| line.part == "junctions")
        .unwrap();
    assert_eq!(line.rating, Rating::NOT_OK);
    assert_eq!(
        line.result,
        "Fails: the target gives estimated_forward_bias's own figure of 'core: nmos', 0.3 V, on \
         gf180mcuD: a block overrides an estimate with a figure of its own, or takes it"
    );
    // The refused figure holds nothing: the row is checked by the estimate,
    // as its failure says, not by the block's own figure.
    assert!(
        line.by.contains("by the PDK package's rough estimate"),
        "{}",
        line.by
    );
    assert!(!line.by.contains("the block's own figure"), "{}", line.by);
    // A figure of the block's own that holds the row's items is said so.
    let mut taken = Taken::default();
    taken
        .overridden
        .set("estimated_forward_bias", "the block's claim".to_string());
    let mut own = Dict::new();
    own.set("core: nmos", 0.35);
    taken.figures.set("estimated_forward_bias", own);
    let line = voltages_lines(&report, &forward_block(), &listed(&[], taken), None)
        .unwrap()
        .into_iter()
        .find(|line| line.part == "junctions")
        .unwrap();
    assert!(
        line.by.contains("by the block's own figure, in place of"),
        "{}",
        line.by
    );
}

/// A row of two figures of one estimate, of which the block gives its own
/// for one and the estimate's own, refused, for the other: the first is the
/// block's, in the row's words and in its structured estimates, and the
/// second the estimate's in both.
#[test]
fn a_row_of_an_applied_and_a_refused_own_figure_says_each_apart() {
    let name = "estimated_forward_bias";
    let mut report = Report {
        pdk: "gf180mcuD".into(),
        device_count: 2,
        declared: vec!["the DC state midway".into()],
        states: vec!["midway".into()],
        ..Report::default()
    };
    for (device, kind) in [("MN", "nmos"), ("MP", "pmos")] {
        report.terminals.push(Finding {
            device: device.into(),
            item: format!("{device}: forward V_DB"),
            kind: kind.into(),
            device_class: "core".into(),
            quantity: "forward V_DB".into(),
            estimate: name.into(),
            limit_v: 0.3,
            volts: 0.32,
            beyond_v: 0.32,
            ratio: 0.32 / 0.3,
            over: true,
            ..Finding::default()
        });
        report.estimated.push(EstimatedFigure {
            hazard: "voltages".into(),
            figure: format!("core: {kind}"),
            field: "forward_bias".into(),
            estimate: name.into(),
            firmness: "Ledare's rough estimate".into(),
            held: 1,
            ..EstimatedFigure::default()
        });
    }
    let mut taken = Taken::default();
    taken.overridden.set(name, "the block's claim".to_string());
    let mut own = Dict::new();
    own.set("core: nmos", 0.35);
    own.set("core: pmos", 0.3);
    taken.figures.set(name, own);
    let line = voltages_lines(&report, &forward_block(), &listed(&[], taken), None)
        .unwrap()
        .into_iter()
        .find(|line| line.part == "junctions")
        .unwrap();
    assert!(
        line.result
            .contains("gives estimated_forward_bias's own figure of 'core: pmos', 0.3 V"),
        "{}",
        line.result
    );
    assert!(
        line.by
            .contains("`core: nmos` by the block's own figure, in place of"),
        "{}",
        line.by
    );
    assert!(
        line.by
            .contains("`core: pmos` by the PDK package's rough estimate"),
        "{}",
        line.by
    );
    let names =
        |figures: &[Figure]| -> Vec<String> { figures.iter().map(|f| f.name.clone()).collect() };
    let structured: Vec<(bool, Vec<String>, Vec<String>)> = line
        .checked_by
        .estimates
        .iter()
        .map(|e| {
            (
                e.taken == held_estimate::Taken::OVERRIDDEN,
                names(&e.ledares),
                names(&e.blocks),
            )
        })
        .collect();
    assert_eq!(
        structured,
        [
            (false, vec!["core: pmos".to_string()], Vec::new()),
            (
                true,
                vec!["core: nmos".to_string()],
                vec!["core: nmos".to_string()]
            ),
        ]
    );
    assert_eq!(inconsistent(&line), Vec::<String>::new());
}

/// table_test.py's "a whole voltage error fails every applicable row": of
/// the circuit's inventory, a MOSFET's three rows and a capacitor's.
#[test]
fn a_whole_voltage_error_fails_every_applicable_row() {
    let mut report = toy();
    report.error = "the simulation pool failed".into();
    report.supplies.clear();
    report.terminals.clear();
    report.transients.clear();
    let circuit = package(&[("toy", &[], &["mosfet", "pdk_capacitor"])]);
    let found: Vec<Line> = voltages_lines(
        &report,
        &block(),
        &listed(&[], Taken::default()),
        Some(&circuit),
    )
    .unwrap()
    .into_iter()
    .filter(|line| line.rating.as_known() != Some(UNLISTED))
    .collect();
    assert_eq!(found.len(), 4);
    for line in &found {
        assert_eq!(line.rating, Rating::NOT_OK);
        assert_eq!(line.result, "Fails: the simulation pool failed");
    }
}

/// table_test.py's "unheld estimate error keeps its scope without
/// measurements": a decline of an estimate that held nothing fails the
/// quantity's row alone, which its metadata names, the others Unchecked.
#[test]
fn unheld_estimate_error_keeps_its_scope_without_measurements() {
    let mut report = estimated_toy();
    report.supplies.clear();
    report.terminals.clear();
    report.declared.clear();
    report.unchecked = "no hooks".into();
    for estimate in &mut report.estimated {
        estimate.held = 0;
    }
    let mut taken = Taken::default();
    taken.declined.set(GATE_BODY, "declined".to_string());
    let mut opted = listed(&[], taken);
    opted.listed_unchecked.set("voltages", "no hooks".into());
    let found = split(&report, &opted);
    assert_eq!(row(&found, "gate and channel").rating, Rating::NOT_OK);
    assert_eq!(row(&found, "supply").rating, Rating::UNCHECKED);
    assert_eq!(row(&found, "junctions").rating, Rating::UNCHECKED);
}

/// table_test.py's "a stale accepted item beside an opt-out fails its row
/// only".
#[test]
fn a_stale_accepted_item_beside_an_opt_out_fails_its_row_only() {
    let mut report = toy();
    report.supplies.clear();
    report.terminals.clear();
    report.declared.clear();
    report.unchecked = "no hooks".into();
    let mut opted = listed(&["M1: V_GB|1.1|not measured"], Taken::default());
    opted.listed_unchecked.set("voltages", "no hooks".into());
    let found = split(&report, &opted);
    let gate = row(&found, "gate and channel");
    assert_eq!(gate.rating, Rating::NOT_OK);
    assert!(
        gate.result.contains("which the check doesn't measure"),
        "{}",
        gate.result
    );
    assert_eq!(row(&found, "supply").rating, Rating::UNCHECKED);
    assert_eq!(row(&found, "junctions").rating, Rating::UNCHECKED);
}

/// The toy block's report with an activity's items over their figures, of
/// a node, on three rows (`voltage_rows_isolate_findings_and_accepted_nodes`).
fn kicked_rows() -> Report {
    let mut report = toy();
    for (quantity, kind, limit) in [
        ("V_DS", "nmos", 1.95),
        ("reverse V_DB", "nmos", 1.95),
        ("V_AB", "capacitor", 5.0),
    ] {
        report.transients.push(Finding {
            item: format!("D: {quantity}"),
            quantity: quantity.into(),
            kind: kind.into(),
            volts: limit * 1.02,
            limit_v: limit,
            ratio: 1.02,
            over: true,
            causes: vec![VoltageCause {
                node: "kicked".into(),
                beyond_v: 0.1,
                volts: 2.0,
                ..VoltageCause::default()
            }],
            ..Finding::default()
        });
    }
    report
}

/// table_test.py's "voltage rows isolate findings and accepted nodes": a
/// node's entry is on each row that its causes' items are, not on Supply,
/// and its removal fails only those.
#[test]
fn voltage_rows_isolate_findings_and_accepted_nodes() {
    let report = kicked_rows();
    let known = ["kicked: overshoot|1.05|the switched node"];
    let found = listed_rows(&report, &listed(&known, Taken::default()));
    let supply = row(&found, "supply");
    assert_eq!(supply.rating, Rating::OK);
    assert!(!supply.result.contains("Accepts"), "{}", supply.result);
    for part in ["gate and channel", "junctions", "passives"] {
        let line = row(&found, part);
        assert_eq!(line.rating, Rating::NOT_OK, "{part}");
        assert!(
            line.result.contains("Accepts `kicked: overshoot`"),
            "{part}: {}",
            line.result
        );
    }
    assert!(!row(&found, "gate and channel").by.contains("V_AB"));
    assert!(found.iter().all(|line| line.part != "transients"));
    // The whole row, of the gate: its node's item, accepted by its cause's
    // entry, with the entry's reason and bound.
    let gate = row(&found, "gate and channel");
    let kicked = gate.items.iter().find(|i| i.item == "D: V_DS").unwrap();
    assert_eq!(
        (
            kicked.accepted.as_str(),
            kicked.accepted_by.as_str(),
            kicked.accepted_as.as_str(),
            kicked.at_most
        ),
        (
            "the switched node",
            KNOWN_VIOLATION,
            "kicked: overshoot",
            Some(1.05)
        )
    );
    assert_eq!(inconsistent(gate), Vec::<String>::new());
    // Removing the acceptance fails only rows that hold its quantities.
    let failing = listed_rows(&report, &listed(&[], Taken::default()));
    assert_eq!(row(&failing, "supply").rating, Rating::OK);
    for part in ["gate and channel", "junctions", "passives"] {
        assert!(row(&failing, part).result.starts_with("Fails: "), "{part}");
    }
}

/// table_test.py's "empty voltage rows are absent".
#[test]
fn empty_voltage_rows_are_absent() {
    let found = listed_rows(&toy(), &Listed::default());
    assert!(
        found
            .iter()
            .all(|line| line.part != "passives" && line.part != "transients")
    );
    let mut none = toy();
    none.supplies.clear();
    none.terminals.clear();
    none.device_count = 0;
    assert_eq!(listed_rows(&none, &Listed::default()), Vec::<Line>::new());
}

/// table_test.py's "voltage opt-out uses the circuit inventory": a
/// capacitor placed a level down makes Supply and Passives apply, and a
/// transistor beside it the terminal rows too, each Unchecked for the
/// block's reason.
#[test]
fn voltage_opt_out_uses_the_circuit_inventory() {
    let report = Report {
        cell: "parent".into(),
        device_count: 1,
        unchecked: "no spec".into(),
        ..Report::default()
    };
    let mut opted = Listed::default();
    opted.listed_unchecked.set("voltages", "no spec yet".into());
    let rows_of = |circuit: &Package| -> Vec<Line> {
        voltages_lines(&report, &block(), &opted, Some(circuit))
            .unwrap()
            .into_iter()
            .filter(|line| line.rating.as_known() != Some(UNLISTED))
            .collect()
    };
    let found = rows_of(&package(&[
        ("parent", &["child"], &[]),
        ("child", &[], &["pdk_capacitor"]),
    ]));
    let checks: Vec<&str> = found.iter().map(|line| line.check.as_str()).collect();
    assert_eq!(checks, ["Voltages: supply", "Voltages: passives"]);
    for line in &found {
        assert_eq!(line.rating, Rating::UNCHECKED);
        assert!(
            line.result
                .contains("as its exceptions file lists: no spec yet"),
            "{}",
            line.result
        );
    }
    let found = rows_of(&package(&[
        ("parent", &["child"], &[]),
        ("child", &[], &["pdk_capacitor", "mosfet"]),
    ]));
    assert_eq!(found.len(), 4);
    assert!(found.iter().all(|line| line.rating == Rating::UNCHECKED));
}

/// table_test.py's "voltage rendering does not mutate its report": the
/// split holds a copy, so that the rows of one report are alike each time.
#[test]
fn voltage_rendering_does_not_mutate_its_report() {
    let report = estimated_toy();
    let before = report.clone();
    let listed = listed(&[], overridden("the block's figure", 2.0));
    let first = voltages_lines(&report, &block(), &listed, None).unwrap();
    assert_eq!(
        first,
        voltages_lines(&report, &block(), &listed, None).unwrap()
    );
    assert_eq!(report, before);
}

/// table_test.py's "a check with nothing that it holds", of the voltages:
/// a block without a device has no row, whether or not its exceptions file
/// names the check in `unchecked`.
#[test]
fn a_check_with_nothing_that_it_holds() {
    let report = Report {
        cell: "toy".into(),
        pdk: SKY130A.into(),
        source: "a source".into(),
        ..Report::default()
    };
    for why in ["", "capacitors only"] {
        let mut opted = Listed::default();
        if !why.is_empty() {
            opted.listed_unchecked.set("voltages", why.into());
        }
        assert_eq!(listed_rows(&report, &opted), Vec::<Line>::new(), "{why}");
    }
}

/// The circuit's inventory walk: each module's devices at every level, a
/// module missing refused as table.py's KeyError, a module that places
/// itself as its RecursionError, and a walk past `LEVELS` too, deepest
/// where a module walked once shallowly is met again further down: `top`
/// placing `m0` … `m1099`, each `m_i` placing `m_(i-1)`, which table.py
/// walks to its recursion's limit (MR 9's review), refused here.
#[test]
fn the_circuit_s_inventory() {
    let found = voltage_inventory(&package(&[
        ("top", &["a", "b"], &[]),
        ("a", &[], &["pdk_resistor"]),
        ("b", &["a"], &["pdk_diode"]),
    ]))
    .unwrap();
    assert_eq!(
        found.into_iter().collect::<Vec<_>>(),
        ["junctions", "passives", "supply"]
    );
    assert_eq!(
        voltage_inventory(&package(&[("top", &["gone"], &["mosfet"])])),
        Err("'gone'".into())
    );
    assert_eq!(
        voltage_inventory(&package(&[("top", &["top"], &[])])),
        Err("maximum recursion depth exceeded".into())
    );
    // A chain of `LEVELS` modules, the top among them, is walked; one more
    // level is refused.
    let chain = |levels: usize| -> Package {
        let names: Vec<String> = (0..levels).map(|at| format!("m{at}")).collect();
        let mut modules: Vec<(String, Vec<String>)> = Vec::new();
        for (at, name) in names.iter().enumerate() {
            let placed = names.get(at + 1).cloned().into_iter().collect();
            modules.push((name.clone(), placed));
        }
        let shapes: Vec<(&str, Vec<&str>)> = modules
            .iter()
            .map(|(name, placed)| (name.as_str(), placed.iter().map(String::as_str).collect()))
            .collect();
        let shapes: Vec<(&str, &[&str], &[&str])> = shapes
            .iter()
            .map(|(name, placed)| (*name, placed.as_slice(), &["mosfet"][..]))
            .collect();
        package(&shapes)
    };
    assert!(voltage_inventory(&chain(LEVELS)).is_ok());
    assert_eq!(
        voltage_inventory(&chain(LEVELS + 1)),
        Err("maximum recursion depth exceeded".into())
    );
    // Each module primed shallowly, then met again deeper.
    let names: Vec<String> = (0..1100).map(|at| format!("m{at}")).collect();
    let mut modules: Vec<(String, Vec<String>)> = vec![("top".into(), names.clone())];
    for at in 0..names.len() {
        let placed = if at == 0 {
            Vec::new()
        } else {
            vec![names[at - 1].clone()]
        };
        modules.push((names[at].clone(), placed));
    }
    let shapes: Vec<(&str, Vec<&str>)> = modules
        .iter()
        .map(|(name, placed)| (name.as_str(), placed.iter().map(String::as_str).collect()))
        .collect();
    let shapes: Vec<(&str, &[&str], &[&str])> = shapes
        .iter()
        .map(|(name, placed)| (*name, placed.as_slice(), &["mosfet"][..]))
        .collect();
    assert_eq!(
        voltage_inventory(&package(&shapes)),
        Err("maximum recursion depth exceeded".into())
    );
    // A subtree walked at once below `LEVELS` but met where its height
    // takes it past: `x`, 250 levels, at the top's first level, then at
    // the end of a chain of 60.
    let mut modules: Vec<(String, Vec<String>)> =
        vec![("top".into(), vec!["x0".into(), "c0".into()])];
    for at in 0..250 {
        let placed = if at + 1 < 250 {
            vec![format!("x{}", at + 1)]
        } else {
            Vec::new()
        };
        modules.push((format!("x{at}"), placed));
    }
    for at in 0..60 {
        let placed = if at + 1 < 60 {
            vec![format!("c{}", at + 1)]
        } else {
            vec!["x0".into()]
        };
        modules.push((format!("c{at}"), placed));
    }
    let shapes: Vec<(&str, Vec<&str>)> = modules
        .iter()
        .map(|(name, placed)| (name.as_str(), placed.iter().map(String::as_str).collect()))
        .collect();
    let shapes: Vec<(&str, &[&str], &[&str])> = shapes
        .iter()
        .map(|(name, placed)| (*name, placed.as_slice(), &[][..]))
        .collect();
    assert_eq!(
        voltage_inventory(&package(&shapes)),
        Err("maximum recursion depth exceeded".into())
    );
}

/// A module met again lower down than where it was walked, past `LEVELS`,
/// before a missing module (MR 11's review): table.py walks it again within
/// its recursion's limit and raises the missing one's KeyError, where the
/// crate refuses the walk past `LEVELS`; placed the other way, both raise
/// the KeyError. `top` places `x0`, then `c0`; `x0` … `x249` and `c0` …
/// `c59` are chains, and `c59` places `x0` and `gone`.
#[test]
fn a_module_met_again_past_the_limit_before_a_missing_one() {
    let circuit = |last: [&str; 2]| -> Result<BTreeSet<&'static str>, String> {
        let mut modules: Vec<(String, Vec<String>)> =
            vec![("top".into(), vec!["x0".into(), "c0".into()])];
        for at in 0..250 {
            let placed = if at < 249 {
                vec![format!("x{}", at + 1)]
            } else {
                Vec::new()
            };
            modules.push((format!("x{at}"), placed));
        }
        for at in 0..60 {
            let placed = if at < 59 {
                vec![format!("c{}", at + 1)]
            } else {
                last.iter().map(|m| m.to_string()).collect()
            };
            modules.push((format!("c{at}"), placed));
        }
        let shapes: Vec<(&str, Vec<&str>)> = modules
            .iter()
            .map(|(name, placed)| (name.as_str(), placed.iter().map(String::as_str).collect()))
            .collect();
        let shapes: Vec<(&str, &[&str], &[&str])> = shapes
            .iter()
            .map(|(name, placed)| (*name, placed.as_slice(), &["mosfet"][..]))
            .collect();
        voltage_inventory(&package(&shapes))
    };
    assert_eq!(
        circuit(["x0", "gone"]),
        Err("maximum recursion depth exceeded".into())
    );
    assert_eq!(circuit(["gone", "x0"]), Err("'gone'".into()));
}

/// The split's own refusal of a forward bias of a device of neither
/// polarity, its KeyError of the kind (`voltages_reading.cause`), where the
/// report's error leaves `known_issues` out and an item over its figure is
/// routed by the nodes that cover it.
#[test]
fn the_split_refuses_a_forward_bias_of_neither_polarity() {
    let mut report = toy();
    report.error = "the simulator stopped".into();
    report.terminals.push(Finding {
        item: "D1: forward V_AC".into(),
        device: "D1".into(),
        kind: "diode".into(),
        quantity: "forward V_AC".into(),
        volts: 0.5,
        limit_v: 0.35,
        ratio: 0.5 / 0.35,
        over: true,
        causes: vec![VoltageCause {
            node: "n1".into(),
            beyond_v: 0.15,
            volts: 0.5,
            ..VoltageCause::default()
        }],
        ..Finding::default()
    });
    assert_eq!(
        voltages_lines(&report, &block(), &Listed::default(), None),
        Err("'diode'".into())
    );
}

/// An estimate's issue of no row: the block declines an estimate that
/// neither a finding nor the report's estimated figures name, which
/// table.py refuses, "voltage report has no scope for <estimate>".
#[test]
fn an_estimate_s_issue_of_no_row_is_refused() {
    let mut declined = Taken::default();
    declined
        .declined
        .set(GATE_BODY, "too rough for it".to_string());
    assert_eq!(
        voltages_lines(&toy(), &block(), &listed(&[], declined), None),
        Err(format!("voltage report has no scope for {GATE_BODY}"))
    );
}

/// Ledare's figure of an estimate that two findings of one key give is the
/// last's, as table.py's dict keeps it: the block's own figure in place of
/// it says the last finding's figure, in either order.
#[test]
fn a_repeated_estimated_key_keeps_its_last_figure() {
    for (first, last) in [(1.95, 1.9), (1.9, 1.95)] {
        let mut report = estimated_toy();
        report.terminals[1].limit_v = first;
        report.terminals[1].ratio = 1.4 / first;
        let mut again = report.terminals[1].clone();
        again.item = "M2: V_GB".into();
        again.limit_v = last;
        again.ratio = 1.4 / last;
        report.terminals.push(again);
        let taken = overridden("measured on silicon", 2.0);
        let line = voltage_row(&report, &listed(&[], taken), "gate and channel");
        let ledares: Vec<f64> = line.checked_by.estimates[0]
            .ledares
            .iter()
            .map(|f| f.value)
            .collect();
        assert_eq!(ledares, [last]);
        let words =
            format!("in place of the PDK package's rough estimate, {last} V for core: nmos");
        assert!(line.result.contains(&words), "{}", line.result);
    }
}

/// Every rule of the items' contract that a voltage row meets, on edge
/// inputs (the re-check of C1's fixes): a node's entry and an item's own at
/// bounds of NaN, -0, 0, infinity and 1.5, of an empty reason; an item
/// whose name begins another's; and a finding repeated. Each composed row
/// passes the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    let bounded = std::cell::Cell::new(0);
    for bound in ["nan", "-0", "0", "inf", "-inf", "1", "1.5"] {
        let mut report = toy();
        let kicked = |item: &str| Finding {
            item: item.into(),
            quantity: "V_DS".into(),
            volts: 2.1,
            limit_v: 1.95,
            ratio: 1.077,
            over: true,
            time_s: Some(1e-9),
            causes: vec![VoltageCause {
                node: "x".into(),
                beyond_v: 0.15,
                volts: 2.1,
                ..VoltageCause::default()
            }],
            ..Finding::default()
        };
        report.transients.push(kicked("M3: V_DS"));
        report.transients.push(kicked("M3: V_DS"));
        report.transients.push(kicked("M33: V_DS"));
        over(&mut report, &["M9: V_DS"]);
        let known = [
            format!("x: overshoot|{bound}|"),
            format!("M9: V_DS|{bound}|kicked"),
        ];
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let line = voltage_row(
            &report,
            &listed(&known, Taken::default()),
            "gate and channel",
        );
        assert_eq!(
            crate::gate::consistent_line(&line),
            Vec::<String>::new(),
            "{bound}: {}",
            line.result
        );
        bounded.set(bounded.get() + crate::gate::bounds_are_held(&line));
    }
    assert!(bounded.get() > 0, "no bound held");
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): findings named so and of a name that begins with one, kicked by nodes named so; entries of them of such reasons.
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
            let mut report = toy();
            let kicked = |item: &str| Finding {
                item: item.into(),
                quantity: "V_DS".into(),
                volts: 2.1,
                limit_v: 1.95,
                ratio: 1.077,
                over: true,
                time_s: Some(1e-9),
                causes: vec![VoltageCause {
                    node: name.into(),
                    beyond_v: 0.15,
                    volts: 2.1,
                    ..VoltageCause::default()
                }],
                ..Finding::default()
            };
            report.transients.push(kicked(&format!("{name}: V_DS")));
            report.transients.push(kicked(&format!("{name}1: V_DS")));
            over(&mut report, &["X11: V_DS"]);
            for known in [
                vec![
                    format!("{name}: overshoot||{why}"),
                    format!("X11: V_DS||{name}"),
                ],
                vec![format!("X11: V_DS||{why}")],
            ] {
                let known: Vec<&str> = known.iter().map(String::as_str).collect();
                let line = voltage_row(
                    &report,
                    &listed(&known, Taken::default()),
                    "gate and channel",
                );
                holds(&line, &format!("{name:?} {why:?}"));
            }
        }
    }
}

/// A voltage row's "What checked it", whose rebuilt evidence the gate
/// holds it to begin with (`inconsistent`), and its hooks, of a source,
/// conditions and a state of any words, with Ledare's estimates and
/// without (the gate-words review's audit): each composed row passes the
/// whole gate.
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
        for mut report in [toy(), estimated_toy()] {
            report.source = w.clone();
            report.conditions = w.clone();
            report.states = vec![w.clone()];
            report.declared = vec![format!("the DC state {w}")];
            for line in split(&report, &listed(&[], Taken::default())) {
                assert_eq!(
                    crate::gate::consistent_line(&line),
                    Vec::<String>::new(),
                    "{w:?}: {}",
                    line.by
                );
            }
        }
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, a finding's sources, the conditions, a state and the estimates' text, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, estimate_fields, holds_of_every_field};
    type R = Report;
    let mut fields: Vec<Field<R>> = vec![
        (
            "a finding's sources",
            Box::new(|r: &mut R, w: &str| {
                for f in &mut r.terminals {
                    f.sources = vec![w.into()];
                }
            }),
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
    holds_of_every_field(&estimated_toy(), &fields, |report| {
        Ok(split(report, &listed(&[], Taken::default())))
    });
}

/// The gate-words review's line: a transient of a NaN ratio over its
/// figure, which its own entry accepts at 2, as table.py words it, through
/// the whole gate, which takes its `over` as its report's.
#[test]
fn a_transient_of_a_nan_ratio() {
    let mut report = toy();
    report.transients.push(Finding {
        item: "M3: V_DS".into(),
        device: "M3".into(),
        quantity: "V_DS".into(),
        volts: 2.1,
        limit_v: 1.95,
        ratio: f64::NAN,
        over: true,
        time_s: Some(1e-9),
        ..Finding::default()
    });
    let line = voltage_row(
        &report,
        &listed(&["M3: V_DS|2|w"], Taken::default()),
        "gate and channel",
    );
    assert!(
        line.result.contains("Accepts `M3: V_DS` (at most 2): w"),
        "{}",
        line.result
    );
    assert_eq!(
        crate::gate::consistent_line(&line),
        Vec::<String>::new(),
        "{}",
        line.result
    );
}

/// Every double of the voltage findings that the gate reads, each set
/// alone to NaN, -0, 0 and both infinities (`gate::SPECIAL`), of an item
/// that its own entry accepts, of one that a node's entry accepts by its
/// cause, of a junction that the block states forward-biased, and of
/// transients that the block's own figure holds: each row that the
/// composer makes passes the whole gate.
#[test]
fn the_rows_of_every_double() {
    use crate::gate::{Double, holds_of_every_double};
    type R = (Report, Listed);
    fn each(r: &mut R, set: impl Fn(&mut Finding)) {
        for finding in
            r.0.supplies
                .iter_mut()
                .chain(&mut r.0.terminals)
                .chain(&mut r.0.transients)
        {
            set(finding);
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
            "a finding's mark",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.at_most = v)),
        ),
        (
            "a finding's time",
            Box::new(|r: &mut R, v: f64| each(r, |f| f.time_s = Some(v))),
        ),
        (
            "a cause's volts",
            Box::new(|r: &mut R, v: f64| {
                each(r, |f| {
                    for c in &mut f.causes {
                        c.volts = v;
                        c.beyond_v = v;
                    }
                })
            }),
        ),
    ];
    let mut own = toy();
    over(&mut own, &["M9: V_DS"]);
    let mut node = toy();
    node.transients.push(Finding {
        item: "M3: V_DS".into(),
        quantity: "V_DS".into(),
        volts: 2.1,
        limit_v: 1.95,
        ratio: 1.077,
        over: true,
        time_s: Some(1e-9),
        causes: vec![VoltageCause {
            node: "x".into(),
            beyond_v: 0.15,
            volts: 2.1,
            ..VoltageCause::default()
        }],
        ..Finding::default()
    });
    let figure = core_figure(1.1, 0.05, "the models a little past them");
    let bases = [
        (own, listed(&["M9: V_DS|2|kicked"], Taken::default())),
        (node, listed(&["x: overshoot|2|"], Taken::default())),
        (
            kicked(0.02, true),
            listed_with(&["M5: forward V_DB|1.6|a"], Taken::default(), &figure),
        ),
    ];
    for base in &bases {
        let composed = holds_of_every_double(base, &fields, |(report, listed)| {
            Ok(listed_rows(report, listed))
        });
        assert!(composed.iter().all(|(_, n)| *n > 0), "{composed:?}");
    }
}

/// What a voltage row's words decide of its items' `over`, each judged
/// item's flipped both ways, the words left alone: on a row that its test
/// doesn't fail, an item over and accepted by nothing, which its test would
/// fail, and a rating that isn't what its rated items over their figures
/// and its stale statements say (`row_over`), are refused, of every row of
/// a passing report, of one whose shortfall an entry accepts, of rows of a
/// junction stated forward-biased and of transients that the block's own
/// figure holds. An item that the block's own figure for its class's
/// transients accepts is held not over by its acceptance's rule; one that a
/// statement of forward bias accepts, no word names over or not; and every
/// item of a row that fails passes either way, whose failure's words are
/// its test's, of items that no structure names.
#[test]
fn a_row_s_over_is_its_words() {
    let mut accepted = toy();
    over(&mut accepted, &["M9: V_DS"]);
    let mut failing = toy();
    over(&mut failing, &["M9: V_DS"]);
    let figure = core_figure(1.1, 0.05, "the models a little past them");
    let cases = [
        (
            "passing",
            listed_rows(&toy(), &listed(&[], Taken::default())),
        ),
        (
            "accepted",
            listed_rows(&accepted, &listed(&["M9: V_DS|2|kicked"], Taken::default())),
        ),
        (
            "failing",
            listed_rows(&failing, &listed(&[], Taken::default())),
        ),
        (
            "stated and own figure",
            rows(&kicked(0.02, true), &["M5: forward V_DB|1.6|a"], &figure),
        ),
    ];
    let mut refused = 0;
    for (case, found) in &cases {
        for line in found {
            assert_eq!(
                crate::gate::consistent_line(line),
                Vec::<String>::new(),
                "{case}"
            );
            let fails = line
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_))));
            let judged: Vec<String> = judged_items(&line.items)
                .iter()
                .map(|i| i.item.clone())
                .collect();
            for (at, item) in line.items.iter().enumerate() {
                if !judged.contains(&item.item)
                    || !std::ptr::eq(
                        judged_items(&line.items)
                            .into_iter()
                            .find(|i| i.item == item.item)
                            .expect("judged"),
                        item,
                    )
                {
                    continue;
                }
                let found =
                    crate::gate::consistent_changed(line, |l| l.items[at].over = !l.items[at].over);
                let decided =
                    !fails && item.accepted_by != FORWARD_BIAS && item.accepted_by != OWN_FIGURE;
                if decided {
                    assert!(
                        !found.is_empty(),
                        "{case} {} `{}` over {}",
                        line.part,
                        item.item,
                        item.over
                    );
                    refused += 1;
                } else if fails {
                    // A failing row's words are its test's, of items that no
                    // structure names.
                    assert!(
                        found.is_empty(),
                        "{case} {} `{}`: {found:?}",
                        line.part,
                        item.item
                    );
                }
            }
        }
    }
    assert!(refused > 5, "{refused}");
}
