// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tables read of a call's stored plots (tables.rs), of stages that
//! the runner's `stages_testing` writes as a PDK's programs would: a
//! window's rows, held to a plot whether its query has columns or not, a
//! window of another axis and one outside what was stored refused alike,
//! and a plot's table of the query's columns.

use std::collections::{BTreeMap, HashMap};

use buffa::MessageField;
use circuit_rust_proto::ledare::{Module, Netlist, Package, module};
use spec_fixtures::conditions::Condition;
use spec_runner::compile;
use stages_testing::{Plot, Pool, Session, ac, simulation, simulations, tran};
use waveforms_read::Waveforms;

use super::{Files, Reading, rows_of, unbuilt};
use crate::calls::Call;
use crate::pool::Stored;
use crate::terms::{Axis, Term, Window};

#[test]
fn a_range_of_rows_is_taken_across_a_series_batches() {
    let batches: [&[f64]; 3] = [&[0.0, 1.0, 2.0], &[3.0, 4.0], &[5.0, 6.0, 7.0]];
    assert_eq!(rows_of(batches.into_iter(), (2, 6)), [2.0, 3.0, 4.0, 5.0]);
    assert_eq!(rows_of(batches.into_iter(), (0, 8)).len(), 8);
    assert_eq!(rows_of(batches.into_iter(), (3, 5)), [3.0, 4.0]);
    assert!(rows_of(batches.into_iter(), (4, 4)).is_empty());
}

/// A directory of the test's own.
fn scratch(name: &str) -> std::path::PathBuf {
    let base: std::path::PathBuf =
        std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
    let path = base.join(format!("tables_tests-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

/// A testbench of one net, `out`, which the stages bind.
fn fixture() -> compile::Fixture {
    compile::Fixture {
        testbench: MessageField::some(Package {
            top: "bench".to_string(),
            modules: vec![Module {
                name: "bench".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["out".to_string()],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The stored plots of one call, `t/0/m/0`: a transient of 0 to 4 ns at
/// each nanosecond, and where `with_ac` an AC analysis of 1 to 1000 Hz,
/// its `out` the time's or the frequency's tenth.
fn stored(name: &str, with_ac: bool) -> (Stored, std::path::PathBuf) {
    let times = [0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let outs: Vec<f64> = times.iter().map(|time| time / 10.0).collect();
    let frequencies = [(1.0, 0.0), (10.0, 0.0), (100.0, 0.0), (1000.0, 0.0)];
    let gains: Vec<(f64, f64)> = frequencies.iter().map(|(f, _)| (f / 10.0, 1.0)).collect();
    let root = scratch(name);
    let mut pool = Pool::new(&root);
    let (analyses, plots) = if with_ac {
        (
            vec![tran(), ac()],
            vec![
                Plot::real("tran", &[("time", &times), ("v(out)", &outs)]),
                Plot::complex("ac", &[("frequency", &frequencies), ("v(out)", &gains)]),
            ],
        )
    } else {
        (
            vec![tran()],
            vec![Plot::real("tran", &[("time", &times), ("v(out)", &outs)])],
        )
    };
    pool.stage(
        simulations(&[("t/0/m/0", fixture(), simulation(&analyses, &[]))]),
        vec![Session::of(plots)],
    );
    (
        Stored {
            invocations: BTreeMap::new(),
            stages: pool.stages(),
            extracted: BTreeMap::new(),
        },
        root,
    )
}

fn call() -> Call {
    Call {
        id: "t/0/m/0".to_string(),
        test: "t".to_string(),
        index: 0,
        measure: "m".to_string(),
        sample: 0,
        written: Condition::default(),
        simulated: Condition::default(),
        seed: None,
    }
}

fn seconds(start: f64, stop: f64) -> Option<Window> {
    Some(Window {
        start,
        stop,
        axis: Axis::Time,
    })
}

/// A row of `plots.arrow`, as a test reads it: its role, its rows and its
/// file.
type Row = (&'static str, usize, Option<String>);

/// The rows of `plots.arrow` of the call's simulation, `(role, rows, file)`,
/// of `columns` within `window`, of a call that also runs an AC analysis
/// where `with_ac`; or why the tables refuse it.
fn read(
    name: &str,
    with_ac: bool,
    columns: &[Term],
    window: Option<Window>,
) -> Result<Vec<Row>, String> {
    let (stored, root) = stored(name, with_ac);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let reading = Reading {
        call: &call,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns,
        window,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
    };
    let rows = reading.plots(&stored, &mut files, &mut HashMap::new(), "q")?;
    Ok(rows
        .into_iter()
        .map(|row| (row.role, row.rows, row.file))
        .collect())
}

fn term(name: &str) -> Term {
    Term {
        word: "v",
        name: name.to_string(),
    }
}

#[test]
fn a_window_keeps_the_rows_around_it_of_a_transient() {
    // From the last at or before 1.5 ns to the first at or after 2.5 ns.
    let found = read("rows", false, &[term("out")], seconds(1.5e-9, 2.5e-9)).unwrap();
    assert_eq!(found, [("tran", 3, Some("plots/0.arrow".to_string()))]);
    // The AC analysis's frequency isn't a window in s.
    let refused = read("axis", true, &[term("out")], seconds(0.0, 1e-9)).unwrap_err();
    assert!(
        refused.contains(
            "its window is in s, and call t/0/m/0's simulation 0 of stage 0 has a ac plot"
        ),
        "{refused}"
    );
}

#[test]
fn a_query_without_columns_is_held_to_its_window_as_one_with_them() {
    // Outside what the transient stored, with or without columns.
    for columns in [vec![], vec![term("out")]] {
        let refused = read("outside", false, &columns, seconds(1e-6, 2e-6)).unwrap_err();
        assert!(
            refused.contains("lies outside what call t/0/m/0's simulation 0 of stage 0's tran plot stored, 0.0 s to 4e-09 s"),
            "{refused}"
        );
    }
    // A window in Hz over the transient, without columns.
    let hertz = Some(Window {
        start: 1.0,
        stop: 2.0,
        axis: Axis::Frequency,
    });
    let refused = read("hertz", false, &[], hertz).unwrap_err();
    assert!(
        refused.contains(
            "its window is in Hz, and call t/0/m/0's simulation 0 of stage 0 has a tran plot"
        ),
        "{refused}"
    );
    // Without columns, a plot has no file and the rows that its window keeps,
    // every one without a window.
    let found = read("kept", false, &[], seconds(1.5e-9, 2.5e-9)).unwrap();
    assert_eq!(found, [("tran", 3, None)]);
    let found = read("whole", true, &[], None).unwrap();
    assert_eq!(found, [("tran", 5, None), ("ac", 4, None)]);
}

#[test]
fn a_plots_table_is_its_axis_and_its_columns_within_the_window() {
    let (stored, root) = stored("table", true);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let columns = [term("out")];
    let reading = Reading {
        call: &call,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        window: None,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
    };
    reading
        .plots(&stored, &mut files, &mut HashMap::new(), "q")
        .expect("the plots");
    // SAFETY: the test's own file, which nothing else writes.
    let ac = unsafe { Waveforms::open(&directory.join("1.arrow")) }.expect("the AC plot's table");
    assert_eq!(ac.plot(), "ac");
    assert!(ac.complex());
    let names: Vec<&str> = ac.vectors().iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["frequency", "v(out)"]);
    assert_eq!(ac.points(), 4);
}

#[test]
fn the_tables_refuse_a_query_of_the_bias_point_until_step_6() {
    let look = spec_format::read_look(
        "look(queries = {\"q\": query(test = \"decisions\", columns = [v(\"DUT/tail\")], keep_bias_point = True)})\n",
    )
    .expect("the look reads");
    let faults: Vec<String> = unbuilt(&look).into_iter().map(|(_, why)| why).collect();
    assert_eq!(
        faults,
        [
            "query q: keep_bias_point has no tables yet (proposals/looks.md, step 6): read the analyses' plots"
        ]
    );
}
