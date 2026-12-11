// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tables read of a call's stored plots (tables.rs), of stages that
//! the runner's `stages_testing` writes as a PDK's programs would: a
//! window's rows, held to a plot whether its query has columns or not, a
//! window of another axis and one outside what was stored refused alike,
//! and a plot's table of the query's columns; and of a query of the bias
//! point, each simulation's capture, its terms by its bindings, and its
//! listing's devices; and of each, the name that its simulation's type
//! gave it (step 10).

use std::collections::{BTreeMap, HashMap};

use buffa::MessageField;
use circuit_rust_proto::ledare::{Module, Netlist, Package, module};
use index_rust_proto::ledare::sim::Bindings;
use result_rust_proto::ledare::sim::{Device, DeviceValue, Devices};
use spec_fixtures::conditions::Condition;
use spec_runner::compile;
use stages_testing::{Plot, Pool, Session, ac, bound, simulation, simulations, tran};
use waveforms_read::Waveforms;

use entries_rust_proto::ledare::electromigration_entries::Stored as Entry;

use super::bias::DeviceRow;
use super::{Files, PlotRow, Reading, plots_table, rows_of};
use crate::calls::Call;
use crate::pool::Stored;
use crate::terms::{Axis, Term, Window};
use waveforms_table::Values;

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
    read_of(name, with_ac, columns, window, false)
}

/// `read`, of a call of the look's own pool where `own`.
fn read_of(
    name: &str,
    with_ac: bool,
    columns: &[Term],
    window: Option<Window>,
    own: bool,
) -> Result<Vec<Row>, String> {
    let (stored, root) = stored(name, with_ac);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let reading = Reading {
        call: &call.id,
        entry: None,
        own,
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
fn a_net_inside_the_block_that_no_probe_saves_is_refused_with_what_to_do() {
    // Of a query that simulates, in the look's own pool, step 9's, which
    // the check says of the first stage too; of a test's query, a query
    // that simulates can save it.
    let own = read_of("unsaved_own", false, &[term("DUT/tail")], None, true).unwrap_err();
    assert!(
        own.starts_with("call t/0/m/0's simulation 0 of stage 0 saves no v(DUT/tail): ")
            && own.ends_with(
                "; its type probes none; a look's save of a net that its type doesn't probe comes in step 9 of proposals/looks.md: read a net that its type probes, or the fixture's"
            ),
        "{own}"
    );
    let test = read_of("unsaved_test", false, &[term("DUT/tail")], None, false).unwrap_err();
    assert!(
        test.ends_with(
            "; its type probes none; a query that simulates can save it (proposals/looks.md, step 9)"
        ),
        "{test}"
    );
    // A fixture's net that no plot holds says nothing of step 9.
    let fixture = read_of("unsaved_net", false, &[term("nowhere")], None, true).unwrap_err();
    assert!(!fixture.contains("step 9"), "{fixture}");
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
        call: &call.id,
        entry: None,
        own: false,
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

/// A listed device of the card `card`, its piece `piece`, of `class`, of
/// `values`, each its quantity and its value, none where it has none.
fn listed(card: &[&str], piece: &str, class: &str, values: &[(&str, Option<f64>)]) -> Device {
    Device {
        card: card.iter().map(|part| part.to_string()).collect(),
        piece: piece.to_string(),
        device_class: class.to_string(),
        values: values
            .iter()
            .map(|(quantity, value)| DeviceValue {
                quantity: quantity.to_string(),
                value: *value,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The stored capture of one call, `t/0/m/0`, of a transient, its
/// operating point found where `solved`: the testbench's net `out` at
/// 0.9 V, the DUT's `tail` at 0.3 V, the source `VDD`'s current, -1 mA;
/// its listing, the DUT's `M1` in two cards after layout, `X7` and `X0`, a
/// card of the DUT that no binding names, `X9`, and the testbench's `VDD`.
fn captured(name: &str, solved: bool) -> (Stored, std::path::PathBuf) {
    let root = scratch(name);
    let mut pool = Pool::new(&root);
    let times = [0.0, 1e-9];
    let point = |value: f64| vec![value];
    let (out, tail, vdd) = (point(0.9), point(0.3), point(-1e-3));
    let capture = if solved {
        Plot::real(
            "op",
            &[("v(out)", &out), ("v(DUT.tail)", &tail), ("i(VDD)", &vdd)],
        )
    } else {
        Plot::real("op", &[("no_operating_point", &point(1.0))])
    };
    let devices = if solved {
        vec![
            listed(
                &["DUT", "X7"],
                "m0",
                "mosfet",
                &[("id", Some(1e-5)), ("vdsat", Some(0.1)), ("cgg", None)],
            ),
            listed(&["DUT", "X0"], "m0", "mosfet", &[("id", Some(2e-5))]),
            listed(&["DUT", "X9"], "", "diode", &[("id", Some(1e-9))]),
            listed(
                &["VDD"],
                "",
                "source",
                &[("i", Some(-1e-3)), ("w", Some(2.0))],
            ),
        ]
    } else {
        Vec::new()
    };
    pool.stage(
        simulations(&[("t/0/m/0", fixture(), simulation(&[tran()], &[]))]),
        vec![Session {
            capture: Some(capture),
            devices: vec![Devices {
                name: "0_devices".to_string(),
                solved,
                devices,
                ..Default::default()
            }],
            ..Session::of(vec![Plot::real(
                "tran",
                &[("time", &times), ("v(out)", &[0.0, 0.9])],
            )])
        }],
    );
    pool.compiled_mut()[0].bindings[0] = Bindings {
        nets: vec![bound(&["out"], &["out"])],
        part_nets: vec![
            bound(&["DUT", "tail"], &["DUT", "tail"]),
            bound(&["DUT", "far"], &["DUT", "far"]),
        ],
        sources: vec![bound(&["VDD"], &["VDD"])],
        parts: vec![
            bound(&["DUT", "M1"], &["DUT", "X7"]),
            bound(&["DUT", "M1"], &["DUT", "X0"]),
        ],
        ..Default::default()
    };
    (
        Stored {
            invocations: BTreeMap::new(),
            stages: pool.stages(),
            extracted: BTreeMap::new(),
        },
        root,
    )
}

/// The rows of `plots.arrow` and `devices.arrow` of the call's capture, of
/// `columns`, of a capture whose operating point was found where `solved`,
/// and the directory of the plots' tables; or why the tables refuse it.
fn capture_of(
    name: &str,
    solved: bool,
    columns: &[Term],
) -> Result<(PlotRow, Vec<DeviceRow>, std::path::PathBuf), String> {
    let (stored, root) = captured(name, solved);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let reading = Reading {
        call: &call.id,
        entry: None,
        own: false,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns,
        window: seconds(0.0, 1.0),
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
    };
    let (row, devices) = reading.capture(&stored, &mut files, &mut HashMap::new(), "q", "DUT")?;
    Ok((row, devices, directory))
}

/// The one value of each vector of the plot's table `file` in `directory`.
fn values_of(directory: &std::path::Path, file: &str) -> Vec<(String, String, f64)> {
    // SAFETY: the test's own file, which nothing else writes.
    let plot = unsafe { Waveforms::open(&directory.join(file)) }.expect("the capture's table");
    assert_eq!(plot.points(), 1);
    plot.vectors()
        .iter()
        .enumerate()
        .map(|(index, vector)| {
            let value = match plot.vector(index).expect("its values") {
                waveforms_read::Values::Real(series) => series.to_vec()[0],
                waveforms_read::Values::Complex { real, .. } => real.to_vec()[0],
            };
            (vector.name.clone(), vector.unit.clone(), value)
        })
        .collect()
}

#[test]
fn a_query_of_the_bias_point_reads_each_term_of_its_capture_by_the_bindings() {
    let columns = [
        term("out"),
        term("DUT/tail"),
        Term {
            word: "i",
            name: "VDD".to_string(),
        },
    ];
    let (row, _, directory) = capture_of("bias", true, &columns).unwrap();
    assert_eq!(
        (
            row.role,
            row.analysis,
            row.rows,
            row.file.as_deref(),
            row.solved
        ),
        ("capture", None, 1, Some("plots/0.arrow"), Some(true))
    );
    // A plot of one row and no axis, whatever the window.
    assert_eq!(
        values_of(&directory, "0.arrow"),
        [
            ("v(out)".to_string(), "V".to_string(), 0.9),
            ("v(DUT/tail)".to_string(), "V".to_string(), 0.3),
            ("i(VDD)".to_string(), "A".to_string(), -1e-3),
        ]
    );
}

#[test]
fn a_term_that_the_capture_lacks_is_refused_by_its_name() {
    // No binding names it.
    let refused = capture_of("bias_unbound", true, &[term("DUT/nowhere")]).unwrap_err();
    assert_eq!(
        refused,
        "call t/0/m/0's simulation 0 of stage 0's capture holds no v(DUT/nowhere): its bindings name no such net or voltage source of what the capture keeps"
    );
    // A binding names it, and the capture's plot hasn't it, as of a path too
    // long for ngspice.
    let refused = capture_of("bias_unsaved", true, &[term("DUT/far")]).unwrap_err();
    assert_eq!(
        refused,
        "call t/0/m/0's simulation 0 of stage 0's capture holds no v(DUT/far): its plot has no vector v(DUT.far)"
    );
}

/// A row of `devices.arrow`, as a test reads it: its device, card, piece,
/// class, quantity, value and unit.
type Listed<'r> = (
    &'r str,
    &'r str,
    Option<&'r str>,
    &'r str,
    &'r str,
    Option<f64>,
    Option<&'r str>,
);

#[test]
fn devices_are_named_by_the_schematic_where_the_bindings_join_them() {
    let (row, devices, _) = capture_of("bias_devices", true, &[]).unwrap();
    // Without columns, no plot's table.
    assert_eq!(row.file, None);
    let found: Vec<Listed> = devices
        .iter()
        .map(|row| {
            (
                row.device.as_str(),
                row.card.as_str(),
                row.piece.as_deref(),
                row.class.as_str(),
                row.quantity.as_str(),
                row.value,
                row.unit,
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "DUT/M1",
                "DUT.X7",
                Some("m0"),
                "mosfet",
                "id",
                Some(1e-5),
                Some("A")
            ),
            (
                "DUT/M1",
                "DUT.X7",
                Some("m0"),
                "mosfet",
                "vdsat",
                Some(0.1),
                Some("V")
            ),
            (
                "DUT/M1",
                "DUT.X7",
                Some("m0"),
                "mosfet",
                "cgg",
                None,
                Some("F")
            ),
            (
                "DUT/M1",
                "DUT.X0",
                Some("m0"),
                "mosfet",
                "id",
                Some(2e-5),
                Some("A")
            ),
            (
                "DUT.X9",
                "DUT.X9",
                None,
                "diode",
                "id",
                Some(1e-9),
                Some("A")
            ),
            ("VDD", "VDD", None, "source", "i", Some(-1e-3), Some("A")),
            ("VDD", "VDD", None, "source", "w", Some(2.0), None),
        ]
    );
    assert!(
        devices
            .iter()
            .all(|row| row.call == "t/0/m/0" && row.seed.is_none())
    );
}

#[test]
fn a_capture_whose_operating_point_wasnt_found_has_its_row_and_no_values() {
    let (row, devices, directory) = capture_of("bias_unfound", false, &[term("DUT/tail")]).unwrap();
    // Its row of plots.arrow says that it wasn't found, so that its NaN,
    // a placeholder, isn't taken for a value that the solver gave.
    assert_eq!(
        (row.rows, row.file.as_deref(), row.solved),
        (1, Some("plots/0.arrow"), Some(false))
    );
    let values = values_of(&directory, "0.arrow");
    assert_eq!(values.len(), 1);
    assert_eq!(
        (values[0].0.as_str(), values[0].1.as_str()),
        ("v(DUT/tail)", "V")
    );
    assert!(values[0].2.is_nan());
    assert!(devices.is_empty());
    // A term that no binding names is refused all the same.
    assert!(capture_of("bias_unfound_unbound", false, &[term("DUT/nowhere")]).is_err());
    // Without columns, the row still says so, where nothing else would.
    let (bare, _, _) = capture_of("bias_unfound_bare", false, &[]).unwrap();
    assert_eq!((bare.file.as_deref(), bare.solved), (None, Some(false)));
    // plots.arrow writes it, 0 or 1 of a capture and null of an analysis's
    // plot.
    let (found, _, _) = capture_of("bias_found_bare", true, &[]).unwrap();
    let analysis = PlotRow {
        query: "q".to_string(),
        call: "t/0/m/0".to_string(),
        stage: 0,
        simulation: 0,
        name: None,
        analysis: Some(0),
        role: "tran",
        seed: None,
        session: "s".to_string(),
        rows: 5,
        file: None,
        solved: None,
    };
    let table = plots_table(&[bare, found, analysis]);
    let column = table
        .columns
        .iter()
        .find(|column| column.name == "solved")
        .expect("a column solved");
    assert_eq!(
        column.values,
        Values::Integers(vec![Some(0), Some(1), None])
    );
}

/// What an activity's stored entry publishes, `bench/0` of activity
/// `swing`: the tail, the ground's port of the block, M1's drain both as a
/// net and as a terminal, and a net that the simulation doesn't save.
fn activity_entry() -> Entry {
    use entries_rust_proto::ledare::electromigration_entries::{Path, path};
    let net = |path: &str, net: &str| Path {
        path: path.to_string(),
        vector: Some(path::Vector::Net(net.to_string())),
        ..Default::default()
    };
    Entry {
        id: "bench/0".to_string(),
        activity: "swing".to_string(),
        paths: vec![
            net("DUT/M1.d", "DUT.M1.d"),
            net("DUT/lost", "DUT.lost"),
            net("DUT/tail", "DUT.tail"),
            net("DUT/vss", "gnd"),
            Path {
                path: "DUT/M1.d".to_string(),
                vector: Some(path::Vector::Source("VMETERED0_d".to_string())),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// The stored entry `bench/0` of an activity's metered testbench, whose
/// ground is its port `gnd`: a transient of 0 to 2 ns, its output `outp`,
/// the tail `DUT.tail`, M1's drain's net `DUT.M1.d` and its meter's
/// current, and of its capture each's first value, each bound in the
/// stage's index as the compile program binds a testbench's own nets and
/// sources, the ground none.
fn activity_stored(name: &str) -> (Stored, std::path::PathBuf) {
    use circuit_rust_proto::ledare::{Port, port};
    let root = scratch(name);
    let mut pool = Pool::new(&root);
    let times = [0.0, 1e-9, 2e-9];
    let (outp, tail, drain, current) = (
        [1.8, 1.7, 1.6],
        [0.5, 0.4, 0.3],
        [0.9, 0.8, 0.7],
        [1e-6, -2e-6, 3e-6],
    );
    let fixture = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "metered".to_string(),
            modules: vec![Module {
                name: "metered".to_string(),
                ports: vec![Port {
                    name: "gnd".to_string(),
                    role: port::Role::GROUND.into(),
                    ..Default::default()
                }],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["gnd", "outp", "DUT.tail", "DUT.M1.d", "DUT.lost"]
                        .iter()
                        .map(|net| net.to_string())
                        .collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let point = |values: &[f64; 3]| vec![values[0]];
    pool.stage(
        simulations(&[("bench/0", fixture, simulation(&[tran()], &[]))]),
        vec![Session {
            capture: Some(Plot::real(
                "op",
                &[
                    ("v(outp)", &point(&outp)),
                    ("v(xtail)", &point(&tail)),
                    ("v(xm1d)", &point(&drain)),
                    ("i(vmeter)", &point(&current)),
                ],
            )),
            devices: vec![Devices {
                name: "0_devices".to_string(),
                solved: true,
                devices: vec![listed(&["METERED0"], "", "mosfet", &[("id", Some(1e-6))])],
                ..Default::default()
            }],
            ..Session::of(vec![Plot::real(
                "tran",
                &[
                    ("time", &times),
                    ("v(outp)", &outp),
                    ("v(xtail)", &tail),
                    ("v(xm1d)", &drain),
                    ("i(vmeter)", &current),
                ],
            )])
        }],
    );
    pool.compiled_mut()[0].bindings[0] = Bindings {
        nets: vec![
            bound(&["outp"], &["outp"]),
            bound(&["DUT.tail"], &["xtail"]),
            bound(&["DUT.M1.d"], &["xm1d"]),
            bound(&["DUT.lost"], &["xlost"]),
        ],
        sources: vec![bound(&["VMETERED0_d"], &["vmeter"])],
        ..Default::default()
    };
    (
        Stored {
            invocations: BTreeMap::new(),
            stages: pool.stages(),
            extracted: BTreeMap::new(),
        },
        root,
    )
}

/// The reading of the activity's call `swing/2`, of its stored entry's
/// simulation, of `columns`; with what it writes into its directory.
fn activity_read<T>(
    name: &str,
    columns: &[Term],
    read: impl FnOnce(&Reading, &Stored, &mut Files) -> T,
) -> (T, std::path::PathBuf) {
    let (stored, root) = activity_stored(name);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let entry = activity_entry();
    let reading = Reading {
        call: "swing/2",
        own: false,
        entry: Some(&entry),
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns,
        window: None,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
    };
    (read(&reading, &stored, &mut files), directory)
}

fn current(name: &str) -> Term {
    Term {
        word: "i",
        name: name.to_string(),
    }
}

#[test]
fn an_activitys_terms_are_what_its_stored_entry_publishes_of_their_paths() {
    // A fixture's net, a net inside the block, M1's drain as a net and as
    // the current into its terminal, which the word tells apart, and the
    // ground, which no vector holds, at 0 V.
    let columns = [
        term("outp"),
        term("DUT/tail"),
        term("DUT/M1.d"),
        current("DUT/M1.d"),
        term("DUT/vss"),
    ];
    let (rows, directory) = activity_read("activity_plot", &columns, |reading, stored, files| {
        reading.plots(stored, files, &mut HashMap::new(), "q")
    });
    let rows = rows.expect("the plots");
    assert_eq!(
        rows.iter()
            .map(|row| (row.call.as_str(), row.role, row.rows, row.file.as_deref()))
            .collect::<Vec<_>>(),
        [("swing/2", "tran", 3, Some("plots/0.arrow"))]
    );
    // SAFETY: the test's own file, which nothing else writes.
    let plot = unsafe { Waveforms::open(&directory.join("0.arrow")) }.expect("the plot's table");
    let found: Vec<(String, String, Vec<f64>)> = plot
        .vectors()
        .iter()
        .enumerate()
        .map(|(index, vector)| {
            let values = match plot.vector(index).expect("its values") {
                waveforms_read::Values::Real(series) => series.to_vec(),
                waveforms_read::Values::Complex { real, .. } => real.to_vec(),
            };
            (vector.name.clone(), vector.unit.clone(), values)
        })
        .collect();
    let column = |name: &str, unit: &str, values: &[f64]| {
        (name.to_string(), unit.to_string(), values.to_vec())
    };
    assert_eq!(
        found,
        [
            column("time", "s", &[0.0, 1e-9, 2e-9]),
            column("v(outp)", "V", &[1.8, 1.7, 1.6]),
            column("v(DUT/tail)", "V", &[0.5, 0.4, 0.3]),
            column("v(DUT/M1.d)", "V", &[0.9, 0.8, 0.7]),
            column("i(DUT/M1.d)", "A", &[1e-6, -2e-6, 3e-6]),
            column("v(DUT/vss)", "V", &[0.0, 0.0, 0.0]),
        ]
    );
}

#[test]
fn an_activitys_term_that_its_stored_entry_lacks_is_refused_by_its_name() {
    let (refused, _) = activity_read(
        "activity_unpublished",
        &[term("DUT/far")],
        |reading, stored, files| reading.plots(stored, files, &mut HashMap::new(), "q"),
    );
    assert_eq!(
        refused.unwrap_err(),
        "call swing/2's simulation 0 of stage 0 saves no v(DUT/far): activity swing's stored entry bench/0 publishes no v(DUT/far): of a path inside the block, the electromigration pool publishes a net that the block's devices connect, by the path of the module that holds it, as v(\"DUT/X1/mid\"), where a port of an instance inside the block is the net that it is on"
    );
    // Published and bound, and not in the plot.
    let (refused, _) = activity_read(
        "activity_lost",
        &[term("DUT/lost")],
        |reading, stored, files| reading.plots(stored, files, &mut HashMap::new(), "q"),
    );
    assert_eq!(
        refused.unwrap_err(),
        "call swing/2's simulation 0 of stage 0's tran plot has no vector v(xlost), which v(DUT/lost) reads"
    );
}

#[test]
fn an_activitys_capture_holds_its_terms_by_its_stored_entrys_paths() {
    let columns = [term("DUT/tail"), current("DUT/M1.d"), term("DUT/vss")];
    let (found, directory) =
        activity_read("activity_capture", &columns, |reading, stored, files| {
            reading.capture(stored, files, &mut HashMap::new(), "q", "DUT")
        });
    let (row, devices) = found.expect("the capture");
    assert_eq!(
        (row.role, row.file.as_deref(), row.solved),
        ("capture", Some("plots/0.arrow"), Some(true))
    );
    assert_eq!(
        values_of(&directory, "0.arrow"),
        [
            ("v(DUT/tail)".to_string(), "V".to_string(), 0.5),
            ("i(DUT/M1.d)".to_string(), "A".to_string(), 1e-6),
            ("v(DUT/vss)".to_string(), "V".to_string(), 0.0),
        ]
    );
    // The metered testbench places the block's devices flat, each by its
    // card, which no binding joins to the schematic.
    assert_eq!(
        devices
            .iter()
            .map(|row| (row.device.as_str(), row.quantity.as_str()))
            .collect::<Vec<_>>(),
        [("METERED0", "id")]
    );
}

#[test]
fn a_plots_row_holds_the_name_that_its_type_gave_its_simulation() {
    let times = [0.0, 1e-9];
    let outs = [0.0, 1e-10];
    let root = scratch("named");
    let mut pool = Pool::new(&root);
    let mut planned = simulations(&[
        ("t/0/m/0", fixture(), simulation(&[tran()], &[])),
        ("t/0/m/0", fixture(), simulation(&[tran()], &[])),
    ]);
    planned.simulations[0].name = "fine scan".to_string();
    let plot = || Plot::real("tran", &[("time", &times), ("v(out)", &outs)]);
    pool.stage(
        planned,
        vec![Session::of(vec![plot()]), Session::of(vec![plot()])],
    );
    let stored = Stored {
        invocations: BTreeMap::new(),
        stages: pool.stages(),
        extracted: BTreeMap::new(),
    };
    let call = call();
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
    };
    let mut rows = Vec::new();
    for place in 0..2 {
        let simulated = stored.stages.simulated(0, place).expect("the simulation");
        let reading = Reading {
            call: &call.id,
            entry: None,
            own: false,
            stage: 0,
            place: place as usize,
            simulated: &simulated,
            columns: &[],
            window: None,
        };
        rows.extend(
            reading
                .plots(&stored, &mut files, &mut HashMap::new(), "q")
                .expect("the plots"),
        );
    }
    // The first named, the second known by its place alone.
    let named: Vec<(usize, Option<&str>)> = rows
        .iter()
        .map(|row| (row.simulation, row.name.as_deref()))
        .collect();
    assert_eq!(named, [(0, Some("fine scan")), (1, None)]);
    let table = plots_table(&rows);
    let column = table
        .columns
        .iter()
        .find(|column| column.name == "name")
        .expect("a column name");
    assert_eq!(
        column.values,
        Values::Strings(vec![Some("fine scan".to_string()), None])
    );
}
