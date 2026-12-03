// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! extract.rs's tests, on raw plots written here as ngspice writes them: an
//! analysis's vectors as a type's `Result` reads them, a session's
//! analyses read from a pool's results, each reader's whole result, and
//! each refusal by its words. They replace operating_point_test.py's
//! direct reads, entering_test.py's periods, and channels_test.py's
//! `PartsTest` and `ChannelsTest`.

use std::path::PathBuf;

use circuit_rust_proto::ledare::{Device, Polarity, device, module, port};
use preparation_rust_proto::ledare::spec::CombinedSession;
use raw_plot::Vector;
use signoff_readings::{Class, Dict, Failure, Raised};
use spec_decode::results::{Results, SessionFiles, Unread};

use super::{
    Analysis, Channel, Channels, Columns, Mapped, Place, PreparedSession, Recipe, Rows, Terminals,
    Unreadable, channel_recipes, channel_vector, channels_of, first_value, metered_currents,
    metered_voltages, passive_values, period, read_currents, read_plots, read_voltages,
    session_analyses, session_plots, stored_rows,
};
use crate::testing::{
    analysis, bench, dc, fed, ground, instance, mirror, module, nested, nmos, package, port,
    pulsed, raw, unit, vsource, wrapped,
};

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

/// An analysis's vectors are its raw plot's by their names in lower case,
/// a later vector of a name in an earlier one's place, each name once in
/// the order of its first; the swept variable is the first name's; a net
/// inside instances is named by their path; the ground is zeros; and a
/// vector that the results lack is refused, naming those that they have,
/// sorted.
#[test]
fn an_analysis_reads_its_vectors_as_the_pythons_result() {
    let found = analysis(
        "Transient Analysis",
        &[
            ("time", &[0.0, 1.0]),
            ("v(xdut.xx1.mid)", &[0.5, 0.25]),
            ("V(Out)", &[1.0, 2.0]),
            ("time", &[5.0, 6.0]),
            ("v(out)", &[3.0, 4.0]),
        ],
    );
    assert_eq!(found.names(), ["time", "v(xdut.xx1.mid)", "v(out)"]);
    assert_eq!(found.x(), Ok(vec![5.0, 6.0]));
    assert_eq!(found.v("OUT", &[]), Ok(Vector::Real(vec![3.0, 4.0])));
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
            "no vector 'i(vVDD)' in the results (they have: time, v(out), v(xdut.xx1.mid)); \
             nets inside instances must be named in the simulation's probes"
        ))
    );
    let empty = analysis("Operating Point", &[("v(a)", &[])]);
    assert_eq!(
        empty.scalar_v("a", &[]),
        Err(Raised::new(
            Class::IndexError,
            "index 0 is out of bounds for axis 0 with size 0"
        ))
    );
}

/// A directory of a pool's results that holds the session `digest`'s files
/// of `outputs`, as the kernel writes them, in the test's temporary
/// directory, named `name`.
fn results_of(name: &str, digest: &str, outputs: &[(&str, &[u8])]) -> PathBuf {
    let base = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let directory = base.join(name);
    session_testing::write_session(&directory.join(digest), digest, outputs);
    directory
}

/// A session of one analysis of `prefix`, seed 7.
fn session(digest: &str, prefixes: &[&str]) -> PreparedSession {
    PreparedSession {
        digest: digest.to_string(),
        seed: 7,
        commands: prefixes.iter().map(|_| "op".to_string()).collect(),
        plot_prefixes: prefixes.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    }
}

/// A verifier that holds nothing.
fn unchecked(_: &SessionFiles) -> Result<(), Raised> {
    Ok(())
}

/// A session's analyses are its result's plots, each one plot whose name
/// starts with its prefix; a result that the results don't have, an
/// analysis that the result lacks or whose plot isn't its prefix's, and a
/// session whose commands and prefixes don't pair are each refused as the
/// Python's `data_of` refused them.
#[test]
fn a_sessions_analyses_are_read_from_its_result() {
    let plot = raw(
        "Operating Point",
        &[("v(a)", vec![(1.5, 0.0)]), ("i(vvdd)", vec![(-2e-3, 0.0)])],
        false,
    );
    let directory = results_of("sessions", "d1", &[("7_0.raw", &plot)]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe { Results::new(vec![directory], vec![], &[]) };
    let found = session_analyses(
        &mut results,
        &session("d1", &["operating point"]),
        unchecked,
    )
    .expect("the analyses");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].scalar_v("a", &[]), Ok(1.5));
    assert_eq!(found[0].scalar_i("vdd"), Ok(-2e-3));
    let raised = |words: &str| Err(Unreadable::Raised(Raised::new(Class::ValueError, words)));
    assert_eq!(
        session_analyses(
            &mut results,
            &session("d1", &["operating point", "ac"]),
            unchecked
        ),
        raised("missing analysis 7_1.raw in d1")
    );
    assert_eq!(
        session_analyses(&mut results, &session("d1", &["transient"]), unchecked),
        raised("invalid analysis 7_0.raw in d1")
    );
    let mut unpaired = session("d1", &["operating point"]);
    unpaired.commands.clear();
    assert_eq!(
        session_analyses(&mut results, &unpaired, unchecked),
        raised("invalid session analysis metadata")
    );
    assert_eq!(
        session_analyses(
            &mut results,
            &session("d2", &["operating point"]),
            unchecked
        ),
        Err(Unreadable::Unread(Unread::Data(
            "missing simulation result d2".to_string()
        )))
    );
}

/// A plot's file of no bytes holds no plot, as a raw file of none, and is
/// refused as one was, a ValueError of an invalid analysis; any other file
/// that the reader refuses is a RawFileError in the reader's words.
#[test]
fn a_plot_of_no_bytes_is_no_plot_and_another_refused_file_a_raw_file_error() {
    let empty = results_of("no_bytes", "d1", &[("7_0.raw", b"")]);
    let corrupt = results_of("corrupt", "d2", &[("7_0.raw", b"not a raw file")]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe { Results::new(vec![empty, corrupt], vec![], &[]) };
    assert_eq!(
        session_analyses(
            &mut results,
            &session("d1", &["operating point"]),
            unchecked
        ),
        Err(Unreadable::Raised(Raised::new(
            Class::ValueError,
            "invalid analysis 7_0.raw in d1"
        )))
    );
    assert_eq!(
        session_analyses(
            &mut results,
            &session("d2", &["operating point"]),
            unchecked
        ),
        Err(Unreadable::Raised(Raised::new(
            Class::RawFileError,
            "7_0.raw of d2 doesn't read as a plot: the file is 14 bytes, too short for an \
             Arrow file: cut short?"
        )))
    );
}

/// A plot that repeats a name is read by its last vector of that name, as
/// rawfile.py's reader read it: each analysis's values of `v(a)` and of
/// `i(vvdd)` are those of the last column of the name.
#[test]
fn a_sessions_analysis_reads_the_last_vector_of_a_repeated_name() {
    let plot = raw(
        "Operating Point",
        &[
            ("v(a)", vec![(1.5, 0.0)]),
            ("i(vvdd)", vec![(-2e-3, 0.0)]),
            ("v(a)", vec![(2.5, 0.0)]),
            ("i(vvdd)", vec![(-4e-3, 0.0)]),
        ],
        false,
    );
    let directory = results_of("repeated", "d1", &[("7_0.raw", &plot)]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe { Results::new(vec![directory], vec![], &[]) };
    let found = session_analyses(
        &mut results,
        &session("d1", &["operating point"]),
        unchecked,
    )
    .expect("the analyses");
    assert_eq!(found[0].scalar_v("a", &[]), Ok(2.5));
    assert_eq!(found[0].scalar_i("vdd"), Ok(-4e-3));
}

/// The verifier is given the result that is decoded, a request's own of a
/// session of several, its outputs under their own names, before anything
/// of it is decoded: what it raises is the reading's error, so that a
/// session that ngspice simulated otherwise is never read, though its plot
/// wouldn't read either.
#[test]
fn a_sessions_result_is_held_before_it_is_decoded() {
    let plot = |volts: f64| raw("Operating Point", &[("v(a)", vec![(volts, 0.0)])], false);
    let directory = results_of(
        "combined",
        "c1",
        &[
            ("m0_7_0.raw", &plot(1.0)),
            ("m1_7_0.raw", b"not a raw file"),
        ],
    );
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe {
        Results::new(
            vec![directory],
            vec![],
            &[CombinedSession {
                digest: "c1".to_string(),
                members: vec!["d1".to_string(), "d2".to_string()],
                ..Default::default()
            }],
        )
    };
    let mut seen: Vec<(String, Vec<String>)> = Vec::new();
    let mut verify = |result: &SessionFiles| {
        seen.push((
            result.digest().to_string(),
            result.names().expect("its outputs' names"),
        ));
        Ok(())
    };
    let found = session_analyses(
        &mut results,
        &session("d1", &["operating point"]),
        &mut verify,
    )
    .expect("the member's analyses");
    assert_eq!(found[0].scalar_v("a", &[]), Ok(1.0));
    let bad = Raised::new(Class::ValueError, "ngspice simulated another stress");
    assert_eq!(
        session_analyses(
            &mut results,
            &session("d2", &["operating point"]),
            |result| {
                verify(result)?;
                Err(bad.clone())
            }
        ),
        Err(Unreadable::Raised(bad.clone()))
    );
    assert_eq!(
        seen,
        [
            ("d1".to_string(), vec!["7_0.raw".to_string()]),
            ("d2".to_string(), vec!["7_0.raw".to_string()]),
        ]
    );
    // Unheld, the member's plot is refused: its file isn't one that the
    // kernel writes, a RawFileError as a raw plot that didn't parse was, in
    // the reader's words, which name no path.
    assert_eq!(
        session_analyses(
            &mut results,
            &session("d2", &["operating point"]),
            unchecked
        ),
        Err(Unreadable::Raised(Raised::new(
            Class::RawFileError,
            "7_0.raw of d2 doesn't read as a plot: the file is 14 bytes, too short for an \
             Arrow file: cut short?"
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
    let mut plots = raw_plot::read(&raw("AC Analysis", &given, true)).expect("a plot");
    let found = Analysis::of(plots.remove(0));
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
    let real = analysis("Operating Point", &[("v(a)", &[-0.0])]);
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
        "Operating Point",
        &[
            ("i(vv0_d)", &[-10e-6]),
            ("i(vv0_g)", &[0.0]),
            ("i(vv0_s)", &[10e-6]),
            ("i(vv0_b)", &[0.0]),
            ("i(vv1_d)", &[-20e-6]),
            ("i(vv1_g)", &[0.0]),
            ("i(vv1_s)", &[20e-6]),
            ("i(vv1_b)", &[-1e-15]),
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
/// source's, into the device, and its voltage the source's net on the
/// device's side, of each device of the block at every level, named as in
/// its flat netlist.
#[test]
fn a_metered_transients_currents_and_voltages() {
    let mut vectors: Vec<(String, Vec<f64>)> = vec![("time".to_string(), vec![0.0, 1e-9])];
    let mut currents = Vec::new();
    let mut voltages = Vec::new();
    for k in 0..2 {
        let mut amperes = Vec::new();
        let mut volts = Vec::new();
        for (t, terminal) in ["d", "g", "s", "b"].into_iter().enumerate() {
            let at = (10 * k + t) as f64;
            let current = vec![at * 1e-6, -at * 1e-6];
            let voltage = vec![at / 10.0, at / 20.0];
            vectors.push((format!("i(vvmetered{k}_{terminal})"), current.clone()));
            vectors.push((format!("v(metered{k}_{terminal})"), voltage.clone()));
            amperes.push((terminal, current));
            volts.push((terminal, voltage));
        }
        currents.push(amperes);
        voltages.push(volts);
    }
    let given: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    let result = analysis("Transient Analysis", &given);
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
/// instance, whatever the cell's device is named, of a subcircuit's cell or
/// a bare device's; never the tenth's for the first; refused where there
/// is none or several. (`PartsTest`'s other case, the channels' deck, is
/// the deck compiler's `device_currents`, step 7a's.)
#[test]
fn a_metered_devices_channel_vector() {
    let names: Vec<String> = [
        "i(@m.xmetered1.m0[id])",
        "i(@m.xmetered1.m0[ibd])",
        "i(@m.xmetered10.msky130_fd_pr__nfet_01v8[id])",
        "i(@mmetered2[id])",
        "@m.xmetered4.m0[id]",
        "i(@m.xmetered5.a[b[id])",
        "i(@m.xmetered5.m0[id]",
        "@m.metered6[id]",
        "i(@mxmetered6.m1[id])",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(channel_vector(&names, 1), Ok("i(@m.xmetered1.m0[id])"));
    assert_eq!(
        channel_vector(&names, 10),
        Ok("i(@m.xmetered10.msky130_fd_pr__nfet_01v8[id])")
    );
    assert_eq!(channel_vector(&names, 2), Ok("i(@mmetered2[id])"));
    assert_eq!(channel_vector(&names, 4), Ok("@m.xmetered4.m0[id]"));
    let refused = |words: &str| Err(Raised::new(Class::ChannelsError, words));
    assert_eq!(
        channel_vector(&names, 3),
        refused("the metered device 3 has 0 channel currents, not one: none")
    );
    // A path with a `[` before the `[id]`, and an `i(` without its `)`.
    assert_eq!(
        channel_vector(&names, 5),
        refused("the metered device 5 has 0 channel currents, not one: none")
    );
    assert_eq!(
        channel_vector(&names, 6),
        refused(
            "the metered device 6 has 2 channel currents, not one: @m.metered6[id], \
             i(@mxmetered6.m1[id])"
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
/// as channels_test.py's `_inverter_result` makes it: each device's V_DS
/// at the second time `vds`, signed by its polarity, 0 V at the others, its
/// source at 0 V; the currents into its drain and its source, `terminals`,
/// at the second time, signed alike, none at the others; and its static
/// drain current there `drain`, 0 at the others, under its subcircuit
/// cell's device, m0.
fn inverter_result(vds: f64, terminals: (f64, f64), drain: f64) -> Analysis {
    let mut vectors: Vec<(String, Vec<f64>)> = vec![("time".to_string(), vec![0.0, 1e-9, 2e-9])];
    for (k, sign) in [(0, 1.0), (1, -1.0)] {
        vectors.push((format!("v(metered{k}_d)"), vec![0.0, sign * vds, 0.0]));
        for terminal in ["g", "s", "b"] {
            vectors.push((format!("v(metered{k}_{terminal})"), vec![0.0; 3]));
        }
        vectors.push((
            format!("i(vvmetered{k}_d)"),
            vec![0.0, sign * terminals.0, 0.0],
        ));
        vectors.push((
            format!("i(vvmetered{k}_s)"),
            vec![0.0, sign * terminals.1, 0.0],
        ));
        for terminal in ["g", "b"] {
            vectors.push((format!("i(vvmetered{k}_{terminal})"), vec![0.0; 3]));
        }
        vectors.push((format!("i(@m.xmetered{k}.m0[id])"), vec![0.0, drain, 0.0]));
    }
    let given: Vec<(&str, &[f64])> = vectors
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    analysis("Transient Analysis", &given)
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
/// at 0, 1 and 2 ns, MN's drain at 3 V at the second time and MP's at
/// -3 V, 0 V at the others, each source at 0 V, and each channel's current
/// `drain` there, signed by its V_DS.
fn as_handed(drain: f64) -> Channels {
    let channel = |sign: f64| Channel {
        amperes: vec![0.0, sign * drain, 0.0],
        drain_volts: vec![0.0, sign * 3.0, 0.0],
        source_volts: vec![0.0; 3],
    };
    Channels {
        times: vec![0.0, 1e-9, 2e-9],
        channels: [
            ("MN".to_string(), channel(1.0)),
            ("MP".to_string(), channel(-1.0)),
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
    let given: Vec<(String, Vec<f64>)> = std::iter::once(("time".to_string(), vec![0.0, 1.0]))
        .chain((0..2).flat_map(|k| {
            ["d", "g", "s", "b"]
                .into_iter()
                .map(move |t| (format!("v(metered{k}_{t})"), vec![0.0, 0.0]))
        }))
        .collect();
    let named: Vec<(&str, &[f64])> = given
        .iter()
        .map(|(name, values)| (name.as_str(), values.as_slice()))
        .collect();
    let (held, dut) = inverter();
    assert_eq!(
        channels_of(
            &held,
            &dut,
            &analysis("Transient Analysis", &named),
            0.0,
            1.0
        ),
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
    let op = analysis(
        "Operating Point",
        &[("i(vv1)", &[-1e-3]), ("i(vv2)", &[3e-3])],
    );
    assert_eq!(
        passive_values(&resistor, &op),
        Ok((1000.0, 333.3333333333333))
    );
    let named: Vec<(String, Vec<(f64, f64)>)> = vec![
        ("frequency".to_string(), vec![(1e6, 0.0)]),
        ("i(vv1)".to_string(), vec![(1e-9, 6.283185307179586e-06)]),
        ("i(vv2)".to_string(), vec![(-1e-9, -6.25e-6)]),
    ];
    let given: Vec<(&str, Vec<(f64, f64)>)> = named
        .iter()
        .map(|(name, values)| (name.as_str(), values.clone()))
        .collect();
    let mut plots = raw_plot::read(&raw("AC Analysis", &given, true)).expect("a plot");
    let ac = Analysis::of(plots.remove(0));
    assert_eq!(
        passive_values(&capacitor, &ac),
        Ok((1e-12, 9.94718394324346e-13))
    );
    let none = analysis("Operating Point", &[("i(vv1)", &[0.0]), ("i(vv2)", &[1.0])]);
    assert_eq!(
        passive_values(&resistor, &none),
        Err(Raised::new(
            Class::ZeroDivisionError,
            "float division by zero"
        ))
    );
    let lacking = analysis("Operating Point", &[("i(vv1)", &[1.0])]);
    assert_eq!(
        passive_values(&resistor, &lacking),
        Err(Raised::new(
            Class::KeyError,
            "no vector 'i(vV2)' in the results (they have: i(vv1)); nets inside instances \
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
    let unread = analysis("Operating Point", &[("i(vv2)", &[1.0])]);
    assert_eq!(
        passive_values(&mosfet, &unread),
        Err(Raised::new(
            Class::KeyError,
            "no vector 'i(vV1)' in the results (they have: i(vv2)); nets inside instances \
             must be named in the simulation's probes"
        ))
    );
}

/// The transient plot of `times` and of `v(a)` at them, `values`, in a
/// pool's results directory of its own, `name`, mapped as a period that
/// names its rows reads it (`session_plots`).
fn mapped(name: &str, times: &[f64], values: &[f64]) -> Mapped {
    let real = |values: &[f64]| -> Vec<(f64, f64)> { values.iter().map(|v| (*v, 0.0)).collect() };
    let plot = raw(
        "Transient Analysis",
        &[("time", real(times)), ("v(a)", real(values))],
        false,
    );
    let directory = results_of(name, "d1", &[("7_0.raw", &plot)]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe { Results::new(vec![directory], vec![], &[]) };
    session_plots(&mut results, &session("d1", &["transient"]), unchecked)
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
    let columns = Columns::of(plot);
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
    let mut vectors = vec![("time".to_string(), row(times))];
    for k in 0..2 {
        for terminal in ["b", "d", "g", "s"] {
            let base = if terminal == "d" { 1.0 } else { 0.5 };
            let volts = [base, base - 1.0, base, f64::NAN];
            vectors.push((format!("v(metered{k}_{terminal})"), row(volts)));
        }
        vectors.push((
            format!("i(@m.xmetered{k}.m0[id])"),
            row([-1e-6, 2e-6, -3e-6, 4e-6]),
        ));
    }
    let named: Vec<(&str, Vec<(f64, f64)>)> = vectors
        .iter()
        .map(|(n, v)| (n.as_str(), v.clone()))
        .collect();
    let plot = raw("Transient Analysis", &named, false);
    let directory = results_of("channel_recipe", "d1", &[("7_0.raw", &plot)]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe { Results::new(vec![directory.clone()], vec![], &[]) };
    let found = session_plots(&mut results, &session("d1", &["transient"]), unchecked)
        .expect("the plots")
        .remove(0);
    let columns = Columns::of(&found.plot);
    let recipes = channel_recipes(&bench, &dut, &columns).expect("the recipes");
    let time = columns.x().expect("the times");
    let (start, stop) = (0.5, 3.0);
    let rows = stored_rows(&found.plot, time, start, stop)
        .expect("within")
        .expect("a range");
    // SAFETY: as above.
    let mut whole = unsafe { Results::new(vec![directory], vec![], &[]) };
    let held = session_analyses(&mut whole, &session("d1", &["transient"]), unchecked)
        .expect("the analyses");
    let channels = channels_of(&bench, &dut, &held[0], start, stop).expect("the channels");
    assert_eq!(
        recipes.keys().collect::<Vec<_>>(),
        channels.channels.keys().collect::<Vec<_>>()
    );
    for (device, recipes) in recipes.iter() {
        let channel = channels.channels.get(device).expect("its channel");
        let held = [
            &channel.amperes,
            &channel.drain_volts,
            &channel.source_volts,
        ];
        assert!(matches!(recipes[0], Recipe::Signed { .. }), "{device}");
        for (recipe, held) in recipes.iter().zip(held) {
            let first = first_value(&found.plot, time, rows, start, |row| {
                recipe.value(&found.plot, row)
            })
            .expect("its first point");
            let mut series = vec![first];
            for row in rows.row..rows.points {
                series.push(recipe.value(&found.plot, row).expect("a row"));
            }
            assert_eq!(bits(&series), bits(held), "{device}");
        }
    }
}

/// A session's plots, mapped, are refused as its analyses are, in their
/// words, and named where they are: by the position of the results
/// directory that holds the session in the pool's list, the PDK models'
/// directories and then those of the models that deal mismatch, and of a
/// member of a session of several, the session's directory and the
/// member's own plot's file, its prefix before it, or the plot that the
/// members share.
#[test]
fn a_sessions_plots_are_named_where_they_are() {
    let plot = |volts: f64| raw("Transient Analysis", &[("time", vec![(volts, 0.0)])], false);
    let first = results_of("places_first", "d0", &[("7_0.raw", &plot(0.0))]);
    let second = results_of(
        "places_second",
        "c1",
        &[("m0_7_0.raw", &plot(1.0)), ("7_1.raw", &plot(2.0))],
    );
    let mismatch = results_of("places_mismatch", "d3", &[("7_0.raw", &plot(3.0))]);
    let combined = CombinedSession {
        digest: "c1".to_string(),
        members: vec!["d1".to_string(), "d2".to_string()],
        shared_outputs: vec!["7_1.raw".to_string()],
        ..Default::default()
    };
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let mut results = unsafe {
        Results::new(
            vec![first, second],
            vec![PathBuf::from("/nonexistent"), mismatch],
            &[combined],
        )
    };
    let place = |results: &mut Results, digest: &str, prefixes: &[&str], mismatch: bool| {
        let mut found = session(digest, prefixes);
        found.mismatch_models = mismatch;
        session_plots(results, &found, unchecked)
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
    assert_eq!(
        place(&mut results, "d0", &["transient"], false),
        [at(0, "d0", "7_0.arrow")]
    );
    assert_eq!(
        place(&mut results, "d1", &["transient", "transient"], false),
        [at(1, "c1", "m0_7_0.arrow"), at(1, "c1", "7_1.arrow")]
    );
    // The models that deal mismatch: their directories after the PDK's.
    assert_eq!(
        place(&mut results, "d3", &["transient"], true),
        [at(3, "d3", "7_0.arrow")]
    );
    // Its refusals are its analyses', in their words.
    for (digest, prefixes) in [
        ("d0", &["transient", "ac"][..]),
        ("d0", &["operating point"][..]),
        ("d9", &["transient"][..]),
    ] {
        let found = session(digest, prefixes);
        assert_eq!(
            session_plots(&mut results, &found, unchecked).map(|_| ()),
            session_analyses(&mut results, &found, unchecked).map(|_| ()),
            "{digest}"
        );
    }
}
