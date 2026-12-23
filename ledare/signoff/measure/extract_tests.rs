// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! extract.rs's tests, on plots of vectors given by their labels: an
//! analysis's vectors as a type's `Result` reads them, a simulation's
//! analyses read from a pool's stages as the PDK's programs would write
//! them (stages_testing.rs), each reader's whole result, and each refusal
//! by its words; and raw files, as ngspice writes them, as their reader
//! reads them. They replace operating_point_test.py's
//! direct reads, entering_test.py's periods, and channels_test.py's
//! `PartsTest` and `ChannelsTest`.

use std::path::PathBuf;

use buffa::MessageField;
use circuit_rust_proto::ledare::{Device, PdkResistor, Polarity, device, module, port};
use index_rust_proto::ledare::sim::{Bindings, Vectors};
use raw_plot::Vector;
use signoff_readings::{Class, Dict, Failure, Raised};
use spec_decode::compile;
use spec_decode::results::Unread;
use spec_decode::stages::Session;
use stages_testing::{Plot, Pool, Session as Made, ac, op, simulation, simulations, tran};

use super::{
    Analysis, Channel, Channels, Columns, Mapped, Names, Place, Recipe, Rows, Terminals,
    Unreadable, by_device, channel_recipes, channel_vector, channels_of, first_value,
    metered_current_columns_with_mode, metered_currents, metered_currents_with_mode,
    metered_voltages, passive_values, period, read_currents, read_plots, read_voltages,
    session_analyses, session_plots, stored_rows, wired_currents,
};
use crate::extracted::{Extraction, PORTS};
use crate::testing::{
    analysis, analysis_of, bench, dc, divided, drawn, fed, ground, instance, mirror, module,
    names_of, nested, nmos, package, port, pulsed, unit, vsource, wrapped,
};
use crate::transform::{Metering, Under, flat_devices};

/// Each device's terminals' values, by device and terminal, in the order
/// given.
fn terminals<T: Clone>(given: &[(&str, &[(&str, T)])]) -> Terminals<T> {
    given
        .iter()
        .map(|(device, values)| {
            let values: Dict<String, T> = values
                .iter()
                .map(|(terminal, value)| (terminal.to_string(), value.clone()))
                .collect();
            (device.to_string(), values)
        })
        .collect()
}

/// An analysis's vectors are its plot's by their labels, a later vector of
/// a label in an earlier one's place, each label once in the order of its
/// first; the swept variable is the first label's; a net inside instances
/// is found by the label that its binding gives it; the ground is zeros;
/// and a vector that the results lack, or that the simulation doesn't
/// bind, is refused, naming those that they have, sorted.
#[test]
fn an_analysis_reads_its_vectors_as_the_pythons_result() {
    let found = analysis(
        "tran",
        &[
            ("time", &[0.0, 1.0]),
            ("v(DUT/X1/mid)", &[0.5, 0.25]),
            ("v(out)", &[1.0, 2.0]),
            ("time", &[5.0, 6.0]),
            ("v(out)", &[3.0, 4.0]),
        ],
    );
    assert_eq!(found.names(), ["time", "v(DUT/X1/mid)", "v(out)"]);
    assert_eq!(found.x(), Ok(vec![5.0, 6.0]));
    assert_eq!(found.v("out", &[]), Ok(Vector::Real(vec![3.0, 4.0])));
    assert_eq!(
        found.v("mid", &["DUT".to_string(), "X1".to_string()]),
        Ok(Vector::Real(vec![0.5, 0.25]))
    );
    assert_eq!(found.v("gnd", &[]), Ok(Vector::Real(vec![0.0, 0.0])));
    assert_eq!(found.scalar_v("out", &[]), Ok(3.0));
    assert_eq!(
        found.i("VDD"),
        Err(Raised::new(
            Class::KeyError,
            "no vector 'i(VDD)' in the results (they have: time, v(DUT/X1/mid), v(out)); \
             nets inside instances must be named in the simulation's probes"
        ))
    );
    assert_eq!(
        found.v("OUT", &[]),
        Err(Raised::new(
            Class::KeyError,
            "no vector 'v(OUT)' in the results (they have: time, v(DUT/X1/mid), v(out)); \
             nets inside instances must be named in the simulation's probes"
        ))
    );
    // A net inside instances that the simulation doesn't bind is named by
    // its path's label, a dotted net's dot its own.
    assert_eq!(
        found.v("M1.d", &["DUT".to_string(), "X2".to_string()]),
        Err(Raised::new(
            Class::KeyError,
            "no vector 'v(DUT/X2/M1.d)' in the results (they have: time, v(DUT/X1/mid), v(out)); \
             nets inside instances must be named in the simulation's probes"
        ))
    );
    let empty = analysis("op", &[("v(a)", &[])]);
    assert_eq!(
        empty.scalar_v("a", &[]),
        Err(Raised::new(
            Class::IndexError,
            "index 0 is out of bounds for axis 0 with size 0"
        ))
    );
}

/// A directory of the test's own.
fn scratch(name: &str) -> PathBuf {
    let base = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let path = base.join(format!("extract_tests-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    path
}

/// A testbench of a net `a` driven by a voltage source `VDD`, and its
/// ground `gnd`, which bind `v(a)` and `i(VDD)`.
fn fixture() -> compile::Fixture {
    compile::Fixture {
        testbench: MessageField::some(package(
            "tb",
            vec![module(
                "tb",
                module::Kind::TESTBENCH,
                vec![ground("gnd")],
                &["a", "gnd"],
                vec![],
                vec![vsource("VDD", "a", "gnd", dc(1.0))],
            )],
        )),
        ..Default::default()
    }
}

/// A pool of one stage of one simulation of the fixture, of `analyses`,
/// simulated in `session`, in the test's directory `name`.
fn pool_of(name: &str, analyses: &[compile::analysis::Kind], session: Made) -> Pool {
    let mut pool = Pool::new(&scratch(name));
    pool.stage(
        simulations(&[("t", fixture(), simulation(analyses, &[]))]),
        vec![session],
    );
    pool
}

/// The analyses of the first simulation of `pool`'s first stage, held by
/// `verify`.
fn analyses_of(
    pool: &Pool,
    verify: impl FnOnce(&Session) -> Result<(), Raised>,
) -> Result<Vec<Analysis>, Unreadable> {
    let stages = pool.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    session_analyses(&stages, &simulated, verify)
}

/// A verifier that holds nothing.
fn unchecked(_: &Session) -> Result<(), Raised> {
    Ok(())
}

/// An operating point of `v(a)` and `i(VDD)`.
fn point(volts: f64, amperes: f64) -> Plot {
    Plot::real("op", &[("v(a)", &[volts]), ("i(VDD)", &[amperes])])
}

/// A simulation's analyses are its session's plots, each the file that its
/// stage's index names, of its analysis's role; a session that the results
/// don't have, an analysis whose plot the session lacks or whose plot is of
/// another role, and a simulation whose analyses and plots don't pair are
/// each refused as the Python's `data_of` refused them.
#[test]
fn a_sessions_analyses_are_read_from_its_result() {
    let found = analyses_of(
        &pool_of("sessions", &[op()], Made::of(vec![point(1.5, -2e-3)])),
        unchecked,
    )
    .expect("the analyses");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].scalar_v("a", &[]), Ok(1.5));
    assert_eq!(found[0].scalar_i("VDD"), Ok(-2e-3));
    let raised = |words: &str| Err(Unreadable::Raised(Raised::new(Class::ValueError, words)));
    assert_eq!(
        analyses_of(
            &pool_of("missing", &[op(), ac()], Made::of(vec![point(1.5, -2e-3)])),
            unchecked
        ),
        raised("missing analysis 0_1_ac.arrow in k0_0")
    );
    assert_eq!(
        analyses_of(
            &pool_of("other", &[tran()], Made::of(vec![point(1.5, -2e-3)])),
            unchecked
        ),
        raised("invalid analysis 0_0_tran.arrow in k0_0")
    );
    let mut unpaired = pool_of("unpaired", &[op()], Made::of(vec![point(1.5, -2e-3)]));
    unpaired.compiled_mut()[0].simulations[0]
        .outputs
        .as_option_mut()
        .expect("its outputs")
        .analyses
        .clear();
    assert_eq!(
        analyses_of(&unpaired, unchecked),
        raised("invalid session analysis metadata")
    );
    let mut absent = pool_of("absent", &[op()], Made::of(vec![point(1.5, -2e-3)]));
    absent.compiled_mut()[0].members[0].session = "d2".to_string();
    assert_eq!(
        analyses_of(&absent, unchecked),
        Err(Unreadable::Unread(Unread::Data(
            "missing simulation result k0_0".to_string()
        )))
    );
}

/// A plot's file of no bytes holds no plot, as a raw file of none, and is
/// refused as one was, a ValueError of an invalid analysis; any other file
/// that the reader refuses is a RawFileError in the reader's words.
#[test]
fn a_plot_of_no_bytes_is_no_plot_and_another_refused_file_a_raw_file_error() {
    let file = |bytes: &[u8]| Made {
        plots: vec![Some(Err(bytes.to_vec()))],
        ..Default::default()
    };
    assert_eq!(
        analyses_of(&pool_of("no_bytes", &[op()], file(b"")), unchecked),
        Err(Unreadable::Raised(Raised::new(
            Class::ValueError,
            "invalid analysis 0_0_op.arrow in k0_0"
        )))
    );
    assert_eq!(
        analyses_of(
            &pool_of("corrupt", &[op()], file(b"not a raw file")),
            unchecked
        ),
        Err(Unreadable::Raised(Raised::new(
            Class::RawFileError,
            "0_0_op.arrow of s0_0 doesn't read as a plot: the file is 14 bytes, too short for \
             an Arrow file: cut short?"
        )))
    );
}

/// A plot that repeats a label is read by its last vector of that label,
/// as rawfile.py's reader read a name: each analysis's values of `v(a)`
/// and of `i(VDD)` are those of the last column of the label.
#[test]
fn a_sessions_analysis_reads_the_last_vector_of_a_repeated_name() {
    let plot = Plot::real(
        "op",
        &[
            ("v(a)", &[1.5]),
            ("i(VDD)", &[-2e-3]),
            ("v(a)", &[2.5]),
            ("i(VDD)", &[-4e-3]),
        ],
    );
    let found = analyses_of(
        &pool_of("repeated", &[op()], Made::of(vec![plot])),
        unchecked,
    )
    .expect("the analyses");
    assert_eq!(found[0].scalar_v("a", &[]), Ok(2.5));
    assert_eq!(found[0].scalar_i("VDD"), Ok(-4e-3));
}

/// The verifier is given the session that is decoded before anything of it
/// is decoded: what it raises is the reading's error, so that a session
/// that its simulator simulated otherwise is never read, though its plot
/// wouldn't read either.
#[test]
fn a_sessions_result_is_held_before_it_is_decoded() {
    let mut pool = Pool::new(&scratch("held"));
    pool.stage(
        simulations(&[
            ("t", fixture(), simulation(&[op()], &[])),
            ("t", fixture(), simulation(&[op()], &[])),
        ]),
        vec![
            Made::of(vec![point(1.0, 0.0)]),
            Made {
                plots: vec![Some(Err(b"not a raw file".to_vec()))],
                ..Default::default()
            },
        ],
    );
    let stages = pool.stages();
    let (first, second) = (
        stages.simulated(0, 0).expect("placed"),
        stages.simulated(0, 1).expect("placed"),
    );
    let mut seen: Vec<String> = Vec::new();
    let mut verify = |session: &Session| {
        seen.push(session.name().to_string());
        Ok(())
    };
    let found = session_analyses(&stages, &first, &mut verify).expect("the analyses");
    assert_eq!(found[0].scalar_v("a", &[]), Ok(1.0));
    let bad = Raised::new(Class::ValueError, "ngspice simulated another stress");
    assert_eq!(
        session_analyses(&stages, &second, |session| {
            verify(session)?;
            Err(bad.clone())
        }),
        Err(Unreadable::Raised(bad.clone()))
    );
    assert_eq!(seen, ["s0_0", "s0_1"]);
    // Unheld, its plot is refused: its file isn't one that a solve program
    // writes, a RawFileError as a raw plot that didn't parse was, in the
    // reader's words, which name no path.
    assert_eq!(
        session_analyses(&stages, &second, unchecked),
        Err(Unreadable::Raised(Raised::new(
            Class::RawFileError,
            "1_0_op.arrow of s0_1 doesn't read as a plot: the file is 14 bytes, too short for \
             an Arrow file: cut short?"
        )))
    );
}

/// A complex plot's values are Python's `re + 1j * im`: a real part's
/// negative zero beside a positive imaginary zero reads as a positive
/// zero, beside a negative one stays negative, and an infinite imaginary
/// part makes the real part NaN; a real plot's values are its own.
#[test]
fn a_complex_plots_values_are_the_pythons() {
    let given: Vec<(&str, Vec<(f64, f64)>)> = vec![
        (
            "frequency",
            vec![(-0.0, 0.0), (-0.0, -0.0), (1.0, f64::INFINITY), (2.0, -3.0)],
        ),
        (
            "v(a)",
            vec![(0.0, -0.0), (-1.0, 0.0), (0.5, 0.25), (-0.0, 1.0)],
        ),
    ];
    let given: Vec<(String, Vec<(f64, f64)>)> = given
        .into_iter()
        .map(|(label, values)| (label.to_string(), values))
        .collect();
    let found = analysis_of("ac", &given, true);
    let x = found.x().expect("the frequencies");
    let bits: Vec<u64> = x.iter().map(|v| v.to_bits()).collect();
    assert_eq!(bits[..2], [0.0f64.to_bits(), (-0.0f64).to_bits()]);
    assert!(x[2].is_nan());
    assert_eq!(x[3], 2.0);
    let Ok(Vector::Complex(values)) = found.v("a", &[]) else {
        panic!("a complex vector");
    };
    let bits: Vec<(u64, u64)> = values
        .iter()
        .map(|(re, im)| (re.to_bits(), im.to_bits()))
        .collect();
    assert_eq!(
        bits,
        [
            (0.0f64.to_bits(), 0.0f64.to_bits()),
            ((-1.0f64).to_bits(), 0.0f64.to_bits()),
            (0.5f64.to_bits(), 0.25f64.to_bits()),
            (0.0f64.to_bits(), 1.0f64.to_bits()),
        ]
    );
    let real = analysis("op", &[("v(a)", &[-0.0])]);
    assert_eq!(real.v("a", &[]), Ok(Vector::Real(vec![-0.0])));
    assert_eq!(
        real.scalar_v("a", &[]).map(f64::to_bits),
        Ok((-0.0f64).to_bits())
    );
}

/// A raw file that doesn't read is refused in the words of rawfile.py's: its
/// header's fields as a dict where it lacks a count, by their stripped
/// keys, a later one of a key in an earlier one's place; a variable's line
/// that names none as Python writes a str; and its other errors.
#[test]
fn a_raw_file_that_doesnt_read_is_refused_in_the_pythons_words() {
    let header = |lines: &str| format!("{lines}Binary:\n").into_bytes();
    let refused = |words: &str| Err(Raised::new(Class::RawFileError, words));
    assert_eq!(
        read_plots(&header(
            "Title: * t\nPlotname:  Op \nTitle: again\nNo. Variables: 1\n"
        )),
        refused("bad header: {'Title': 'again', 'Plotname': 'Op', 'No. Variables': '1'}")
    );
    assert_eq!(
        read_plots(&header(
            "No. Variables: x\nNo. Points: 1\nVariables:\n\t0\ttime\ttime\n"
        )),
        refused("bad header: {'No. Variables': 'x', 'No. Points': '1', 'Variables': ''}")
    );
    assert_eq!(
        read_plots(&header(
            "No. Variables: 1\nNo. Points: 1\nVariables:\n\t0's\n"
        )),
        refused("bad variable line '\\t0\\'s'")
    );
    assert_eq!(
        read_plots(&header(
            "No. Variables: 2\nNo. Points: 1\nVariables:\n\t0\ttime\ttime\n"
        )),
        refused("expected 2 variables, found 1")
    );
    assert_eq!(
        read_plots(&header(
            "No. Variables: 1\nNo. Points: 1\nVariables:\n\t0\ttime\ttime\n"
        )),
        refused("truncated data")
    );
    assert_eq!(read_plots(b"Title: t"), refused("unterminated header"));
    assert_eq!(
        read_plots(b"Values:\n"),
        refused("ASCII raw files are not supported")
    );
    // A count of points whose data the file can't hold, however large, is
    // refused as truncated, as the Python refuses it, before anything is
    // allocated: 2^61 - 1 points of a real variable, whose bytes are past
    // what a usize holds once the header's are added; 2^62 points of three
    // variables, whose product with the variables' bytes is past a usize;
    // and a count past 2^128.
    let variables = |count: usize| -> String {
        (0..count)
            .map(|index| format!("\t{index}\tv{index}\tvoltage\n"))
            .collect()
    };
    for (count, points) in [
        (1, "2305843009213693951".to_string()),
        (3, "4611686018427387904".to_string()),
        (1, format!("1{}", "0".repeat(40))),
    ] {
        let found = read_plots(&header(&format!(
            "No. Variables: {count}\nNo. Points: {points}\nVariables:\n{}",
            variables(count)
        )));
        assert_eq!(found, refused("truncated data"), "{count} by {points}");
    }
    // A count of variables past 2^128, which its lines don't make, as
    // Python writes the int; and no points, of data none.
    assert_eq!(
        read_plots(&header(&format!(
            "No. Variables: 0_{}\nNo. Points: 1\nVariables:\n{}",
            "9".repeat(40),
            variables(1)
        ))),
        refused(&format!("expected {} variables, found 1", "9".repeat(40)))
    );
    // Headers that ngspice never writes, each refused clearly, never read
    // past the file: a count of points that the Python's reading makes
    // none, its key's `\x1c` stripped, where `raw_plot`'s reading keeps the
    // huge count before it, whose data it would end past a usize; a
    // negative count, which `raw_plot` refuses as no count; and a count of
    // 5,000 digits, past the Python's 4,300.
    assert_eq!(
        read_plots(&header(&format!(
            "No. Variables: 1\nNo. Points: 2305843009213693951\nNo. Points\x1c: 0\n\
             Variables:\n{}",
            variables(1)
        ))),
        refused("truncated data")
    );
    assert_eq!(
        read_plots(&header(&format!(
            "No. Variables: 1\nNo. Points: -5\nVariables:\n{}",
            variables(1)
        ))),
        refused(
            "bad header: [(\"No. Variables\", \"1\"), (\"No. Points\", \"-5\"), \
             (\"Variables\", \"\")]"
        )
    );
    assert_eq!(
        read_plots(&header(&format!(
            "No. Variables: 1\nNo. Points: 1{}\nVariables:\n{}",
            "0".repeat(4999),
            variables(1)
        ))),
        refused("truncated data")
    );
    let empty = read_plots(&header(&format!(
        "Plotname: Op\nNo. Variables: 1\nNo. Points: 0\nVariables:\n{}",
        variables(1)
    )))
    .expect("a plot of no points");
    assert_eq!(empty[0].points, 0);
}

/// Replaces operating_point_test.py's
/// `DeviceCurrentsTest.test_a_mirrors_currents`, of its reading: each
/// device's terminal's current is what flows out of its held source,
/// negated, so that no current read is a positive zero where the Python
/// read a negative one; and its voltage its held net's. Named as in the
/// flat netlist, inside an instance too.
#[test]
fn a_mirrors_currents_and_voltages_are_read_off_its_held_devices() {
    let result = analysis(
        "op",
        &[
            ("i(V0_d)", &[-10e-6]),
            ("i(V0_g)", &[0.0]),
            ("i(V0_s)", &[10e-6]),
            ("i(V0_b)", &[0.0]),
            ("i(V1_d)", &[-20e-6]),
            ("i(V1_g)", &[0.0]),
            ("i(V1_s)", &[20e-6]),
            ("i(V1_b)", &[-1e-15]),
            ("v(n0_d)", &[0.75]),
            ("v(n0_g)", &[0.75]),
            ("v(n0_s)", &[0.0]),
            ("v(n0_b)", &[0.0]),
            ("v(n1_d)", &[1.65]),
            ("v(n1_g)", &[0.75]),
            ("v(n1_s)", &[0.0]),
            ("v(n1_b)", &[0.0]),
        ],
    );
    for (dut, prefix) in [(mirror(), ""), (wrapped(), "XX1.")] {
        let m1 = format!("{prefix}M1");
        let m2 = format!("{prefix}M2");
        let currents = read_currents(&fed(&dut), &dut, &result).expect("the currents");
        assert_eq!(
            currents,
            terminals(&[
                (
                    &m1,
                    &[("d", 10e-6), ("g", -0.0), ("s", -10e-6), ("b", -0.0)]
                ),
                (
                    &m2,
                    &[("d", 20e-6), ("g", -0.0), ("s", -20e-6), ("b", 1e-15)]
                ),
            ])
        );
        let gate = currents.get(&m1).and_then(|t| t.get(&"g".to_string()));
        assert_eq!(gate.map(|g| g.to_bits()), Some((-0.0f64).to_bits()));
        assert_eq!(
            read_voltages(&fed(&dut), &dut, &result),
            Ok(terminals(&[
                (&m1, &[("d", 0.75), ("g", 0.75), ("s", 0.0), ("b", 0.0)]),
                (&m2, &[("d", 1.65), ("g", 0.75), ("s", 0.0), ("b", 0.0)]),
            ]))
        );
    }
}

/// Replaces operating_point_test.py's
/// `MeteredTest.test_a_transient_of_the_devices_placed_in_the_bench`, of
/// its reading: each terminal's current over the transient is its 0 V
/// source's, into the device, and its voltage the circuit net on the
/// source's other side (`flat_net`, or 0 V for ground), of each device of
/// the block at every level, named as in its flat netlist.
#[test]
fn a_metered_transients_currents_and_voltages() {
    let v_iin = vec![1.2, 0.8];
    let v_mid = vec![0.6, 0.4];
    let v_gnd = vec![0.0, 0.0];
    let mut vectors: Vec<(String, Vec<f64>)> = vec![
        ("time".to_string(), vec![0.0, 1e-9]),
        ("v(iin)".to_string(), v_iin.clone()),
        ("v(DUT.X1.mid)".to_string(), v_mid.clone()),
    ];
    let mut currents = Vec::new();
    for k in 0..2 {
        let mut amperes = Vec::new();
        for (t, terminal) in ["d", "g", "s", "b"].into_iter().enumerate() {
            let at = (10 * k + t) as f64;
            let current = vec![at * 1e-6, -at * 1e-6];
            vectors.push((format!("i(VMETERED{k}_{terminal})"), current.clone()));
            amperes.push((terminal, current));
        }
        currents.push(amperes);
    }
    let voltages = vec![
        vec![
            ("d", v_iin.clone()),
            ("g", v_iin.clone()),
            ("s", v_mid.clone()),
            ("b", v_gnd.clone()),
        ],
        vec![
            ("d", v_mid.clone()),
            ("g", v_mid.clone()),
            ("s", v_gnd.clone()),
            ("b", v_gnd.clone()),
        ],
    ];
    let given: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    let result = analysis("tran", &given);
    let named = |values: &[Vec<(&str, Vec<f64>)>]| {
        terminals(&[
            ("XX1.M1", values[0].as_slice()),
            ("XX1.M2", values[1].as_slice()),
        ])
    };
    let (bench, dut) = (pulsed(false), nested());
    assert_eq!(
        metered_currents(&bench, &dut, &result),
        Ok(named(&currents))
    );
    assert_eq!(
        metered_voltages(&bench, &dut, &result),
        Ok(named(&voltages))
    );
}

/// Replaces channels_test.py's
/// `PartsTest.test_a_metered_devices_channel_vector`: by its metered
/// instance, the one vector that its simulation's bindings give its kept
/// channel current; never the tenth's for the first; refused where it keeps
/// none or its binding is several vectors, as a cell of two MOSFETs gives.
/// (`PartsTest`'s other case, the channels' deck, is the compile program's.)
#[test]
fn a_metered_devices_channel_vector() {
    let names = names_of(&[
        "METERED1[channel_current]",
        "METERED10[channel_current]",
        "METERED2[channel_current]",
    ]);
    assert_eq!(channel_vector(&names, 1), Ok("METERED1[channel_current]"));
    assert_eq!(channel_vector(&names, 10), Ok("METERED10[channel_current]"));
    assert_eq!(channel_vector(&names, 2), Ok("METERED2[channel_current]"));
    let refused = |words: &str| Err(Raised::new(Class::ChannelsError, words));
    assert_eq!(
        channel_vector(&names, 3),
        refused("the metered device 3 has 0 channel currents, not one: none")
    );
    // A kept device of two MOSFETs, bound to two vectors.
    let vector = |device: &str| vector_rust_proto::ledare::sim::Vector {
        quantity: "channel_current".to_string(),
        path: vec!["METERED6".to_string(), device.to_string()],
        kind: "current".to_string(),
        unit: "A".to_string(),
        ..Default::default()
    };
    let bindings = Bindings {
        kept: vec![Vectors {
            vectors: vec![vector("m0"), vector("m1")],
            ..Default::default()
        }],
        ..Default::default()
    };
    let two = Names::bound(&bindings, &[vec!["METERED6".to_string()]]).expect("the names");
    assert_eq!(
        channel_vector(&two, 6),
        refused(
            "the metered device 6 has 2 channel currents, not one: METERED6/m0[channel_current], \
             METERED6/m1[channel_current]"
        )
    );
}

/// The inverter of channels_test.py's made-up transient: an NMOS, MN, and a
/// PMOS, MP, between y and the rails, and its bench, the input held.
fn inverter() -> (
    circuit_rust_proto::ledare::Package,
    circuit_rust_proto::ledare::Package,
) {
    let pmos = Device {
        name: "MP".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(
            circuit_rust_proto::ledare::Mosfet {
                d: "y".to_string(),
                g: "a".to_string(),
                s: "vdd".to_string(),
                b: "vdd".to_string(),
                ..unit(Polarity::PMOS)
            },
        ))),
        ..Default::default()
    };
    let dut = package(
        "inv",
        vec![module(
            "inv",
            module::Kind::MANUFACTURABLE,
            vec![
                port("a", port::Direction::INPUT, port::Role::SIGNAL),
                port("y", port::Direction::OUTPUT, port::Role::SIGNAL),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                ground("vss"),
            ],
            &["a", "vdd", "vss", "y"],
            vec![],
            vec![nmos("MN", ["y", "a", "vss", "vss"], 1), pmos],
        )],
    );
    let held = bench(
        "midway",
        &dut,
        &["a", "gnd", "vdd", "y"],
        vec![instance(
            "DUT",
            "inv",
            &[("a", "a"), ("y", "y"), ("vdd", "vdd"), ("vss", "gnd")],
        )],
        vec![
            vsource("VDD", "vdd", "gnd", dc(3.3)),
            vsource("VA", "a", "gnd", dc(1.65)),
        ],
    );
    (held, dut)
}

/// A made-up transient of the metered inverter, at three times 1 ns apart,
/// as channels_test.py's `_inverter_result` makes it: y at `vds` and vdd at
/// `2 * vds` at the second time (0 V at the others), so MN has V_DS = +vds
/// against ground and MP has V_DS = -vds against vdd; the currents into
/// each device's drain and source, `terminals`, at the second time, signed
/// by polarity, none at the others; and its static drain current there
/// `drain`, 0 at the others.
fn inverter_result(vds: f64, terminals: (f64, f64), drain: f64) -> Analysis {
    let mut vectors: Vec<(String, Vec<f64>)> = vec![
        ("time".to_string(), vec![0.0, 1e-9, 2e-9]),
        ("v(y)".to_string(), vec![0.0, vds, 0.0]),
        ("v(a)".to_string(), vec![0.0; 3]),
        ("v(vdd)".to_string(), vec![0.0, 2.0 * vds, 0.0]),
    ];
    for (k, sign) in [(0, 1.0), (1, -1.0)] {
        vectors.push((
            format!("i(VMETERED{k}_d)"),
            vec![0.0, sign * terminals.0, 0.0],
        ));
        vectors.push((
            format!("i(VMETERED{k}_s)"),
            vec![0.0, sign * terminals.1, 0.0],
        ));
        for terminal in ["g", "b"] {
            vectors.push((format!("i(VMETERED{k}_{terminal})"), vec![0.0; 3]));
        }
        vectors.push((
            format!("METERED{k}[channel_current]"),
            vec![0.0, drain, 0.0],
        ));
    }
    let given: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    analysis("tran", &given)
}

/// The channels of `inverter_result`, MN's and MP's, as `channels_of`
/// reads them, and each one's drain's and source's terminal currents at the
/// second time, as `metered_currents` reads them of the same transient.
fn channels_read(vds: f64, terminals: (f64, f64), drain: f64) -> (Channels, Vec<(f64, f64)>) {
    let result = inverter_result(vds, terminals, drain);
    let (held, dut) = inverter();
    let channels = channels_of(&held, &dut, &result, 0.0, 2e-9).expect("the channels");
    let currents = metered_currents(&held, &dut, &result).expect("the terminals' currents");
    let at = |device: &str, terminal: &str| {
        currents
            .get(&device.to_string())
            .and_then(|t| t.get(&terminal.to_string()))
            .expect("a terminal's current")[1]
    };
    let terminal = ["MN", "MP"]
        .into_iter()
        .map(|device| (at(device, "d"), at(device, "s")))
        .collect();
    (channels, terminal)
}

/// The channels that channels_test.py's `_assert_as_handed` holds:
/// at 0, 1 and 2 ns, y at 3 V and vdd at 6 V at the second time (0 V at the
/// others), so MN has V_DS = +3 V (source on ground, 0 V) and MP has
/// V_DS = -3 V (source on vdd, 6 V), and each channel's current `drain`
/// there, signed by its V_DS.
fn as_handed(drain: f64) -> Channels {
    Channels {
        times: vec![0.0, 1e-9, 2e-9],
        channels: [
            (
                "MN".to_string(),
                Channel {
                    amperes: vec![0.0, drain, 0.0],
                    drain_volts: vec![0.0, 3.0, 0.0],
                    source_volts: vec![0.0; 3],
                },
            ),
            (
                "MP".to_string(),
                Channel {
                    amperes: vec![0.0, -drain, 0.0],
                    drain_volts: vec![0.0, 3.0, 0.0],
                    source_volts: vec![0.0, 6.0, 0.0],
                },
            ),
        ]
        .into_iter()
        .collect(),
    }
}

/// Replaces channels_test.py's
/// `ChannelsTest.test_an_off_device_whose_terminals_carry_its_capacitances_reads_none`:
/// 2 uA into its drain and out of its source, which the terminals' reading
/// would take for its channel's, at 3 V; its static drain current is none,
/// and so is its channel's, the PMOS's a negative zero, its V_DS's sign
/// times none.
#[test]
fn an_off_device_whose_terminals_carry_its_capacitances_reads_none() {
    let (read, terminals) = channels_read(3.0, (2e-6, -2e-6), 0.0);
    assert_eq!(read, as_handed(0.0));
    assert_eq!(terminals, [(2e-6, -2e-6), (-2e-6, 2e-6)]);
    let mp = read.channels.get(&"MP".to_string()).expect("MP");
    assert_eq!(mp.amperes[1].to_bits(), (-0.0f64).to_bits());
}

/// Replaces channels_test.py's
/// `ChannelsTest.test_a_conducting_device_whose_source_charges_a_capacitance_reads_it`:
/// 20 uA through its channel, and 30 uA into its source's capacitance, so
/// that 20 uA enters its drain and 10 uA its source, which the terminals'
/// reading would take for none; its static drain current is 20 uA, signed
/// by its V_DS: from the drain to the source of the NMOS, back of the PMOS.
#[test]
fn a_conducting_device_whose_source_charges_a_capacitance_reads_it() {
    let (read, terminals) = channels_read(3.0, (2e-5, 1e-5), 2e-5);
    assert_eq!(read, as_handed(2e-5));
    assert_eq!(terminals, [(2e-5, 1e-5), (-2e-5, -1e-5)]);
    // The static drain current is a magnitude, which its sign doesn't
    // change.
    assert_eq!(channels_read(3.0, (2e-5, 1e-5), -2e-5).0, as_handed(2e-5));
}

/// A channel whose vector the results lack is refused before its
/// terminals' voltages are read, as channels.py looked it up first.
#[test]
fn a_channel_without_its_vector_is_refused() {
    let given: Vec<(String, Vec<f64>)> = vec![
        ("time".to_string(), vec![0.0, 1.0]),
        ("v(y)".to_string(), vec![0.0, 0.0]),
        ("v(a)".to_string(), vec![0.0, 0.0]),
        ("v(vdd)".to_string(), vec![0.0, 0.0]),
    ];
    let named: Vec<(&str, &[f64])> = given
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    let (held, dut) = inverter();
    assert_eq!(
        channels_of(&held, &dut, &analysis("tran", &named), 0.0, 1.0),
        Err(Failure::Raised(Raised::new(
            Class::ChannelsError,
            "the metered device 0 has 0 channel currents, not one: none"
        )))
    );
}

/// One device's terminals' waveforms.
fn series(given: &[(&str, Vec<f64>)]) -> Dict<String, Dict<String, Vec<f64>>> {
    let values: Dict<String, Vec<f64>> = given
        .iter()
        .map(|(terminal, values)| (terminal.to_string(), values.clone()))
        .collect();
    std::iter::once(("M1".to_string(), values)).collect()
}

/// Replaces entering_test.py's
/// `EnteringTest.test_a_period_outside_the_transient`: a period within
/// the transient is its times from its start; one that starts before it,
/// ends after it or is empty is the check's error.
#[test]
fn a_period_outside_the_transient() {
    let times = [0.0, 1e-9, 2e-9];
    let zeros = series(&[("d", vec![0.0; 3])]);
    let (found, _) = period(&times, &zeros, 1e-9, 2e-9).expect("the period");
    assert_eq!(found, [1e-9, 2e-9]);
    for (start, stop, said) in [
        (-1e-9, 2e-9, "-1e-09 s to 2e-09 s"),
        (1e-9, 3e-9, "1e-09 s to 3e-09 s"),
        (2e-9, 2e-9, "2e-09 s to 2e-09 s"),
    ] {
        assert_eq!(
            period(&times, &zeros, start, stop),
            Err(Failure::Reported(format!(
                "the period from {said} isn't within the transient's 0 s to 2e-09 s"
            )))
        );
    }
    // Its end a billionth past the transient's last time, which rounds.
    assert!(period(&times, &zeros, 1e-9, 2e-9 * (1.0 + 1e-9)).is_ok());
    assert_eq!(
        period(&[], &zeros, 0.0, 1.0),
        Err(Failure::Raised(Raised::new(
            Class::IndexError,
            "index 0 is out of bounds for axis 0 with size 0"
        )))
    );
}

/// Replaces entering_test.py's
/// `PartsTest.test_a_period_interpolated_at_its_start`: the period's values
/// from its start, each interpolated there, to the transient's last time.
#[test]
fn a_period_interpolated_at_its_start() {
    let found = period(
        &[0.0, 1.0, 2.0],
        &series(&[("d", vec![0.0, 2.0, 4.0]), ("s", vec![1.0, 1.0, -1.0])]),
        0.5,
        2.0,
    );
    assert_eq!(
        found,
        Ok((
            vec![0.5, 1.0, 2.0],
            series(&[("d", vec![1.0, 2.0, 4.0]), ("s", vec![1.0, 1.0, -1.0])])
        ))
    );
}

/// The interpolation at a period's start, from its definition: at a time
/// of the transient, that time's value, its sign of zero too, the last of
/// several values there; between two times, the left value and the slope
/// times the distance from it, so that a segment of negative zeros gives a
/// positive one; past the last time, within the period's tolerance, the
/// last value; and values that aren't the times' are refused.
#[test]
fn a_periods_start_is_interpolated_by_its_definition() {
    let at = |times: &[f64], values: Vec<f64>, start: f64| -> f64 {
        let (_, kept) =
            period(times, &series(&[("d", values)]), start, start + 0.5).expect("the period");
        kept.get(&"M1".to_string())
            .and_then(|t| t.get(&"d".to_string()))
            .expect("d")[0]
    };
    assert_eq!(
        at(&[0.0, 1.0], vec![-0.0, -0.0], 0.0).to_bits(),
        (-0.0f64).to_bits()
    );
    assert_eq!(
        at(&[0.0, 1.0], vec![-0.0, -0.0], 0.25).to_bits(),
        0.0f64.to_bits()
    );
    assert_eq!(
        at(&[0.0, 1.0, 1.0, 2.0], vec![0.0, 1.0, 5.0, 7.0], 1.0),
        5.0
    );
    assert_eq!(at(&[0.0, 1.0, 3.0], vec![0.0, 1.0, 2.0], 2.0), 1.5);
    // Of an infinite sample beside a finite one, the infinite one; of two
    // equal infinities, that one; of opposite ones, or a NaN, NaN; at a
    // sample, its own; as NumPy's `interp` gives them.
    let inf = f64::INFINITY;
    for (values, between, at_start) in [
        (vec![inf, 1.0], inf, inf),
        (vec![1.0, inf], inf, 1.0),
        (vec![-inf, 1.0], -inf, -inf),
        (vec![1.0, -inf], -inf, 1.0),
        (vec![inf, inf], inf, inf),
        (vec![-inf, -inf], -inf, -inf),
        (vec![inf, -inf], f64::NAN, inf),
        (vec![-inf, inf], f64::NAN, -inf),
        (vec![f64::NAN, 1.0], f64::NAN, f64::NAN),
        (vec![1.0, f64::NAN], f64::NAN, 1.0),
        (vec![1e308, -1e308], -inf, 1e308),
    ] {
        for (start, expected) in [(0.5, between), (0.0, at_start)] {
            let found = at(&[0.0, 1.0], values.clone(), start);
            assert!(
                found == expected || (found.is_nan() && expected.is_nan()),
                "{values:?} at {start}: {found}"
            );
        }
    }
    let last = 1.0;
    let found = period(
        &[0.0, last],
        &series(&[("d", vec![3.0, 4.0])]),
        last * (1.0 + 1e-10),
        last * (1.0 + 5e-10),
    );
    assert_eq!(
        found,
        Ok((vec![last * (1.0 + 1e-10)], series(&[("d", vec![4.0])])))
    );
    assert_eq!(
        period(&[0.0, 1.0], &series(&[("d", vec![1.0])]), 0.0, 1.0),
        Err(Failure::Raised(Raised::new(
            Class::ValueError,
            "fp and xp are not of the same length."
        )))
    );
}

/// The two passive units' values: of resistors, 1 V over each source's
/// current, of capacitors, each's AC current's imaginary part over 2π
/// times 1 MHz; refused, as the Python refuses them, for no current, a
/// source that the results lack, and a device that is no resistor or
/// capacitor, after its first source is read.
#[test]
fn a_passive_units_values() {
    let resistor = Device {
        name: "unit".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::default())),
        ..Default::default()
    };
    let capacitor = Device {
        name: "unit".to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::default())),
        ..Default::default()
    };
    let op = analysis("op", &[("i(V1)", &[-1e-3]), ("i(V2)", &[3e-3])]);
    assert_eq!(
        passive_values(&resistor, &op),
        Ok((1000.0, 333.3333333333333))
    );
    let named: Vec<(String, Vec<(f64, f64)>)> = vec![
        ("frequency".to_string(), vec![(1e6, 0.0)]),
        ("i(V1)".to_string(), vec![(1e-9, 6.283185307179586e-06)]),
        ("i(V2)".to_string(), vec![(-1e-9, -6.25e-6)]),
    ];
    let ac = analysis_of("ac", &named, true);
    assert_eq!(
        passive_values(&capacitor, &ac),
        Ok((1e-12, 9.94718394324346e-13))
    );
    let none = analysis("op", &[("i(V1)", &[0.0]), ("i(V2)", &[1.0])]);
    assert_eq!(
        passive_values(&resistor, &none),
        Err(Raised::new(
            Class::ZeroDivisionError,
            "float division by zero"
        ))
    );
    let lacking = analysis("op", &[("i(V1)", &[1.0])]);
    assert_eq!(
        passive_values(&resistor, &lacking),
        Err(Raised::new(
            Class::KeyError,
            "no vector 'i(V2)' in the results (they have: i(V1)); nets inside instances \
             must be named in the simulation's probes"
        ))
    );
    let mosfet = nmos("M1", ["d", "g", "s", "b"], 1);
    assert_eq!(
        passive_values(&mosfet, &op),
        Err(Raised::new(
            Class::ValueError,
            "mosfet has no units to compare"
        ))
    );
    // Its first source read first, as the Python reads it.
    let unread = analysis("op", &[("i(V2)", &[1.0])]);
    assert_eq!(
        passive_values(&mosfet, &unread),
        Err(Raised::new(
            Class::KeyError,
            "no vector 'i(V1)' in the results (they have: i(V2)); nets inside instances \
             must be named in the simulation's probes"
        ))
    );
}

/// The transient plot of `times` and of `v(a)` at them, `values`, in a
/// pool's results directory of its own, `name`, mapped as a period that
/// names its rows reads it (`session_plots`).
fn mapped(name: &str, times: &[f64], values: &[f64]) -> Mapped {
    let plot = Plot::real("tran", &[("time", times), ("v(a)", values)]);
    let pool = pool_of(name, &[tran()], Made::of(vec![plot]));
    let stages = pool.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    session_plots(&stages, &simulated, unchecked)
        .expect("the plots")
        .remove(0)
}

/// The period from `start` to `stop` of `found`'s `v(a)` that names its
/// rows, read whole of them: its times and its series, each its first point
/// and its rows' values; none where its rows aren't a range of the plot.
#[allow(clippy::type_complexity)]
fn named_period(
    found: &Mapped,
    start: f64,
    stop: f64,
) -> Result<Option<(Rows, Vec<f64>, Vec<f64>)>, Failure> {
    let plot = &found.plot;
    let columns = Columns::of(plot, &found.names);
    let time = columns.x()?;
    let column = columns.v("a")?;
    let Some(rows) = stored_rows(plot, time, start, stop)? else {
        return Ok(None);
    };
    let recipe = Recipe::Column(column);
    let first = first_value(plot, time, rows, start, |row| recipe.value(plot, row))?;
    let tail = |column: usize| -> Vec<f64> {
        plot.column_from(column, rows.row)
            .expect("the rows")
            .to_vec()
    };
    let mut times = vec![start];
    times.extend(tail(time));
    let mut values = vec![first];
    values.extend(tail(column));
    Ok(Some((rows, times, values)))
}

/// `period`'s period of the same times and values, held whole, as the
/// readings action wrote every period before.
fn held_period(times: &[f64], values: &[f64], start: f64, stop: f64) -> (Vec<f64>, Vec<f64>) {
    let series = terminals(&[("a", &[("v", values.to_vec())])]);
    let (times, kept) = period(times, &series, start, stop).expect("a period");
    let values = kept
        .get(&"a".to_string())
        .and_then(|a| a.get(&"v".to_string()))
        .expect("its series")
        .clone();
    (times, values)
}

/// `values`' bits.
fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

/// The rows of a period that names them, at their boundaries: of a start
/// at the plot's first time, between two times, at a time that the plot
/// repeats, and at its last time, its stop within the transient's by the
/// tolerance, from the plot's end, none of its rows; of a time that
/// decreases before the start or after it, past it, a range still, as the
/// rows after the start are the rows to the plot's end; and none, the
/// period held whole, where a time decreases to the start or below after
/// one past it, or a time that isn't a number comes after the start or
/// before a time at or before it. Where they are a range, the period that
/// they name, its first point interpolated of the plot's whole time column,
/// ordered or not, is `period`'s of the times and values held whole, bit
/// for bit.
#[test]
fn a_periods_rows_are_a_range_of_its_plot_or_it_is_held_whole() {
    let nan = f64::NAN;
    // Each case's name, its times, its start and its stop, and the rows
    // that it names, its row and its partition point, or none.
    type Case<'a> = (&'a str, &'a [f64], f64, f64, Option<(usize, usize)>);
    let cases: [Case<'_>; 12] = [
        ("first", &[0.0, 1.0, 2.0], 0.0, 2.0, Some((1, 1))),
        ("between", &[0.0, 1.0, 2.0], 0.5, 2.0, Some((1, 1))),
        ("repeated", &[0.0, 1.0, 1.0, 2.0], 1.0, 2.0, Some((3, 3))),
        (
            "last",
            &[0.0, 1.0, 2.0],
            2.0,
            2.0 * (1.0 + 5e-10),
            Some((3, 3)),
        ),
        (
            "decreasing_before",
            &[0.0, 2.0, 1.0, 3.0],
            2.5,
            3.0,
            Some((3, 3)),
        ),
        (
            "decreasing_past",
            &[0.0, 1.0, 3.0, 2.0],
            1.5,
            2.0,
            Some((2, 2)),
        ),
        (
            "unordered_start",
            &[0.0, 3.0, 2.0, 1.0, 4.0],
            3.5,
            4.0,
            Some((4, 4)),
        ),
        ("nan_before", &[0.0, nan, 1.0, 2.0], 0.5, 2.0, Some((2, 1))),
        (
            "decreasing_back",
            &[0.0, 1.0, 3.0, 1.2, 4.0],
            1.5,
            4.0,
            None,
        ),
        ("nan_after", &[0.0, 1.0, nan, 2.0], 0.5, 2.0, None),
        ("nan_between", &[0.0, nan, 0.2, 1.0], 0.5, 1.0, None),
        ("repeated_after", &[0.0, 1.0, 2.0, 1.0, 3.0], 1.5, 3.0, None),
    ];
    for (name, times, start, stop, expected) in cases {
        // Each value distinct, the first a negative zero, so that the first
        // point is the interpolation's of the right rows.
        let values: Vec<f64> = (0..times.len())
            .map(|k| if k == 0 { -0.0 } else { (k * k) as f64 + 0.25 })
            .collect();
        let found = mapped(&format!("rows_{name}"), times, &values);
        let named = named_period(&found, start, stop).expect("within the transient");
        assert_eq!(
            named.as_ref().map(|(rows, _, _)| (rows.row, rows.after)),
            expected,
            "{name}'s rows"
        );
        let (held_times, held_values) = held_period(times, &values, start, stop);
        if let Some((rows, named_times, named_values)) = named {
            assert_eq!(rows.points, times.len(), "{name}");
            assert_eq!(bits(&named_times), bits(&held_times), "{name}'s times");
            // The first point beside a time that isn't a number is a NaN
            // that arithmetic made, whose bits the two calculations needn't
            // share; every other value is the same bits.
            assert_eq!(named_values.len(), held_values.len(), "{name}'s values");
            for (k, (named, held)) in named_values.iter().zip(&held_values).enumerate() {
                assert!(
                    named.to_bits() == held.to_bits() || (named.is_nan() && held.is_nan()),
                    "{name}'s value {k}: {named:?} where held whole it is {held:?}"
                );
            }
        }
    }
    // The period's refusals, `period`'s, before its rows.
    let found = mapped("rows_outside", &[0.0, 1.0, 2.0], &[1.0, 2.0, 3.0]);
    for (start, stop) in [(-1.0, 1.0), (1.0, 1.0), (0.5, 2.0 * (1.0 + 2e-9))] {
        assert_eq!(
            named_period(&found, start, stop),
            Err(Failure::Reported(format!(
                "the period from {} s to {} s isn't within the transient's 0 s to 2 s",
                python_format::format_g(start),
                python_format::format_g(stop)
            )))
        );
    }
    let empty = mapped("rows_empty", &[], &[]);
    assert_eq!(
        named_period(&empty, 0.0, 1.0),
        Err(Failure::Raised(Raised::new(
            Class::IndexError,
            "index 0 is out of bounds for axis 0 with size 0"
        )))
    );
}

/// A period's first point between two samples of which one is infinite or
/// NaN is the interpolation's, as `period`'s: the infinite one, of a finite
/// neighbour; the line's NaN, of opposite infinities or a NaN.
#[test]
fn a_periods_first_point_is_interpolated_as_periods() {
    let times = [0.0, 1.0, 2.0, 3.0];
    for (name, values) in [
        ("left_infinite", [0.0, f64::INFINITY, 2.0, 3.0]),
        ("right_infinite", [0.0, 1.0, f64::NEG_INFINITY, 3.0]),
        ("opposite", [0.0, f64::INFINITY, f64::NEG_INFINITY, 3.0]),
        ("nan", [0.0, 1.0, f64::NAN, 3.0]),
        ("finite", [0.0, 1.0, -7.0, 3.0]),
    ] {
        let found = mapped(&format!("first_{name}"), &times, &values);
        let (_, named_times, named_values) = named_period(&found, 1.25, 3.0)
            .expect("within the transient")
            .expect("a range");
        let (held_times, held_values) = held_period(&times, &values, 1.25, 3.0);
        assert_eq!(bits(&named_times), bits(&held_times), "{name}");
        assert_eq!(bits(&named_values), bits(&held_values), "{name}");
    }
}

/// A channel's current, as its recipe gives it at each row, is its static
/// drain current, a magnitude, signed by its drain's voltage less its
/// source's, as `channels_of` computes it of the series held whole: the
/// channel of each metered device of the inverter read of a mapped plot,
/// its drain above, below and level with its source and a NaN, its first
/// point and each row's, bit for bit.
#[test]
fn a_channels_recipe_is_its_current_signed_by_its_drain_less_its_source() {
    let (bench, dut) = inverter();
    let times = [0.0, 1.0, 2.0, 3.0];
    let row = |values: [f64; 4]| -> Vec<(f64, f64)> { values.iter().map(|v| (*v, 0.0)).collect() };
    let mut vectors = vec![
        ("time".to_string(), row(times)),
        ("v(y)".to_string(), row([1.0, -0.5, 0.0, f64::NAN])),
        ("v(a)".to_string(), row([0.5, 0.5, 0.5, 0.5])),
        ("v(vdd)".to_string(), row([0.5, 0.5, 0.0, f64::NAN])),
    ];
    for k in 0..2 {
        vectors.push((
            format!("METERED{k}[channel_current]"),
            row([-1e-6, 2e-6, -3e-6, 4e-6]),
        ));
    }
    let labels: Vec<&str> = vectors.iter().map(|(label, _)| label.as_str()).collect();
    let names = names_of(&labels);
    let directory = scratch("channel_recipe");
    std::fs::create_dir_all(&directory).expect("a directory");
    let path = directory.join("plot.arrow");
    Plot {
        role: "tran".to_string(),
        complex: false,
        vectors: vectors
            .iter()
            .map(|(label, values)| {
                (
                    label.clone(),
                    stages_testing::kind_of(label).to_string(),
                    values.clone(),
                )
            })
            .collect(),
    }
    .write(&path);
    // SAFETY: the test's own file, which nothing else writes while it reads
    // it.
    let plot = unsafe { waveforms_read::Waveforms::open(&path) }.expect("a plot");
    let columns = Columns::of(&plot, &names);
    let recipes = channel_recipes(&bench, &dut, &columns).expect("the recipes");
    let time = columns.x().expect("the times");
    let (start, stop) = (0.5, 3.0);
    let rows = stored_rows(&plot, time, start, stop)
        .expect("within")
        .expect("a range");
    let held = analysis_of("tran", &vectors, false);
    let channels = channels_of(&bench, &dut, &held, start, stop).expect("the channels");
    assert_eq!(
        recipes.keys().collect::<Vec<_>>(),
        channels.channels.keys().collect::<Vec<_>>()
    );
    // MN's source is on ground (source: None / Recipe::Zero); MP's source is on vdd.
    assert!(matches!(
        recipes.get(&"MN".to_string()).expect("MN"),
        [
            Recipe::Signed {
                drain: Some(_),
                source: None,
                ..
            },
            Recipe::Column(_),
            Recipe::Zero
        ]
    ));
    assert!(matches!(
        recipes.get(&"MP".to_string()).expect("MP"),
        [
            Recipe::Signed {
                drain: Some(_),
                source: Some(_),
                ..
            },
            Recipe::Column(_),
            Recipe::Column(_)
        ]
    ));
    for (device, recipes) in recipes.iter() {
        let channel = channels.channels.get(device).expect("its channel");
        let held = [
            &channel.amperes,
            &channel.drain_volts,
            &channel.source_volts,
        ];
        assert!(matches!(recipes[0], Recipe::Signed { .. }), "{device}");
        for (recipe, held) in recipes.iter().zip(held) {
            let first = first_value(&plot, time, rows, start, |row| recipe.value(&plot, row))
                .expect("its first point");
            let mut series = vec![first];
            for row in rows.row..rows.points {
                series.push(recipe.value(&plot, row).expect("a row"));
            }
            assert_eq!(bits(&series), bits(held), "{device}");
        }
    }
}

/// A session's plots, mapped, are refused as its analyses are, in their
/// words, and named where they are: by the position of the results
/// directory that holds the session in the pool's list, each set's
/// directories in the stages' order, the sets in theirs, the session's
/// directory and the plot's file that the index names, of a member that
/// shares its session another's.
#[test]
fn a_sessions_plots_are_named_where_they_are() {
    let plot = |seconds: f64| Plot::real("tran", &[("time", &[seconds])]);
    let mut pool = Pool::new(&scratch("places"));
    pool.stage(
        simulations(&[
            ("t", fixture(), simulation(&[tran()], &[])),
            ("t", fixture(), simulation(&[tran(), tran()], &[])),
        ]),
        vec![
            Made::of(vec![plot(0.0)]),
            Made {
                set: Some("mismatch".to_string()),
                ..Made::of(vec![plot(1.0), plot(2.0)])
            },
        ],
    );
    pool.stage(
        simulations(&[("t", fixture(), simulation(&[tran()], &[]))]),
        vec![Made::of(vec![plot(3.0)])],
    );
    // The second stage's simulation simulated in the first's session, its
    // plot beside the first's.
    std::fs::copy(
        pool.directory("ordinary", 1)
            .join("s1_0")
            .join("0_0_tran.arrow"),
        pool.directory("ordinary", 0)
            .join("s0_0")
            .join("m1_0.arrow"),
    )
    .expect("copied");
    let mut shared = pool.compiled()[1].clone();
    shared.members[0].stage = 0;
    shared.members[0].session = "s0_0".to_string();
    shared.simulations[0]
        .outputs
        .as_option_mut()
        .expect("its outputs")
        .analyses = vec!["m1_0.arrow".to_string()];
    pool.compiled_mut()[1] = shared;
    let stages = pool.stages();
    let place = |stage: u32, position: u32| {
        let simulated = stages.simulated(stage, position).expect("placed");
        session_plots(&stages, &simulated, unchecked)
            .expect("the plots")
            .into_iter()
            .map(|mapped| mapped.place)
            .collect::<Vec<_>>()
    };
    let at = |results: usize, session: &str, file: &str| Place {
        results,
        session: session.to_string(),
        file: file.to_string(),
    };
    assert_eq!(place(0, 0), [at(0, "s0_0", "0_0_tran.arrow")]);
    // The set of the models that deal mismatch: its directories after the
    // ordinary set's two.
    assert_eq!(
        place(0, 1),
        [
            at(2, "s0_1", "1_0_tran.arrow"),
            at(2, "s0_1", "1_1_tran.arrow")
        ]
    );
    assert_eq!(place(1, 0), [at(0, "s0_0", "m1_0.arrow")]);
    // Its refusals are its analyses', in their words.
    let mut refusing = Pool::new(&scratch("places_refused"));
    refusing.stage(
        simulations(&[
            ("t", fixture(), simulation(&[tran(), ac()], &[])),
            ("t", fixture(), simulation(&[op()], &[])),
            ("t", fixture(), simulation(&[tran()], &[])),
        ]),
        vec![
            Made::of(vec![plot(0.0)]),
            Made::of(vec![plot(0.0)]),
            Made::of(vec![plot(0.0)]),
        ],
    );
    refusing.compiled_mut()[0].members[2].session = "d9".to_string();
    let stages = refusing.stages();
    for position in 0..3 {
        let simulated = stages.simulated(0, position).expect("placed");
        assert_eq!(
            session_plots(&stages, &simulated, unchecked).map(|_| ()),
            session_analyses(&stages, &simulated, unchecked).map(|_| ()),
            "{position}"
        );
        assert!(session_plots(&stages, &simulated, unchecked).is_err());
    }
}

/// Under `Metering::ResistorsOnly`, `metered_currents_with_mode` and
/// `metered_current_columns_with_mode` read only PDK resistors (at their
/// original `flat_devices` indices `k`), returning an empty map for a
/// MOSFET-only block without requiring any `VMETERED*` vectors.
#[test]
fn resistors_only_currents_reads_only_pdk_resistors() {
    // MOSFET-only block with no VMETERED* vectors in the plot.
    let (bench_pkg, dut) = (pulsed(false), nested());
    let voltages_only = analysis(
        "tran",
        &[
            ("time", &[0.0, 1e-9]),
            ("v(iin)", &[1.2, 0.8]),
            ("v(DUT.X1.mid)", &[0.6, 0.4]),
        ],
    );
    assert_eq!(
        metered_currents_with_mode(&bench_pkg, &dut, &voltages_only, Metering::ResistorsOnly),
        Ok(Dict::new())
    );
    assert!(metered_voltages(&bench_pkg, &dut, &voltages_only).is_ok());

    // Mixed MOSFET (k=0) + PdkResistor (k=1): reads VMETERED1_* only.
    let mixed = package(
        "mixed",
        vec![module(
            "mixed",
            module::Kind::MANUFACTURABLE,
            vec![
                port("in", port::Direction::INOUT, port::Role::SIGNAL),
                ground("vss"),
            ],
            &["in", "mid", "vss"],
            vec![],
            vec![
                nmos("M1", ["in", "in", "mid", "vss"], 1),
                Device {
                    name: "R1".to_string(),
                    kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                        a: "mid".to_string(),
                        b: "vss".to_string(),
                        body: "vss".to_string(),
                        cell: "ppolyf_u_1k".to_string(),
                        device_class: "poly_high".to_string(),
                        width_nm: 1000,
                        length_nm: 10000,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
        )],
    );
    let mixed_bench = bench(
        "mixed_bench",
        &mixed,
        &["in", "gnd"],
        vec![instance("DUT", "mixed", &[("in", "in"), ("vss", "gnd")])],
        vec![vsource("VIN", "in", "gnd", dc(1.8))],
    );
    let res_plot = analysis(
        "tran",
        &[
            ("time", &[0.0, 1e-9]),
            ("v(in)", &[1.8, 1.8]),
            ("v(DUT.mid)", &[0.9, 0.9]),
            ("i(VMETERED1_a)", &[1e-4, 2e-4]),
            ("i(VMETERED1_b)", &[-1e-4, -2e-4]),
            ("i(VMETERED1_body)", &[0.0, 0.0]),
        ],
    );
    assert_eq!(
        metered_currents_with_mode(&mixed_bench, &mixed, &res_plot, Metering::ResistorsOnly),
        Ok(terminals(&[(
            "R1",
            &[
                ("a", vec![1e-4, 2e-4]),
                ("b", vec![-1e-4, -2e-4]),
                ("body", vec![0.0, 0.0]),
            ]
        )]))
    );
    // Also verify `metered_current_columns_with_mode` on a mapped Arrow plot.
    let dir = scratch("resistors_only_cols");
    let mut pool = Pool::new(&dir);
    pool.stage(
        simulations(&[("mixed", Default::default(), simulation(&[tran()], &[]))]),
        vec![Made::of(vec![Plot::real(
            "tran",
            &[
                ("time", &[0.0, 1e-9]),
                ("v(in)", &[1.8, 1.8]),
                ("v(DUT.mid)", &[0.9, 0.9]),
                ("i(VMETERED1_a)", &[1e-4, 2e-4]),
                ("i(VMETERED1_b)", &[-1e-4, -2e-4]),
                ("i(VMETERED1_body)", &[0.0, 0.0]),
            ],
        )])],
    );
    let stages = pool.stages();
    let simulated = stages.simulated(0, 0).expect("placed");
    let mapped = session_plots(&stages, &simulated, |_| Ok(())).expect("plots");
    let columns = Columns::of(
        &mapped[0].plot,
        &names_of(&[
            "v(in)",
            "v(DUT.mid)",
            "i(VMETERED1_a)",
            "i(VMETERED1_b)",
            "i(VMETERED1_body)",
        ]),
    );
    assert_eq!(
        metered_current_columns_with_mode(&mixed_bench, &mixed, &columns, Metering::ResistorsOnly),
        Ok(terminals(&[("R1", &[("a", 3), ("b", 4), ("body", 5)])]))
    );
}

/// Of an extraction, each unit has its voltages at its own nodes, and the
/// block's ports theirs in the bench, by a name of no device's; the current into
/// a device's terminal is its units' (`by_device`), and with its wiring's, the
/// share of what charges the net's wiring that is nearest it: into the block at
/// a port of the net, and out of the units on a net inside it, so that each
/// net's currents balance.
#[test]
fn an_extractions_readings_are_of_its_units() {
    let dut = divided();
    let placed = flat_devices(&dut).expect("the block's devices");
    let extracted = Extraction::of(&drawn(), &dut, &placed).expect("the extraction");
    let under = Under {
        circuit: &dut,
        extracted: Some(&extracted),
    };
    let bench = bench(
        "testbench",
        &dut,
        &["gnd", "in"],
        vec![instance("DUT", "divided", &[("iin", "in"), ("vss", "gnd")])],
        vec![vsource("VIN", "in", "gnd", dc(1.8))],
    );
    let result = analysis(
        "tran",
        &[
            ("time", &[0.0]),
            ("v(in)", &[1.8]),
            ("v(DUT.iin)", &[1.8]),
            ("v(DUT.iin.d1)", &[1.7]),
            ("v(DUT.mid)", &[0.4]),
            ("v(DUT.mid.s1)", &[0.3]),
            ("v(DUT.mid.r1)", &[0.2]),
            ("v(DUT.vss)", &[0.125]),
            // Into X0: 3 A at its drain and out at its source; into X1, 5 A.
            // Of the 8 A into mid, the wiring takes 2 A and the resistor 6 A.
            ("i(VMETERED0_d)", &[3.0]),
            ("i(VMETERED0_g)", &[0.0]),
            ("i(VMETERED0_s)", &[-3.0]),
            ("i(VMETERED0_b)", &[0.0]),
            ("i(VMETERED1_d)", &[5.0]),
            ("i(VMETERED1_g)", &[0.0]),
            ("i(VMETERED1_s)", &[-5.0]),
            ("i(VMETERED1_b)", &[0.0]),
            ("i(VMETERED2_a)", &[6.0]),
            ("i(VMETERED2_b)", &[-6.0]),
            ("i(VMETERED2_body)", &[0.0]),
            // Into iin's port, the units' 8 A and 4 A into its wiring; and out
            // of vss's, the resistor's 6 A and 2 A from its wiring.
            ("i(VMETERED_PORT0)", &[12.0]),
            ("i(VMETERED_PORT1)", &[-8.0]),
        ],
    );
    let one = |value: f64| vec![value];
    assert_eq!(
        metered_voltages(&bench, under, &result),
        Ok(terminals(&[
            (
                "M1#X0",
                &[
                    ("d", one(1.7)),
                    ("g", one(1.8)),
                    ("s", one(0.4)),
                    ("b", one(0.125))
                ]
            ),
            (
                "M1#X1",
                &[
                    ("s", one(0.3)),
                    ("g", one(1.8)),
                    ("d", one(1.7)),
                    ("b", one(0.125))
                ]
            ),
            (
                "R1#X2",
                &[("b", one(0.125)), ("a", one(0.2)), ("body", one(0.125))]
            ),
            (PORTS, &[("iin", one(1.8)), ("vss", one(0.0))]),
        ]))
    );
    let summed = by_device(
        metered_currents(&bench, under, &result).expect("the units' currents"),
        |units| units.iter().map(|unit| unit[0]).sum::<f64>(),
    );
    assert_eq!(
        summed,
        terminals(&[
            ("M1", &[("d", 8.0), ("g", 0.0), ("s", -8.0), ("b", 0.0)]),
            ("R1", &[("b", -6.0), ("a", 6.0), ("body", 0.0)]),
        ])
    );
    // iin's 4 A are shared evenly by M1's two gates and drains; mid's 2 A by
    // its capacitance, 4.5 of 8 fF at M1's source; vss's evenly.
    let wired = wired_currents(&dut, &extracted, &result).expect("the currents");
    let of = |device: &str, terminal: &str| {
        let terminals = wired.get(&device.to_string()).expect("the device");
        terminals.get(&terminal.to_string()).expect("its terminal")[0]
    };
    assert_eq!((of("M1", "d"), of("M1", "g")), (10.0, 2.0));
    assert_eq!(of("M1", "s"), -8.0 + 2.0 * 4.5 / 8.0);
    assert_eq!(of("R1", "a"), 6.0 + 2.0 * 3.5 / 8.0);
    assert_eq!(of("M1", "s") + of("R1", "a"), 0.0);
    assert_eq!(
        (of("M1", "b"), of("R1", "b"), of("R1", "body")),
        (-1.0, -6.5, -0.5)
    );
}
