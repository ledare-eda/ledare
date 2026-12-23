// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tables read of a call's stored plots (tables.rs), of stages that
//! the runner's `stages_testing` writes as a PDK's programs would: a
//! window's rows, held to a plot whether its query has columns or not, a
//! window of another axis and one outside what was stored refused alike,
//! and a plot's table of the query's columns; and of a query of the bias
//! point, each simulation's capture, its terms by its bindings, and its
//! listing's devices; and of each, the name that its simulation's type
//! gave it (step 10); and of a call whose session records an analysis of it
//! as failed, its status, what became of each analysis, and what its plots
//! stored (step 11).

use std::collections::{BTreeMap, HashMap};

use buffa::MessageField;
use circuit_rust_proto::ledare::{Module, Netlist, Package, module};
use index_rust_proto::ledare::sim::Bindings;
use result_rust_proto::ledare::sim::{Device, DeviceValue, Devices};
use spec_fixtures::conditions::Condition;
use spec_runner::compile;
use stages_testing::{Plot, Pool, Session, ac, bound, simulation, simulations, tran};
use waveforms_read::{Values as Vectors, Waveforms};

use entries_rust_proto::ledare::electromigration_entries::Stored as Entry;

use preparation_rust_proto::ledare::spec::Simulated as History;

use super::bias::DeviceRow;
use super::{
    CallFailure, CallRow, Files, PlotRow, Reading, call_failure, calls_table, plots_table, rows_of,
    simulated_of,
};
use crate::calls::Call;
use crate::columns::{Columns, Computed, Evaluate, Scalar, Scalars};
use crate::pool::Stored;
use crate::terms::{Axis, Window};
use quantity::evaluator::rows::Given;
use quantity::evaluator::{Expr, Value};
use quantity_from_python::Location;
use waveforms_table::Values;

#[test]
fn a_range_of_rows_is_taken_across_a_series_batches() {
    let batches: [&[f64]; 3] = [&[0.0, 1.0, 2.0], &[3.0, 4.0], &[5.0, 6.0, 7.0]];
    assert_eq!(rows_of(batches.into_iter(), (2, 6)), [2.0, 3.0, 4.0, 5.0]);
    assert_eq!(rows_of(batches.into_iter(), (0, 8)).len(), 8);
    assert_eq!(rows_of(batches.into_iter(), (3, 5)), [3.0, 4.0]);
    assert!(rows_of(batches.into_iter(), (4, 4)).is_empty());
}

/// A call whose pool planned another case of its wiring ablation has no rows,
/// as they would give that case's figures under this one's name.
#[test]
fn a_call_of_another_case_than_its_pool_planned_is_refused() {
    let (stored, _) = stored("another_case", false);
    let history = [History {
        stage: 0,
        simulations: vec![0],
        ..Default::default()
    }];
    let read = |call: &Call| {
        let found = simulated_of(&stored, call, &history)?;
        Ok(found
            .iter()
            .map(|(stage, place, _)| (*stage, *place))
            .collect())
    };
    assert_eq!(read(&call()), Ok(vec![(0, 0)]));
    let mut other = call();
    other.simulated.ablation = Some(compile::WiringAblation {
        instance: "DUT".to_string(),
        resistance: vec!["cm".to_string()],
        case: "R cm".to_string(),
        ..Default::default()
    });
    let refused: Result<Vec<(u32, usize)>, String> = Err(
        "call t/0/m/0 is of the case R cm, and its pool planned it as all wiring, whose figures it would show"
            .to_string(),
    );
    assert_eq!(read(&other), refused);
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
    stored_saving(name, with_ac, false)
}

/// `stored`, its simulation saving the look's `DUT/tail` where `saving`,
/// which its transient holds, each time's fifth, before `out`, as ngspice
/// may place a node's vector.
fn stored_saving(name: &str, with_ac: bool, saving: bool) -> (Stored, std::path::PathBuf) {
    let times = [0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let outs: Vec<f64> = times.iter().map(|time| time / 10.0).collect();
    let tails: Vec<f64> = times.iter().map(|time| time / 5.0).collect();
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
    } else if saving {
        (
            vec![tran()],
            vec![Plot::real(
                "tran",
                &[("time", &times), ("v(DUT/tail)", &tails), ("v(out)", &outs)],
            )],
        )
    } else {
        (
            vec![tran()],
            vec![Plot::real("tran", &[("time", &times), ("v(out)", &outs)])],
        )
    };
    let mut planned = simulation(&analyses, &[]);
    if saving {
        planned.saves = vec!["DUT/tail".to_string()];
    }
    pool.stage(
        simulations(&[("t/0/m/0", fixture(), planned)]),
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

/// A look's columns of a query, each as the look writes it, with the look's
/// formulas `formulas`, each `name = expression`.
fn columns_with(formulas: &[&str], columns: &[&str]) -> Columns {
    let text = format!(
        "{}look(queries = {{\"q\": query(test = \"t\", columns = [{}])}})\n",
        formulas
            .iter()
            .map(|formula| format!("{formula}\n"))
            .collect::<String>(),
        columns.join(", ")
    );
    let look = spec_format::read_look(&text).expect("the look reads");
    Columns::of(&look, &look.queries[0])
}

/// A look's columns of a query, each as the look writes it.
fn columns_of(columns: &[&str]) -> Columns {
    columns_with(&[], columns)
}

/// What a column reads beside a plot's vectors in these tests: its
/// literals alone, and a value of the condition's supply, `vdd`, 3.3 V.
struct Plain;

impl Scalars for Plain {
    fn in_place(&self, _: &mut Expr<Location>) {}

    fn value(&self, path: &[String]) -> Result<Value, String> {
        match path {
            [name] if name == "vdd" => Ok(Value::new(3.3, "V")),
            _ => Err(format!("nothing is named {} here", path.join("."))),
        }
    }
}

impl Evaluate for Plain {
    fn evaluate(
        &self,
        columns: &Columns,
        vectors: &BTreeMap<String, Given>,
        rows: usize,
        _: &Condition,
    ) -> Result<Vec<Computed>, String> {
        columns.evaluate(vectors, rows, self, "look")
    }

    fn scalars(&self, columns: &Columns, _: &Condition) -> Result<Scalar, String> {
        columns.scalars(self, "look")
    }
}

/// A column's `vdd` at a condition: 3.3 V scaled by its supply, as the
/// runner's scope gives a supply.
struct AtSupply(f64);

impl Scalars for AtSupply {
    fn in_place(&self, _: &mut Expr<Location>) {}

    fn value(&self, path: &[String]) -> Result<Value, String> {
        match path {
            [name] if name == "vdd" => Ok(Value::new(3.3 * self.0, "V")),
            _ => Err(format!("nothing is named {} here", path.join("."))),
        }
    }
}

/// What a column reads beside a plot's vectors at the condition that its
/// call simulated at: `vdd` of its supply.
struct BySupply;

impl Evaluate for BySupply {
    fn evaluate(
        &self,
        columns: &Columns,
        vectors: &BTreeMap<String, Given>,
        rows: usize,
        condition: &Condition,
    ) -> Result<Vec<Computed>, String> {
        columns.evaluate(vectors, rows, &AtSupply(condition.supply_scale), "look")
    }

    fn scalars(&self, columns: &Columns, condition: &Condition) -> Result<Scalar, String> {
        columns.scalars(&AtSupply(condition.supply_scale), "look")
    }
}

/// The rows of `plots.arrow` of the call's simulation, `(role, rows, file)`,
/// of `columns` within `window`, each as the look writes it, of a call that
/// also runs an AC analysis where `with_ac`; or why the tables refuse it.
fn read(
    name: &str,
    with_ac: bool,
    columns: &[&str],
    window: Option<Window>,
) -> Result<Vec<Row>, String> {
    read_of(name, with_ac, columns, window, false)
}

/// `read`, of a call of the look's own pool where `own`.
fn read_of(
    name: &str,
    with_ac: bool,
    columns: &[&str],
    window: Option<Window>,
    own: bool,
) -> Result<Vec<Row>, String> {
    read_stored(stored(name, with_ac), columns, window, own)
}

/// A schematic of no pins, for a reading that no refusal offers a path of.
const NO_PINS: fn(&str) -> bool = |_| false;

/// `read_of`, of `stored`, a pool's stored plots and their directory.
fn read_stored(
    stored: (Stored, std::path::PathBuf),
    columns: &[&str],
    window: Option<Window>,
    own: bool,
) -> Result<Vec<Row>, String> {
    let (stored, root) = stored;
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let columns = columns_of(columns);
    let reading = Reading {
        call: &call.id,
        condition: &call.simulated,
        entry: None,
        own,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        context: &Plain,
        window,
        pins: &NO_PINS,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
        keys: Vec::new(),
    };
    let rows = reading.plots(&stored, &mut files, &mut HashMap::new(), "q")?;
    Ok(rows
        .into_iter()
        .map(|row| (row.role, row.rows, row.file))
        .collect())
}

#[test]
fn a_net_inside_the_block_that_no_probe_saves_is_refused_with_what_to_do() {
    // Of a test's query, a query that simulates saves it; of a query that
    // simulates, whose pool saves it, a pool of another look's doesn't,
    // which the check says of the first stage too.
    let test = read_of(
        "unsaved_test",
        false,
        &["v(net(\"DUT/tail\"))"],
        None,
        false,
    )
    .unwrap_err();
    assert!(
        test.starts_with("call t/0/m/0's simulation 0 of stage 0 saves no v(DUT/tail): ")
            && test.ends_with(
                "; its type probes none; a query that simulates saves it: query the test's measure with simulate"
            ),
        "{test}"
    );
    let own = read_of("unsaved_own", false, &["v(net(\"DUT/tail\"))"], None, true).unwrap_err();
    assert!(
        own.ends_with(
            "; its type probes none; the look's own pool saves each net inside the block that a query's columns read, so this pool was planned of another look: build the look's pool again"
        ),
        "{own}"
    );
    // A fixture's net that no plot holds says nothing of a save.
    let fixture = read_of("unsaved_net", false, &["v(net(\"nowhere\"))"], None, true).unwrap_err();
    assert!(!fixture.contains("saves it"), "{fixture}");
}

/// A net that a look saves beside the type's probes is read by its own
/// binding (proposals/done/looks.md, step 9), as a probe's, wherever ngspice
/// placed its vector in the plot, a bare term's and a computed column's
/// alike: a column computed of the saved net gives the values that its
/// term's column gives, computed.
#[test]
fn a_net_that_the_look_saves_is_read_by_its_own_binding() {
    let root = scratch("saved");
    let found = read_stored(
        stored_saving("saved", false, true),
        &[
            "v(net(\"DUT/tail\"))",
            "v(net(\"out\"))",
            "drop := v(net(\"DUT/tail\")) - v(net(\"out\"))",
        ],
        None,
        true,
    )
    .expect("read");
    assert_eq!(found, [("tran", 5, Some("plots/0.arrow".to_string()))]);
    // SAFETY: the test's own file, which nothing modifies while it is read.
    let table = unsafe { Waveforms::open(&root.join("plots/0.arrow")) }.expect("the plot's table");
    let names: Vec<&str> = table.vectors().iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["time", "v(DUT/tail)", "v(out)", "drop"]);
    let column = |name: &str| -> Vec<f64> {
        let index = names.iter().position(|found| *found == name).expect(name);
        match table.vector(index).expect("its values") {
            Vectors::Real(series) => series.to_vec(),
            Vectors::Complex { .. } => panic!("{name} is complex"),
        }
    };
    let (tail, out) = (column("v(DUT/tail)"), column("v(out)"));
    let drop: Vec<f64> = tail
        .iter()
        .zip(&out)
        .map(|(tail, out)| tail - out)
        .collect();
    assert_eq!(column("drop"), drop);
    let fifths: Vec<f64> = [0.0, 1e-9, 2e-9, 3e-9, 4e-9]
        .iter()
        .map(|time| time / 5.0)
        .collect();
    assert_eq!(tail, fifths);
}

/// The stored plots of one call whose simulation reads the voltage at
/// `DUT/M1.g` (`Simulation.readings`), a transient of 0 to 4 ns, which the
/// stages' testing bindings bind to its node `DUT/M1.g.0` and the
/// testbench's ground, each of weight 1/2: the node each time's fifth.
fn stored_reading(name: &str) -> (Stored, std::path::PathBuf) {
    let times = [0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let outs: Vec<f64> = times.iter().map(|time| time / 10.0).collect();
    let nodes: Vec<f64> = times.iter().map(|time| time / 5.0).collect();
    let root = scratch(name);
    let mut pool = Pool::new(&root);
    let mut planned = simulation(&[tran()], &[]);
    planned.readings = vec!["DUT/M1.g".to_string()];
    pool.stage(
        simulations(&[("t/0/m/0", fixture(), planned)]),
        vec![Session::of(vec![Plot::real(
            "tran",
            &[
                ("time", &times),
                ("v(DUT/M1.g.0)", &nodes),
                ("v(out)", &outs),
            ],
        )])],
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

/// The stored plots of one call whose type probes a net named as M1's drain,
/// `DUT/M1.d`, as the StrongARM has one, through the raw compile interface:
/// its transient holds the net's vector, each time's fifth.
fn stored_net_named_as_a_terminal(name: &str) -> (Stored, std::path::PathBuf) {
    let times = [0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let nets: Vec<f64> = times.iter().map(|time| time / 5.0).collect();
    let root = scratch(name);
    let mut pool = Pool::new(&root);
    pool.stage(
        simulations(&[("t/0/m/0", fixture(), simulation(&[tran()], &["DUT/M1.d"]))]),
        vec![Session::of(vec![Plot::real(
            "tran",
            &[("time", &times), ("v(DUT/M1.d)", &nets)],
        )])],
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

/// A pin is read of the simulation's reading of it alone, never of a net of
/// its name that the type probes, which the tables refuse; of an extracted
/// net of that name, the net's vector is read
/// (proposals/done/names_and_terminals.md, "In a look").
#[test]
fn a_terminal_is_read_of_its_reading_never_of_a_net_of_its_name() {
    let refused = read_stored(
        stored_net_named_as_a_terminal("net_as_terminal"),
        &["v(term(\"DUT/M1.d\"))"],
        None,
        false,
    )
    .unwrap_err();
    assert!(
        refused.starts_with("call t/0/m/0's simulation 0 of stage 0 saves no v(DUT/M1.d): "),
        "{refused}"
    );
    assert_eq!(
        read_stored(
            stored_net_named_as_a_terminal("net_as_net"),
            &["v(extracted_net(\"DUT/M1.d\"))"],
            None,
            false,
        ),
        Ok(vec![("tran", 5, Some("plots/0.arrow".to_string()))])
    );
}

/// The voltage at a device's terminal that a simulation reads is read by
/// its reading's binding, the weighted sum of its nodes' vectors, a node of
/// the testbench's ground 0 V with its weight, a bare term's and a computed
/// column's alike (proposals/done/names_and_terminals.md, "In a look").
#[test]
fn a_terminals_voltage_is_the_weighted_sum_of_its_nodes() {
    let root = scratch("read");
    let found = read_stored(
        stored_reading("read"),
        &[
            "v(term(\"DUT/M1.g\"))",
            "drop := v(term(\"DUT/M1.g\")) - v(net(\"out\"))",
        ],
        None,
        false,
    )
    .expect("read");
    assert_eq!(found, [("tran", 5, Some("plots/0.arrow".to_string()))]);
    // SAFETY: the test's own file, which nothing modifies while it is read.
    let table = unsafe { Waveforms::open(&root.join("plots/0.arrow")) }.expect("the plot's table");
    let names: Vec<&str> = table.vectors().iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["time", "v(DUT/M1.g)", "drop"]);
    let column = |name: &str| -> Vec<f64> {
        let index = names.iter().position(|found| *found == name).expect(name);
        match table.vector(index).expect("its values") {
            Vectors::Real(series) => series.to_vec(),
            Vectors::Complex { .. } => panic!("{name} is complex"),
        }
    };
    let times = [0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let read: Vec<f64> = times.iter().map(|time| 0.5 * (time / 5.0)).collect();
    assert_eq!(column("v(DUT/M1.g)"), read);
    let drop: Vec<f64> = read
        .iter()
        .zip(times)
        .map(|(read, time)| read - time / 10.0)
        .collect();
    assert_eq!(column("drop"), drop);
    // A terminal that the simulation reads not, of a test's query, is
    // refused as a net that its type doesn't save is, with what to do.
    let unread = read_of("unread", false, &["v(term(\"DUT/M1.g\"))"], None, false).unwrap_err();
    assert!(
        unread.starts_with(
            "call t/0/m/0's simulation 0 of stage 0 saves no v(DUT/M1.g): the simulation reads no voltage at 'DUT/M1.g'"
        ) && unread.ends_with(
            "; its type probes none; a query that simulates saves it: query the test's measure with simulate"
        ),
        "{unread}"
    );
}

#[test]
fn a_window_keeps_the_rows_around_it_of_a_transient() {
    // From the last at or before 1.5 ns to the first at or after 2.5 ns.
    let found = read("rows", false, &["v(net(\"out\"))"], seconds(1.5e-9, 2.5e-9)).unwrap();
    assert_eq!(found, [("tran", 3, Some("plots/0.arrow".to_string()))]);
    // The AC analysis's frequency isn't a window in s.
    let refused = read("axis", true, &["v(net(\"out\"))"], seconds(0.0, 1e-9)).unwrap_err();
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
    for columns in [vec![], vec!["v(net(\"out\"))"]] {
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
    let columns = columns_of(&["v(net(\"out\"))"]);
    let reading = Reading {
        call: &call.id,
        condition: &call.simulated,
        entry: None,
        own: false,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        context: &Plain,
        window: None,
        pins: &NO_PINS,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
        keys: Vec::new(),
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
    captured_bound(name, solved, &[], &[])
}

/// `captured`, its type's simulation probing `probes` and the look saving
/// `saves`, each bound by its own path, as the compile program binds them.
fn captured_bound(
    name: &str,
    solved: bool,
    probes: &[&str],
    saves: &[&str],
) -> (Stored, std::path::PathBuf) {
    let root = scratch(name);
    let mut pool = Pool::new(&root);
    let times = [0.0, 1e-9];
    let point = |value: f64| vec![value];
    let (out, tail, vdd) = (point(0.9), point(0.3), point(-1e-3));
    // X1's `mid`, a net inside a placed block, as an extracted block's flat
    // node, `XX1.mid`, which the compile program binds by its nested path;
    // and a net `M0.d` of X1's own placed block Y1, `XX1.XY1.M0.d`.
    let (mid, deep) = (point(0.45), point(0.7));
    let capture = if solved {
        Plot::real(
            "op",
            &[
                ("v(out)", &out),
                ("v(DUT/tail)", &tail),
                ("v(DUT/XX1.mid)", &mid),
                ("v(DUT/XX1.XY1.M0.d)", &deep),
                ("i(VDD)", &vdd),
            ],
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
        simulations(&[(
            "t/0/m/0",
            fixture(),
            compile::Simulation {
                saves: saves.iter().map(|save| save.to_string()).collect(),
                ..simulation(&[tran()], probes)
            },
        )]),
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
            bound(&["DUT", "X1", "mid"], &["DUT", "XX1.mid"]),
            bound(&["DUT", "X1", "Y1", "M0.d"], &["DUT", "XX1.XY1.M0.d"]),
            // X1's `gone`, bound, whose vector the stored capture lacks.
            bound(&["DUT", "X1", "gone"], &["DUT", "XX1.gone"]),
        ],
        probes: (probes.iter())
            .map(|probe| {
                let path: Vec<&str> = probe.split('/').collect();
                bound(&path, &path)
            })
            .collect(),
        saves: (saves.iter())
            .map(|save| {
                let path: Vec<&str> = save.split('/').collect();
                bound(&path, &path)
            })
            .collect(),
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
    columns: &[&str],
) -> Result<(PlotRow, Vec<DeviceRow>, std::path::PathBuf), String> {
    capture_classified(name, solved, columns, &NO_PINS, (&[], &[]))
}

/// `capture_of`, the schematic's pins those that `pins` says, and with the
/// probes and the saves that the simulation binds.
fn capture_classified(
    name: &str,
    solved: bool,
    columns: &[&str],
    pins: &dyn Fn(&str) -> bool,
    (probes, saves): (&[&str], &[&str]),
) -> Result<(PlotRow, Vec<DeviceRow>, std::path::PathBuf), String> {
    let (stored, root) = captured_bound(name, solved, probes, saves);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let columns = columns_of(columns);
    let reading = Reading {
        call: &call.id,
        condition: &call.simulated,
        entry: None,
        own: false,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        context: &Plain,
        window: seconds(0.0, 1.0),
        pins,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
        keys: Vec::new(),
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

/// Of an extracted block, the capture holds a net inside a placed block by
/// its nested path, as the compile program binds it (bindings.rs,
/// `part_nets`), and a type's probe and a look's save by their own:
/// `v(net("DUT/X1/mid"))` is read; the flat node
/// `v(extracted_net("DUT/XX1.mid"))` is read of a probe or a save that binds it
/// so, and of none refused, naming the nested path to write (`capture_hint`); a flat node whose nested path the
/// schematic names a terminal by, `DUT/XX1.XY1.M0.d` of Y1's net `M0.d`
/// beside its device M0's drain, is refused naming no path, as the bias
/// point refuses that path too; and so is one whose nested path is bound
/// but whose vector the stored capture lacks, `DUT/XX1.gone`, which the
/// tables couldn't read. Of a capture whose operating point wasn't found,
/// whose values are NaN, the hint is the binding's alone.
#[test]
fn a_bias_points_flat_node_is_read_of_a_binding_of_its_name_or_refused() {
    // The block's schematic names no terminal or pin by these paths.
    let nets = NO_PINS;
    let none: (&[&str], &[&str]) = (&[], &[]);
    let (_, _, directory) =
        capture_classified("nested", true, &["v(net(\"DUT/X1/mid\"))"], &nets, none).unwrap();
    assert_eq!(
        values_of(&directory, "0.arrow"),
        [("v(DUT/X1/mid)".to_string(), "V".to_string(), 0.45)]
    );
    for (name, bound) in [
        ("probed", (&["DUT/XX1.mid"][..], &[][..])),
        ("saved", (&[][..], &["DUT/XX1.mid"][..])),
    ] {
        let (_, _, directory) = capture_classified(
            name,
            true,
            &["v(extracted_net(\"DUT/XX1.mid\"))"],
            &nets,
            bound,
        )
        .unwrap();
        assert_eq!(
            values_of(&directory, "0.arrow"),
            [("v(DUT/XX1.mid)".to_string(), "V".to_string(), 0.45)],
            "{name}"
        );
    }
    let hinted = "call t/0/m/0's simulation 0 of stage 0's capture holds no v(DUT/XX1.mid): a query of the bias point reads its capture, which holds the block's nets by their paths in its schematic, after layout too, and this one as DUT/X1/mid: write v(net(\"DUT/X1/mid\"))";
    assert_eq!(
        capture_classified(
            "flat",
            true,
            &["v(extracted_net(\"DUT/XX1.mid\"))"],
            &nets,
            none
        )
        .unwrap_err(),
        hinted
    );
    let unbound = |column: &str| {
        format!(
            "call t/0/m/0's simulation 0 of stage 0's capture holds no {column}: its bindings name no such net or voltage source of what the capture keeps"
        )
    };
    let drain = |path: &str| path == "DUT/X1/Y1/M0.d";
    assert_eq!(
        capture_classified(
            "deep",
            true,
            &["v(extracted_net(\"DUT/XX1.XY1.M0.d\"))"],
            &drain,
            none
        )
        .unwrap_err(),
        unbound("v(DUT/XX1.XY1.M0.d)")
    );
    assert_eq!(
        capture_classified(
            "gone",
            true,
            &["v(extracted_net(\"DUT/XX1.gone\"))"],
            &nets,
            none
        )
        .unwrap_err(),
        unbound("v(DUT/XX1.gone)")
    );
    // Unsolved: the nested path's NaN, and the binding's hint.
    let (_, _, directory) =
        capture_classified("unsolved", false, &["v(net(\"DUT/X1/mid\"))"], &nets, none).unwrap();
    let read = values_of(&directory, "0.arrow");
    assert!(read.len() == 1 && read[0].2.is_nan(), "{read:?}");
    assert_eq!(
        capture_classified(
            "unsolved_flat",
            false,
            &["v(extracted_net(\"DUT/XX1.mid\"))"],
            &nets,
            none
        )
        .unwrap_err(),
        hinted
    );
}

#[test]
fn a_query_of_the_bias_point_reads_each_term_of_its_capture_by_the_bindings() {
    let columns = [
        "v(net(\"out\"))",
        "v(net(\"DUT/tail\"))",
        "i(source(\"VDD\"))",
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
    let refused = capture_of("bias_unbound", true, &["v(net(\"DUT/nowhere\"))"]).unwrap_err();
    assert_eq!(
        refused,
        "call t/0/m/0's simulation 0 of stage 0's capture holds no v(DUT/nowhere): its bindings name no such net or voltage source of what the capture keeps"
    );
    // A binding names it, and the capture's plot hasn't it, as of a path too
    // long for ngspice.
    let refused = capture_of("bias_unsaved", true, &["v(net(\"DUT/far\"))"]).unwrap_err();
    assert_eq!(
        refused,
        "call t/0/m/0's simulation 0 of stage 0's capture holds no v(DUT/far): its plot has no vector v(DUT/far)"
    );
    // The voltage at a device's terminal, which the look's check refuses
    // first (proposals/done/names_and_terminals.md, "In a look").
    let refused = capture_of("bias_terminal", true, &["v(term(\"DUT/M1.g\"))"]).unwrap_err();
    assert_eq!(
        refused,
        "call t/0/m/0's simulation 0 of stage 0's capture holds no v(DUT/M1.g), the voltage at a device's terminal or an instance's port: it holds the block's nets, each at its named node, and no unit's or port's"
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
    let (row, devices, directory) =
        capture_of("bias_unfound", false, &["v(net(\"DUT/tail\"))"]).unwrap();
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
    assert!(capture_of("bias_unfound_unbound", false, &["v(net(\"DUT/nowhere\"))"]).is_err());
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
        outcome: "completed",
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
/// `swing`: the tail, the ground's port of the block, M1's drain as a net,
/// the voltage at its terminal and the current into it, the voltage at its
/// source, on the ground, and a net that the simulation doesn't save.
fn activity_entry() -> Entry {
    use entries_rust_proto::ledare::electromigration_entries::{Path, path};
    let net = |path: &str, net: &str| Path {
        path: path.to_string(),
        vector: Some(path::Vector::Net(net.to_string())),
        ..Default::default()
    };
    let reading = |path: &str, net: &str| Path {
        path: path.to_string(),
        vector: Some(path::Vector::Reading(net.to_string())),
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
            reading("DUT/M1.d", "DUT.M1.d"),
            reading("DUT/M1.s", "gnd"),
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
    columns: &[&str],
    read: impl FnOnce(&Reading, &Stored, &mut Files) -> T,
) -> (T, std::path::PathBuf) {
    let (stored, root) = activity_stored(name);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let entry = activity_entry();
    let columns = columns_of(columns);
    let condition = Condition::default();
    let reading = Reading {
        call: "swing/2",
        condition: &condition,
        own: false,
        entry: Some(&entry),
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        context: &Plain,
        window: None,
        pins: &NO_PINS,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
        keys: Vec::new(),
    };
    (read(&reading, &stored, &mut files), directory)
}

#[test]
fn an_activitys_terms_are_what_its_stored_entry_publishes_of_their_paths() {
    // A fixture's net, a net inside the block, the voltage at M1's drain,
    // the net that it is on, and the current into it, and the ground, which
    // no vector holds, at 0 V.
    let columns = [
        "v(net(\"outp\"))",
        "v(net(\"DUT/tail\"))",
        "v(term(\"DUT/M1.d\"))",
        "i(term(\"DUT/M1.d\"))",
        "v(net(\"DUT/vss\"))",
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
        &["v(net(\"DUT/far\"))"],
        |reading, stored, files| reading.plots(stored, files, &mut HashMap::new(), "q"),
    );
    assert_eq!(
        refused.unwrap_err(),
        "call swing/2's simulation 0 of stage 0 saves no v(DUT/far): activity swing's stored entry bench/0 publishes no v(DUT/far): of a path inside the block, the electromigration pool publishes a net that the block's devices connect, by the path of the module that holds it, as v(net(\"DUT/X1/mid\")), where a port of an instance inside the block is the net that it is on"
    );
    // Published and bound, and not in the plot.
    let (refused, _) = activity_read(
        "activity_lost",
        &["v(net(\"DUT/lost\"))"],
        |reading, stored, files| reading.plots(stored, files, &mut HashMap::new(), "q"),
    );
    assert_eq!(
        refused.unwrap_err(),
        "call swing/2's simulation 0 of stage 0's tran plot has no vector v(xlost), which v(DUT/lost) reads"
    );
}

#[test]
fn an_activitys_capture_holds_its_terms_by_its_stored_entrys_paths() {
    let columns = [
        "v(net(\"DUT/tail\"))",
        "i(term(\"DUT/M1.d\"))",
        "v(net(\"DUT/vss\"))",
        "v(term(\"DUT/M1.d\"))",
        "v(term(\"DUT/M1.s\"))",
    ];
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
            ("v(DUT/M1.d)".to_string(), "V".to_string(), 0.9),
            ("v(DUT/M1.s)".to_string(), "V".to_string(), 0.0),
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
        keys: Vec::new(),
    };
    let mut rows = Vec::new();
    let columns = columns_of(&[]);
    for place in 0..2 {
        let simulated = stored.stages.simulated(0, place).expect("the simulation");
        let reading = Reading {
            call: &call.id,
            condition: &call.simulated,
            entry: None,
            own: false,
            stage: 0,
            place: place as usize,
            simulated: &simulated,
            columns: &columns,
            context: &Plain,
            window: None,
            pins: &NO_PINS,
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

/// The plots of the call's simulation of `columns`, each as the look writes
/// it, with the look's `formulas`, written into a directory of the test's
/// own, which it gives; or why the tables refuse them.
fn tables_of(
    name: &str,
    with_ac: bool,
    formulas: &[&str],
    columns: &[&str],
    window: Option<Window>,
) -> Result<std::path::PathBuf, String> {
    let (stored, root) = stored(name, with_ac);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let columns = columns_with(formulas, columns);
    let reading = Reading {
        call: &call.id,
        condition: &call.simulated,
        own: false,
        entry: None,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        context: &Plain,
        window,
        pins: &NO_PINS,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
        keys: Vec::new(),
    };
    reading.plots(&stored, &mut files, &mut HashMap::new(), "q")?;
    Ok(directory)
}

/// Each vector of the plot's table `file` in `directory`: its name, its
/// kind, its unit and its values, a complex vector's real parts and its
/// imaginary parts.
type Written = (String, String, String, Vec<f64>, Option<Vec<f64>>);

fn written(directory: &std::path::Path, file: &str) -> Vec<Written> {
    // SAFETY: the test's own file, which nothing else writes.
    let plot = unsafe { Waveforms::open(&directory.join(file)) }.expect("the plot's table");
    plot.vectors()
        .iter()
        .enumerate()
        .map(|(index, vector)| {
            let (real, imaginary) = match plot.vector(index).expect("its values") {
                waveforms_read::Values::Real(series) => (series.to_vec(), None),
                waveforms_read::Values::Complex { real, imaginary } => {
                    (real.to_vec(), Some(imaginary.to_vec()))
                }
            };
            (
                vector.name.clone(),
                vector.kind.clone(),
                vector.unit.clone(),
                real,
                imaginary,
            )
        })
        .collect()
}

#[test]
fn a_computed_column_is_evaluated_over_a_transients_rows() {
    // The StrongARM's leg 4 of this fixture: a difference from a value that
    // every row reads, a column that reads one before it and a formula,
    // within the window, beside a bare term, which keeps its vector's kind.
    let directory = tables_of(
        "computed_tran",
        false,
        &["scaled = 2 * v(net(\"out\"))"],
        &[
            "v(net(\"out\"))",
            "below := v(net(\"out\")) - vdd",
            "both := below + scaled",
        ],
        seconds(1.5e-9, 2.5e-9),
    )
    .unwrap();
    let outs = [1e-10, 2e-10, 3e-10];
    assert_eq!(
        written(&directory, "0.arrow"),
        [
            (
                "time".to_string(),
                "time".to_string(),
                "s".to_string(),
                vec![1e-9, 2e-9, 3e-9],
                None
            ),
            (
                "v(out)".to_string(),
                "voltage".to_string(),
                "V".to_string(),
                outs.to_vec(),
                None
            ),
            (
                "below".to_string(),
                "computed".to_string(),
                "V".to_string(),
                outs.iter().map(|out| out - 3.3).collect(),
                None
            ),
            (
                "both".to_string(),
                "computed".to_string(),
                "V".to_string(),
                outs.iter().map(|out| (out - 3.3) + 2.0 * out).collect(),
                None
            ),
        ]
    );
}

#[test]
fn an_ac_plots_columns_are_each_two_parts() {
    // The AC plot's out is f/10 + i: a complex column, a real one of no
    // imaginary part, as the frequency's, and a phase in degrees.
    let directory = tables_of(
        "computed_ac",
        true,
        &[],
        &[
            "gain := v(net(\"out\")) / q(\"1 V\")",
            "magnitude := abs(v(net(\"out\")))",
            "angle := phase(v(net(\"out\")))",
        ],
        None,
    )
    .unwrap();
    let found = written(&directory, "1.arrow");
    let frequencies = [1.0, 10.0, 100.0, 1000.0];
    let names: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|(name, kind, unit, _, _)| (name.as_str(), kind.as_str(), unit.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("frequency", "frequency", "Hz"),
            ("gain", "computed", "V/V"),
            ("magnitude", "computed", "V"),
            ("angle", "computed", "deg"),
        ]
    );
    let real: Vec<f64> = frequencies.iter().map(|f| f / 10.0).collect();
    assert_eq!(found[1].3, real);
    assert_eq!(found[1].4, Some(vec![1.0; 4]));
    let magnitudes: Vec<f64> = real.iter().map(|re| re.hypot(1.0)).collect();
    assert_eq!(found[2].3, magnitudes);
    assert_eq!(found[2].4, Some(vec![0.0; 4]));
    let angles: Vec<f64> = real.iter().map(|re| 1f64.atan2(*re).to_degrees()).collect();
    assert_eq!(found[3].3, angles);
}

#[test]
fn a_column_that_refuses_a_complex_value_is_refused_of_an_ac_plot() {
    let refused = tables_of(
        "computed_refused",
        true,
        &[],
        &["big := max(v(net(\"out\")), q(\"1 V\"))"],
        None,
    )
    .unwrap_err();
    assert!(
        refused.starts_with("call t/0/m/0's simulation 0 of stage 0's ac plot is complex, as an AC analysis's is, and a column refuses a complex value: look:1:58: max takes a real value")
            && refused.ends_with("; narrow the query to the measures of one kind of analysis, usually with measure"),
        "{refused}"
    );
    // A name that nothing gives says where it is, of the call, as what a
    // call's columns read alike at every row keys its tables.
    let refused = tables_of(
        "computed_unnamed",
        false,
        &[],
        &["far := v(net(\"out\")) - nowhere"],
        None,
    )
    .unwrap_err();
    assert_eq!(
        refused,
        "call t/0/m/0: look:1:74: nothing is named nowhere here"
    );
}

#[test]
fn a_computed_column_of_the_bias_point_is_of_its_one_row() {
    let columns = [
        "v(net(\"out\"))",
        "power := -v(net(\"out\")) * i(source(\"VDD\"))",
    ];
    let (row, _, directory) = capture_of("bias_computed", true, &columns).unwrap();
    assert_eq!(row.file.as_deref(), Some("plots/0.arrow"));
    assert_eq!(
        values_of(&directory, "0.arrow"),
        [
            ("v(out)".to_string(), "V".to_string(), 0.9),
            ("power".to_string(), "V*A".to_string(), -0.9 * -1e-3),
        ]
    );
    // Where the operating point wasn't found, a computed column's value is
    // a placeholder too.
    let (_, _, directory) = capture_of("bias_computed_unfound", false, &columns).unwrap();
    let values = values_of(&directory, "0.arrow");
    assert_eq!(values[1].0, "power");
    assert!(values.iter().all(|(_, _, value)| value.is_nan()));
}

/// The plots' rows of `columns` of two calls of one stored plot, the first
/// simulated at a supply of 0.9 of the nominal and the second at the
/// nominal, as one session answers both where its deck reads no supply,
/// through one map of the files that the query's calls wrote; and the
/// directory of the plots' tables.
fn two_supplies(
    name: &str,
    columns: &[&str],
    bias: bool,
) -> (Vec<Option<String>>, std::path::PathBuf) {
    let (stored, root) = if bias {
        captured(name, true)
    } else {
        stored(name, false)
    };
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let columns = columns_of(columns);
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
        keys: Vec::new(),
    };
    let mut named = HashMap::new();
    let mut found = Vec::new();
    for (id, supply) in [("t/0/m/0", 0.9), ("t/1/m/0", 1.0)] {
        let call = Call {
            id: id.to_string(),
            simulated: Condition {
                supply_scale: supply,
                ..Condition::default()
            },
            ..call()
        };
        let reading = Reading {
            call: &call.id,
            condition: &call.simulated,
            own: false,
            entry: None,
            stage: 0,
            place: 0,
            simulated: &simulated,
            columns: &columns,
            context: &BySupply,
            window: None,
            pins: &NO_PINS,
        };
        if bias {
            let (row, _) = reading
                .capture(&stored, &mut files, &mut named, "q", "DUT")
                .expect("the capture");
            found.push(row.file);
        } else {
            let rows = reading
                .plots(&stored, &mut files, &mut named, "q")
                .expect("the plots");
            found.extend(rows.into_iter().map(|row| row.file));
        }
    }
    (found, directory)
}

#[test]
fn calls_of_one_stored_plot_share_its_table_only_where_their_columns_read_alike() {
    // Of one session at two supplies, a column of the condition's supply
    // has two tables, each of its call's supply.
    let (files, directory) = two_supplies(
        "shared_by_supply",
        &["normalized := v(net(\"out\")) / vdd"],
        false,
    );
    assert_eq!(
        files,
        [
            Some("plots/0.arrow".to_string()),
            Some("plots/1.arrow".to_string())
        ]
    );
    let outs = [0.0, 1e-10, 2e-10, 3e-10, 4e-10];
    for (file, vdd) in [("0.arrow", 3.3 * 0.9), ("1.arrow", 3.3)] {
        let written = written(&directory, file);
        assert_eq!(written[1].0, "normalized");
        assert_eq!(
            written[1].3,
            outs.iter().map(|out| out / vdd).collect::<Vec<_>>()
        );
    }
    // A column that reads no value of a call's condition is one table.
    let (files, _) = two_supplies("shared_alike", &["v(net(\"out\"))"], false);
    assert_eq!(
        files,
        [
            Some("plots/0.arrow".to_string()),
            Some("plots/0.arrow".to_string())
        ]
    );
    // And of the bias point alike.
    let (files, directory) = two_supplies(
        "shared_capture_by_supply",
        &["normalized := v(net(\"out\")) / vdd"],
        true,
    );
    assert_eq!(
        files,
        [
            Some("plots/0.arrow".to_string()),
            Some("plots/1.arrow".to_string())
        ]
    );
    assert_eq!(values_of(&directory, "0.arrow")[0].2, 0.9 / (3.3 * 0.9));
    assert_eq!(values_of(&directory, "1.arrow")[0].2, 0.9 / 3.3);
}

#[test]
fn a_columns_name_repeats_no_axis_of_its_plot() {
    // The format's check refuses a label of an axis's name; the tables hold
    // it of a plot's own axis.
    let refused =
        tables_of("axis_named", false, &[], &["time := v(net(\"out\"))"], None).unwrap_err();
    assert_eq!(
        refused,
        "call t/0/m/0's simulation 0 of stage 0's tran plot's axis is named time, as is a column of it: label it otherwise"
    );
}

#[test]
fn a_computed_column_of_an_activity_is_of_its_stored_entrys_rows() {
    // Of the terms that its stored entry publishes, the ground's 0 V among
    // them, over its transient's rows, real, and of its capture's one row
    // (proposals/done/looks.md, step 13).
    let columns = [
        "drop := v(net(\"DUT/tail\")) - v(net(\"DUT/vss\"))",
        "power := v(term(\"DUT/M1.d\")) * i(term(\"DUT/M1.d\"))",
    ];
    let (rows, directory) =
        activity_read("activity_computed", &columns, |reading, stored, files| {
            reading.plots(stored, files, &mut HashMap::new(), "q")
        });
    assert_eq!(rows.expect("the plots").len(), 1);
    let found = written(&directory, "0.arrow");
    assert_eq!(
        found
            .iter()
            .map(|(name, kind, unit, values, imaginary)| (
                name.as_str(),
                kind.as_str(),
                unit.as_str(),
                values.clone(),
                imaginary.is_some()
            ))
            .collect::<Vec<_>>(),
        [
            ("time", "time", "s", vec![0.0, 1e-9, 2e-9], false),
            ("drop", "computed", "V", vec![0.5, 0.4, 0.3], false),
            (
                "power",
                "computed",
                "V*A",
                vec![0.9 * 1e-6, 0.8 * -2e-6, 0.7 * 3e-6],
                false
            ),
        ]
    );
    let (found, directory) = activity_read(
        "activity_computed_capture",
        &columns,
        |reading, stored, files| reading.capture(stored, files, &mut HashMap::new(), "q", "DUT"),
    );
    found.expect("the capture");
    assert_eq!(
        values_of(&directory, "0.arrow"),
        [
            ("drop".to_string(), "V".to_string(), 0.5),
            ("power".to_string(), "V*A".to_string(), 0.9 * 1e-6),
        ]
    );
}

/// ngspice's words of the abort, as the tests give them.
const ABORTED: &str = "doAnalyses: TRAN:  Timestep too small; time = 2e-09, timestep = 1.25e-22";

/// The stored plots of two calls in one session, `shared`: `t/0/m/0`'s
/// transient, which aborted after 2 ns, its three rows stored, and its AC
/// analysis, which followed it and which ngspice never wrote; and
/// `t/1/m/0`'s transient, whose analysis followed the abort too, of 0 to 4
/// ns.
fn failed_stored(name: &str) -> (Stored, std::path::PathBuf) {
    use preparation_rust_proto::ledare::spec::{PreparedInvocation, Simulated as History};
    use stages_testing::{Failing, file};

    let times = [0.0, 1e-9, 2e-9];
    let outs: Vec<f64> = times.iter().map(|time| time / 10.0).collect();
    let whole = [0.0, 1e-9, 2e-9, 3e-9, 4e-9];
    let root = scratch(name);
    let mut pool = Pool::new(&root);
    let abort = file(0, 0, "tran");
    pool.stage(
        simulations(&[
            ("t/0/m/0", fixture(), simulation(&[tran(), ac()], &[])),
            ("t/1/m/0", fixture(), simulation(&[tran()], &[])),
        ]),
        vec![
            Session {
                name: Some("shared".to_string()),
                plots: vec![
                    Some(Ok(Plot::real(
                        "tran",
                        &[("time", &times), ("v(out)", &outs)],
                    ))),
                    None,
                ],
                failed: vec![
                    Failing::aborted(0, ABORTED),
                    Failing::after(1, &abort, ABORTED),
                ],
                ..Default::default()
            },
            Session {
                name: Some("shared".to_string()),
                failed: vec![Failing::after(0, &abort, ABORTED)],
                ..Session::of(vec![Plot::real(
                    "tran",
                    &[("time", &whole), ("v(out)", &whole)],
                )])
            },
        ],
    );
    let invocation = |id: &str, position: u32| PreparedInvocation {
        id: id.to_string(),
        complete: true,
        stages: 1,
        history: vec![History {
            stage: 0,
            simulations: vec![position],
            ..Default::default()
        }],
        ..Default::default()
    };
    (
        Stored {
            invocations: BTreeMap::from([
                ("t/0/m/0".to_string(), invocation("t/0/m/0", 0)),
                ("t/1/m/0".to_string(), invocation("t/1/m/0", 1)),
            ]),
            stages: pool.stages(),
            extracted: BTreeMap::new(),
        },
        root,
    )
}

/// A row of `plots.arrow` as the failure's tests read it: its role, its
/// rows, what became of its analysis and its file.
type Outcome = (&'static str, usize, &'static str, Option<String>);

/// The rows of `plots.arrow` of the failed call `t/0/m/0`'s simulation, of
/// `columns` within `window`, and the directory of the tables that they
/// name.
fn failed_tables(
    name: &str,
    columns: &[&str],
    window: Option<Window>,
) -> (Vec<Outcome>, std::path::PathBuf) {
    let (stored, root) = failed_stored(name);
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let columns = columns_of(columns);
    let reading = Reading {
        call: "t/0/m/0",
        condition: &call.simulated,
        entry: None,
        own: false,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        context: &Plain,
        window,
        pins: &NO_PINS,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
        keys: Vec::new(),
    };
    let rows = reading
        .plots(&stored, &mut files, &mut HashMap::new(), "q")
        .expect("the plots")
        .into_iter()
        .map(|row| (row.role, row.rows, row.outcome, row.file))
        .collect();
    (rows, root)
}

/// The rows of `failed_tables`.
fn failed_rows(name: &str, columns: &[&str], window: Option<Window>) -> Vec<Outcome> {
    failed_tables(name, columns, window).0
}

/// A call whose transient aborted and whose AC analysis followed it: each
/// plot's row says what became of its analysis and holds the rows that were
/// stored, the transient's within the window, none where the abort came
/// before its start and no window outside what was stored refused, and the
/// AC analysis's, which ngspice never wrote, none.
#[test]
fn a_failed_calls_plots_hold_what_was_stored_and_say_what_became_of_each() {
    let out = ["v(net(\"out\"))"];
    assert_eq!(
        failed_rows("failed_whole", &out, None),
        [
            ("tran", 3, "aborted", Some("plots/0.arrow".to_string())),
            ("ac", 0, "failed after", None),
        ]
    );
    // From the last row at or before 1.5 ns to the last that was stored,
    // where a completed plot would be refused past it.
    assert_eq!(
        failed_rows("failed_window", &out, seconds(1.5e-9, 3e-9))[0],
        ("tran", 2, "aborted", Some("plots/0.arrow".to_string()))
    );
    // A window after the abort keeps no row, and writes no table.
    assert_eq!(
        failed_rows("failed_after_window", &out, seconds(3e-9, 4e-9))[0],
        ("tran", 0, "aborted", None)
    );
    // Without columns, the rows alone.
    assert_eq!(
        failed_rows("failed_bare", &[], None),
        [
            ("tran", 3, "aborted", None),
            ("ac", 0, "failed after", None)
        ]
    );
    // The transient's table holds the rows that were stored, and is marked
    // as its stored plot is, which the plots' reader refuses unless asked
    // for.
    let (_, root) = failed_tables("failed_table", &out, None);
    let path = root.join("plots").join("0.arrow");
    // SAFETY: the test's own file, which nothing else writes.
    assert!(unsafe { Waveforms::open(&path) }.is_err());
    // SAFETY: as above.
    let table = unsafe { Waveforms::open_as_stored(&path) }.expect("the transient's table");
    assert_eq!(table.failed(), Some("aborted"));
    assert_eq!(table.points(), 3);
    let names: Vec<&str> = table.vectors().iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["time", "v(out)"]);
}

/// A call is `aborted` where an analysis of its simulations is, with
/// ngspice's words and the log's tail, and `failed after` where its
/// analyses only followed an abort, naming the abort's plot, another
/// call's here, by its session and its file; `calls.arrow` says so, and
/// a call that completed is `measured`.
#[test]
fn a_calls_status_says_what_failed_of_it() {
    let (failing, _root) = failed_stored("failed_status");
    let history = |id: &str| failing.invocations[id].history.clone();
    let aborted = call_failure(&failing, &history("t/0/m/0"))
        .expect("read")
        .expect("aborted");
    assert_eq!(
        aborted,
        CallFailure {
            aborted: true,
            words: ABORTED.to_string(),
            log: format!("ngspice: {ABORTED}"),
            abort: None,
        }
    );
    let after = call_failure(&failing, &history("t/1/m/0"))
        .expect("read")
        .expect("failed after");
    assert_eq!(
        after,
        CallFailure {
            aborted: false,
            words: ABORTED.to_string(),
            log: format!("ngspice: {ABORTED}"),
            abort: Some("shared/0_0_tran.arrow".to_string()),
        }
    );
    let (completed, _) = stored("completed_status", false);
    let history_of = History {
        simulations: vec![0],
        ..Default::default()
    };
    assert_eq!(call_failure(&completed, &[history_of]), Ok(None));
    // `calls.arrow`'s columns of the three.
    let call = call();
    let mut rows = vec![
        CallRow::of_call(
            "q",
            &call,
            false,
            false,
            Some("refused, as of the extraction".to_string()),
        ),
        CallRow::of_call(
            "q",
            &call,
            false,
            false,
            Some("refused, as of the extraction".to_string()),
        ),
        CallRow::of_call("q", &call, false, false, None),
        CallRow::of_call(
            "q",
            &call,
            false,
            false,
            Some("the type refused it".to_string()),
        ),
    ];
    rows[0].failed = Some(aborted);
    rows[1].failed = Some(after);
    let table = calls_table(&rows).expect("calls.arrow");
    let column = |name: &str| {
        table
            .columns
            .iter()
            .find(|column| column.name == name)
            .unwrap_or_else(|| panic!("a column {name}"))
            .values
            .clone()
    };
    let strings = |values: &[Option<&str>]| {
        Values::Strings(
            values
                .iter()
                .map(|value| value.map(str::to_string))
                .collect(),
        )
    };
    assert_eq!(
        column("status"),
        strings(&[
            Some("aborted"),
            Some("failed after"),
            Some("measured"),
            Some("refused")
        ])
    );
    assert_eq!(
        column("error"),
        strings(&[
            Some(ABORTED),
            Some(ABORTED),
            None,
            Some("the type refused it")
        ])
    );
    let log = format!("ngspice: {ABORTED}");
    assert_eq!(
        column("log"),
        strings(&[Some(&log), Some(&log), None, None])
    );
    assert_eq!(
        column("abort"),
        strings(&[None, Some("shared/0_0_tran.arrow"), None, None])
    );
}

/// A call of a simulation that breaks a loop, of one AC analysis run twice,
/// its series run's plot `series`, its shunt run's `shunt`, each none where
/// ngspice wrote none, its session recording `failed`; and its plots' rows
/// of `columns` within `window`, `(role, rows, outcome, file)`.
fn broken_rows(
    name: &str,
    series: Option<Plot>,
    shunt: Option<Plot>,
    failed: Vec<spec_runner::results::Failed>,
    columns: &[&str],
    window: Option<Window>,
) -> Vec<Outcome> {
    let root = scratch(name);
    let mut pool = Pool::new(&root);
    let mut planned = simulation(&[ac()], &[]);
    planned.broken = vec!["DUT/M1.g".to_string()];
    pool.stage(
        simulations(&[("t/0/m/0", fixture(), planned)]),
        vec![Session {
            plots: vec![series.map(Ok)],
            ..Default::default()
        }],
    );
    let directory = pool.directory(stages_testing::ORDINARY, 0).join("s0_0");
    if let Some(shunt) = shunt {
        shunt.write(&directory.join("0_0_shunt.arrow"));
    }
    pool.compiled_mut()[0].simulations[0]
        .outputs
        .as_option_mut()
        .expect("its outputs")
        .shunt = "0_0_shunt.arrow".to_string();
    pool.record(stages_testing::ORDINARY, 0, "s0_0", &failed);
    let stored = Stored {
        invocations: BTreeMap::new(),
        stages: pool.stages(),
        extracted: BTreeMap::new(),
    };
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let columns = columns_of(columns);
    let reading = Reading {
        call: "t/0/m/0",
        condition: &call.simulated,
        entry: None,
        own: false,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        context: &Plain,
        window,
        pins: &NO_PINS,
    };
    let plots = root.join("plots");
    std::fs::create_dir_all(&plots).expect("the plots' directory");
    let mut files = Files {
        directory: &plots,
        next: 0,
        keys: Vec::new(),
    };
    reading
        .plots(&stored, &mut files, &mut HashMap::new(), "q")
        .expect("the plots")
        .into_iter()
        .map(|row| (row.role, row.rows, row.outcome, row.file))
        .collect()
}

/// An AC run of `out` at `frequencies`.
fn ac_run(frequencies: &[f64]) -> Plot {
    let axis: Vec<(f64, f64)> = frequencies.iter().map(|f| (*f, 0.0)).collect();
    let out: Vec<(f64, f64)> = frequencies.iter().map(|f| (f / 10.0, 1.0)).collect();
    Plot::complex("ac", &[("frequency", &axis), ("v(out)", &out)])
}

/// A simulation that breaks a loop has two plots of its AC analysis, its
/// series run's, `ac`, and its shunt run's, `shunt`, which the walk gives
/// both, each with what became of its own run and what it stored, the
/// shunt run's windowed as an AC plot: where the series run aborted, the
/// shunt run followed it, its plot never written; where the series run
/// completed and the shunt run aborted, each says so, and the call is
/// aborted of the shunt run's abort.
#[test]
fn a_breaks_two_runs_keep_their_own_outcomes() {
    use spec_runner::results::{Failed, Fate};

    let failed = |file: &str, fate: Fate| Failed {
        plots: vec![file.to_string()],
        fate,
        words: ABORTED.to_string(),
        log: String::new(),
    };
    let after = Fate::After {
        abort: vec!["0_0_ac.arrow".to_string()],
    };
    let out = ["v(net(\"out\"))"];
    assert_eq!(
        broken_rows(
            "broken_series",
            Some(ac_run(&[1.0, 10.0, 100.0])),
            None,
            vec![
                failed("0_0_ac.arrow", Fate::Aborted),
                failed("0_0_shunt.arrow", after),
            ],
            &out,
            None,
        ),
        [
            ("ac", 3, "aborted", Some("plots/0.arrow".to_string())),
            ("shunt", 0, "failed after", None),
        ]
    );
    // Each run's 0.1 Hz lies before the row at or before the window's
    // start, so each plot keeps one row fewer than it stored.
    let hertz = Some(Window {
        start: 5.0,
        stop: 500.0,
        axis: Axis::Frequency,
    });
    assert_eq!(
        broken_rows(
            "broken_shunt",
            Some(ac_run(&[0.1, 1.0, 10.0, 100.0, 1000.0])),
            Some(ac_run(&[0.1, 1.0, 10.0])),
            vec![failed("0_0_shunt.arrow", Fate::Aborted)],
            &out,
            hertz,
        ),
        [
            ("ac", 4, "completed", Some("plots/0.arrow".to_string())),
            ("shunt", 2, "aborted", Some("plots/1.arrow".to_string())),
        ]
    );
    // Both completed, both read whole, without a window.
    let both = broken_rows(
        "broken_whole",
        Some(ac_run(&[1.0, 10.0])),
        Some(ac_run(&[1.0, 10.0])),
        Vec::new(),
        &[],
        None,
    );
    assert_eq!(
        both,
        [
            ("ac", 2, "completed", None),
            ("shunt", 2, "completed", None)
        ]
    );
}

/// A look's own save on a plot that is cut short (steps 9 and 11): the
/// pool's transient, which saves `DUT/tail` beside the type's vectors,
/// aborted after 2 ns, its three rows stored. The save is read by its own
/// binding as of a completed plot, and its table, with a computed column of
/// it, holds the rows that were stored within the window, which isn't
/// refused past them; the row says the analysis aborted.
#[test]
fn a_looks_save_on_a_cut_short_plot_holds_the_rows_that_were_stored() {
    use stages_testing::Failing;

    let times = [0.0, 1e-9, 2e-9];
    let outs: Vec<f64> = times.iter().map(|time| time / 10.0).collect();
    let tails: Vec<f64> = times.iter().map(|time| time / 5.0).collect();
    let root = scratch("saved_cut_short");
    let mut pool = Pool::new(&root);
    let mut planned = simulation(&[tran()], &[]);
    planned.saves = vec!["DUT/tail".to_string()];
    pool.stage(
        simulations(&[("t/0/m/0", fixture(), planned)]),
        vec![Session {
            failed: vec![Failing::aborted(0, ABORTED)],
            ..Session::of(vec![Plot::real(
                "tran",
                &[("time", &times), ("v(DUT/tail)", &tails), ("v(out)", &outs)],
            )])
        }],
    );
    let stored = Stored {
        invocations: BTreeMap::new(),
        stages: pool.stages(),
        extracted: BTreeMap::new(),
    };
    let simulated = stored.stages.simulated(0, 0).expect("the simulation");
    let call = call();
    let columns = columns_of(&[
        "v(net(\"DUT/tail\"))",
        "drop := v(net(\"DUT/tail\")) - v(net(\"out\"))",
    ]);
    let reading = Reading {
        call: &call.id,
        condition: &call.simulated,
        entry: None,
        own: true,
        stage: 0,
        place: 0,
        simulated: &simulated,
        columns: &columns,
        context: &Plain,
        window: seconds(0.5e-9, 4e-9),
        pins: &NO_PINS,
    };
    let directory = root.join("plots");
    std::fs::create_dir_all(&directory).expect("the plots' directory");
    let mut files = Files {
        directory: &directory,
        next: 0,
        keys: Vec::new(),
    };
    let rows: Vec<Outcome> = reading
        .plots(&stored, &mut files, &mut HashMap::new(), "q")
        .expect("the plots")
        .into_iter()
        .map(|row| (row.role, row.rows, row.outcome, row.file))
        .collect();
    assert_eq!(
        rows,
        [("tran", 3, "aborted", Some("plots/0.arrow".to_string()))]
    );
    // SAFETY: the test's own file, which nothing modifies while it is read.
    let table =
        unsafe { Waveforms::open_as_stored(&directory.join("0.arrow")) }.expect("the plot's table");
    assert_eq!(table.failed(), Some("aborted"));
    let names: Vec<&str> = table.vectors().iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["time", "v(DUT/tail)", "drop"]);
    let column = |name: &str| -> Vec<f64> {
        let index = names.iter().position(|found| *found == name).expect(name);
        match table.vector(index).expect("its values") {
            Vectors::Real(series) => series.to_vec(),
            Vectors::Complex { .. } => panic!("{name} is complex"),
        }
    };
    assert_eq!(column("v(DUT/tail)"), tails);
    let drop: Vec<f64> = tails.iter().zip(&outs).map(|(t, o)| t - o).collect();
    assert_eq!(column("drop"), drop);
}
