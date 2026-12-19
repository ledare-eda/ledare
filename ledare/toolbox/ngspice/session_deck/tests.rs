// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The session's lookup by a digest's prefix, the deck's placeholders, the
//! command line, the raw files' conversion, of any name, of several plots,
//! of text, cut short, unpadded or torn, and a run's files and deadline,
//! with a stand-in for ngspice.

use std::collections::HashSet;
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use arrow_array::Float64Array;
use arrow_ipc::reader::FileReader;
use buffa::Message;
use index_rust_proto::ledare::sim::{Compiled, Located, Member};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};

use super::find::{Request, requests_directory};
use super::raw::{self, SOURCE_KEY};
use super::run::{Change, Ngspice, OUTPUT, Snapshot, change, run, sha256};
use super::{Bundle, Failure, Lookup, command, filled, list, lookup, model_files, spiceinit};

/// A directory of the test's own, empty.
fn scratch(name: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let directory = base.join(format!("session_deck_{name}"));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn request(digest: &str, set: &str, pool: &str) -> Request {
    Request {
        digest: digest.to_string(),
        path: PathBuf::from(format!("{pool}/{set}_requests_0/{digest}.binpb")),
        pool: PathBuf::from(pool),
        set: set.to_string(),
        stage: 0,
        size: 1,
    }
}

fn digest(start: &str) -> String {
    format!("{start}{}", "0".repeat(64 - start.len()))
}

#[test]
fn a_prefix_of_one_digest_finds_its_session() {
    let requests = [
        request(&digest("ab12"), "ordinary", "a"),
        request(&digest("ab34"), "ordinary", "a"),
        request(&digest("cd"), "mismatch", "a"),
    ];
    assert_eq!(lookup(&requests, "ab1"), Ok(&requests[0]));
    assert_eq!(lookup(&requests, "c"), Ok(&requests[2]));
    assert_eq!(lookup(&requests, &digest("ab34")), Ok(&requests[1]));
}

#[test]
fn a_prefix_of_one_digest_in_several_pools_is_one_session() {
    // The same request in two pools holds the same bytes.
    let requests = [
        request(&digest("ab12"), "ordinary", "a"),
        request(&digest("ab12"), "ordinary", "b"),
    ];
    assert_eq!(lookup(&requests, "ab"), Ok(&requests[0]));
}

#[test]
fn a_prefix_of_several_digests_or_sets_is_refused_naming_each() {
    let requests = [
        request(&digest("ab12"), "ordinary", "a"),
        request(&digest("ab12"), "ordinary", "b"),
        request(&digest("ab34"), "ordinary", "a"),
        request(&digest("ab12"), "mismatch", "a"),
    ];
    assert_eq!(
        lookup(&requests, "ab"),
        Err(Lookup::Ambiguous(vec![
            &requests[0],
            &requests[2],
            &requests[3]
        ]))
    );
}

#[test]
fn a_prefix_of_no_digest_is_unknown() {
    let requests = [request(&digest("ab12"), "ordinary", "a")];
    assert_eq!(lookup(&requests, "ac"), Err(Lookup::Unknown));
    assert_eq!(lookup(&[], "a"), Err(Lookup::Unknown));
}

#[test]
fn a_directory_of_requests_names_its_set_and_stage() {
    assert_eq!(
        requests_directory("ordinary_requests_0"),
        Some(("ordinary".to_string(), 0))
    );
    assert_eq!(
        requests_directory("mismatch2_requests_13"),
        Some(("mismatch2".to_string(), 13))
    );
    for name in [
        "ordinary_requests",
        "ordinary_requests_",
        "_requests_0",
        "Ordinary_requests_0",
        "2x_requests_0",
        "ordinary_requests_0a",
    ] {
        assert_eq!(requests_directory(name), None, "{name}");
    }
}

#[test]
fn the_placeholders_are_filled_as_the_kernel_fills_them() {
    let deck = "title\n.include \"@LEDARE_MODELS@/design.ngspice\"\n\
                .lib \"@LEDARE_MODELS@/sm141064.ngspice\" typical\n\
                .control\nwrite @LEDARE_OUTPUT@/0_0.raw v(out)\n\
                op >& @LEDARE_OUTPUT@/ledare_capture.log\n.endc\n.end\n";
    assert_eq!(
        filled(deck, Path::new("/models/ordinary")),
        "title\n.include \"/models/ordinary/design.ngspice\"\n\
         .lib \"/models/ordinary/sm141064.ngspice\" typical\n\
         .control\nwrite ./0_0.raw v(out)\n\
         op >& ./ledare_capture.log\n.endc\n.end\n"
    );
    assert_eq!(
        model_files(deck),
        vec!["design.ngspice".to_string(), "sm141064.ngspice".to_string()]
    );
    assert_eq!(
        spiceinit(&[
            "set ngbehavior=hsa".to_string(),
            "set num_threads=1".to_string()
        ]),
        "set ngbehavior=hsa\nset num_threads=1\n"
    );
}

/// A binary raw plot: its header and its points' values.
fn binary_plot(name: &str, complex: bool, vectors: &[(&str, &str)], values: &[f64]) -> Vec<u8> {
    let width = vectors.len() * if complex { 2 } else { 1 };
    let mut data = format!(
        "Title: a deck\nDate: today\nPlotname: {name}\nFlags: {}\nNo. Variables: {}\n\
         No. Points: {}\nVariables:\n",
        if complex { "complex" } else { "real" },
        vectors.len(),
        values.len() / width
    )
    .into_bytes();
    for (index, (vector, kind)) in vectors.iter().enumerate() {
        data.extend_from_slice(format!("\t{index}\t{vector}\t{kind}\n").as_bytes());
    }
    data.extend_from_slice(b"Binary:\n");
    for value in values {
        data.extend_from_slice(&value.to_le_bytes());
    }
    data
}

/// An Arrow file's columns' names, its values by column, and its schema's
/// metadata's value of `key`.
fn read_back(path: &Path, key: &str) -> (Vec<String>, Vec<Vec<f64>>, Option<String>) {
    let reader = FileReader::try_new(File::open(path).unwrap(), None).unwrap();
    let schema = reader.schema();
    let names: Vec<String> = schema.fields().iter().map(|f| f.name().clone()).collect();
    let metadata = schema.metadata().get(key).cloned();
    let mut columns = vec![Vec::new(); names.len()];
    for batch in reader {
        let batch = batch.unwrap();
        for (column, values) in columns.iter_mut().enumerate() {
            let array = batch
                .column(column)
                .as_any()
                .downcast_ref::<Float64Array>()
                .unwrap();
            values.extend(array.values().iter().copied());
        }
    }
    (names, columns, metadata)
}

/// Converts the raw file `name` of `directory` into `directory`, whole.
fn convert(
    directory: &Path,
    name: &str,
    written: &mut HashSet<String>,
) -> (Vec<raw::Converted>, Option<String>) {
    let data = fs::read(directory.join(name)).unwrap();
    raw::convert(name, &data, 0, directory, written, &mut |_, _| Ok(()))
}

#[test]
fn a_raw_file_of_any_name_and_of_several_plots_is_converted_plot_by_plot() {
    let directory = scratch("several");
    let mut data = binary_plot(
        "Transient Analysis",
        false,
        &[
            ("time", "time"),
            ("v(out)", "voltage"),
            ("i(vdd)", "current"),
        ],
        &[0.0, 1.0, -1e-3, 1e-9, 0.5, f64::from_bits(1)],
    );
    data.extend(binary_plot(
        "AC Analysis",
        true,
        &[("frequency", "frequency"), ("v(out)", "voltage")],
        &[1e3, 0.0, 0.25, -0.5],
    ));
    fs::write(directory.join("my own name.raw"), &data).unwrap();
    let (converted, problem) = convert(&directory, "my own name.raw", &mut HashSet::new());
    assert_eq!(problem, None);
    assert_eq!(
        converted
            .iter()
            .map(|file| (file.arrow.as_str(), file.plot.as_str(), file.points))
            .collect::<Vec<_>>(),
        vec![
            ("my own name.0.arrow", "Transient Analysis", 2),
            ("my own name.1.arrow", "AC Analysis", 1),
        ]
    );
    let (names, columns, source) = read_back(&directory.join("my own name.0.arrow"), SOURCE_KEY);
    assert_eq!(names, ["time", "v(out)", "i(vdd)"]);
    assert_eq!(source.as_deref(), Some("my own name.raw, plot 0"));
    assert_eq!(columns[0], [0.0, 1e-9]);
    assert_eq!(columns[1], [1.0, 0.5]);
    // Bit for bit, a subnormal too.
    assert_eq!(columns[2][1].to_bits(), 1);
    let (names, columns, _) = read_back(&directory.join("my own name.1.arrow"), SOURCE_KEY);
    assert_eq!(
        names,
        [
            "real(frequency)",
            "imag(frequency)",
            "real(v(out))",
            "imag(v(out))"
        ]
    );
    assert_eq!(columns, [[1e3], [0.0], [0.25], [-0.5]]);
}

#[test]
fn a_raw_file_of_one_plot_is_its_name_as_arrow() {
    let directory = scratch("one");
    fs::write(
        directory.join("op.raw"),
        binary_plot("Operating Point", false, &[("v(out)", "voltage")], &[0.7]),
    )
    .unwrap();
    let (converted, problem) = convert(&directory, "op.raw", &mut HashSet::new());
    assert_eq!(problem, None);
    assert_eq!(converted[0].arrow, "op.arrow");
    assert_eq!(
        read_back(&directory.join("op.arrow"), SOURCE_KEY).1,
        [[0.7]]
    );
}

#[test]
fn a_raw_file_cut_short_gives_its_whole_points() {
    let directory = scratch("cut");
    let mut data = binary_plot(
        "Transient Analysis",
        false,
        &[("time", "time"), ("v(out)", "voltage")],
        &[0.0, 1.0, 1e-9, 2.0, 2e-9, 3.0],
    );
    // Within the third point's second value.
    data.truncate(data.len() - 4);
    fs::write(directory.join("cut.raw"), &data).unwrap();
    let (converted, problem) = convert(&directory, "cut.raw", &mut HashSet::new());
    assert_eq!(problem, None);
    assert_eq!((converted[0].points, converted[0].declared), (2, 3));
    assert_eq!(
        read_back(&directory.join("cut.arrow"), SOURCE_KEY).1,
        [vec![0.0, 1e-9], vec![1.0, 2.0]]
    );
}

#[test]
fn a_raw_file_written_as_text_is_converted() {
    let directory = scratch("text");
    // Each point's index after a space, each value after a tab, and an
    // empty line after each point, as ngspice writes them.
    let text = concat!(
        "Title: a deck\nPlotname: AC Analysis\nFlags: complex\nNo. Variables: 2\n",
        "No. Points: 2\nVariables:\n\t0\tfrequency\tfrequency grid=3\n",
        "\t1\tv(out)\tvoltage\nValues:\n",
        " 0\t1.0e+03,0.0e+00\n\t5.0e-01,-2.5e-01\n\n",
        " 1\t1.0e+04,0.0e+00\n\t1.0e-01,-3.0e-01\n\n",
        "Title: a deck\nPlotname: Operating Point\nFlags: real\nNo. Variables: 1\n",
        "No. Points: 1\nVariables:\n\t0\tv(out)\tvoltage\nValues:\n 0\t7.0e-01\n\n",
    );
    fs::write(directory.join("text.raw"), text).unwrap();
    let (converted, problem) = convert(&directory, "text.raw", &mut HashSet::new());
    assert_eq!(problem, None);
    assert_eq!(converted.len(), 2);
    let (_, columns, _) = read_back(&directory.join("text.0.arrow"), SOURCE_KEY);
    assert_eq!(
        columns,
        [
            vec![1e3, 1e4],
            vec![0.0, 0.0],
            vec![0.5, 0.1],
            vec![-0.25, -0.3]
        ]
    );
    assert_eq!(
        read_back(&directory.join("text.1.arrow"), SOURCE_KEY).1,
        [[0.7]]
    );
}

#[test]
fn an_unpadded_plot_is_refused_and_the_plots_before_it_kept() {
    let directory = scratch("unpadded");
    let mut data = binary_plot("Operating Point", false, &[("v(out)", "voltage")], &[0.7]);
    // A sweep of four points and a scalar of one, as ngspice writes them
    // unpadded: the scalar's value in the first point alone.
    let mut sweep = b"Title: a deck\nPlotname: DC transfer characteristic\n\
        Flags: real unpadded\nNo. Variables: 2\nNo. Points: 4\nVariables:\n\
        \t0\tv(in)\tvoltage\n\t1\tscalar\tnotype\nBinary:\n"
        .to_vec();
    for value in [0.0, 42.0, 1.0, 2.0, 3.0] {
        sweep.extend_from_slice(&f64::to_le_bytes(value));
    }
    data.extend(sweep);
    fs::write(directory.join("sweep.raw"), &data).unwrap();
    let (converted, problem) = convert(&directory, "sweep.raw", &mut HashSet::new());
    let problem = problem.unwrap();
    assert!(problem.starts_with("sweep.raw: plot 1: "), "{problem}");
    assert!(problem.contains("unpadded"), "{problem}");
    assert_eq!(
        converted
            .iter()
            .map(|file| file.arrow.as_str())
            .collect::<Vec<_>>(),
        ["sweep.0.arrow"]
    );
    assert!(!directory.join("sweep.1.arrow").exists());
}

#[test]
fn a_plot_whose_file_another_raw_file_takes_is_refused() {
    let directory = scratch("taken");
    let plot = binary_plot("Operating Point", false, &[("v(out)", "voltage")], &[0.7]);
    let mut two = plot.clone();
    two.extend(&plot);
    fs::write(directory.join("a.raw"), two).unwrap();
    fs::write(directory.join("a.0.raw"), &plot).unwrap();
    let mut written = HashSet::new();
    assert_eq!(convert(&directory, "a.0.raw", &mut written).1, None);
    let (converted, problem) = convert(&directory, "a.raw", &mut written);
    let problem = problem.unwrap();
    assert!(
        problem.contains("a.0.arrow is another raw file's too"),
        "{problem}"
    );
    assert_eq!(converted.len(), 1);
    assert_eq!(converted[0].arrow, "a.1.arrow");
}

#[test]
fn an_empty_raw_file_is_named_as_not_converted() {
    let directory = scratch("empty");
    fs::write(directory.join("empty.raw"), b"").unwrap();
    let (converted, problem) = convert(&directory, "empty.raw", &mut HashSet::new());
    assert!(converted.is_empty());
    assert_eq!(problem.as_deref(), Some("empty.raw: it holds no plot"));
}

#[test]
fn of_a_raw_file_appended_to_only_the_plots_after_the_earlier_ones_are_converted() {
    let directory = scratch("appended_plots");
    let mut data = binary_plot("Operating Point", false, &[("v(a)", "voltage")], &[1.0]);
    data.extend(binary_plot(
        "Operating Point",
        false,
        &[("v(a)", "voltage")],
        &[2.0],
    ));
    data.extend(binary_plot(
        "Operating Point",
        false,
        &[("v(a)", "voltage")],
        &[3.0],
    ));
    let mut seen = Vec::new();
    let (converted, problem) = raw::convert(
        "combined.raw",
        &data,
        2,
        &directory,
        &mut HashSet::new(),
        &mut |arrow, whole| {
            // Told before the file exists, and once it is whole.
            assert_eq!(directory.join(arrow).exists(), whole);
            seen.push((arrow.to_string(), whole));
            Ok(())
        },
    );
    assert_eq!(problem, None);
    assert_eq!(
        seen,
        [
            ("combined.2.arrow".to_string(), false),
            ("combined.2.arrow".to_string(), true)
        ]
    );
    assert_eq!(converted.len(), 1);
    assert_eq!(
        read_back(&directory.join("combined.2.arrow"), SOURCE_KEY).1,
        [[3.0]]
    );
    assert!(!directory.join("combined.0.arrow").exists());
    let (_, problem) = raw::convert(
        "combined.raw",
        &data,
        3,
        &directory,
        &mut HashSet::new(),
        &mut |_, _| Ok(()),
    );
    assert_eq!(
        problem.as_deref(),
        Some("combined.raw: it holds no plot after the 3 of an earlier run")
    );
}

#[test]
fn a_raw_files_version_is_its_contents() {
    let one = binary_plot("Operating Point", false, &[("v(a)", "voltage")], &[1.0]);
    let two = binary_plot("Operating Point", false, &[("v(a)", "voltage")], &[2.0]);
    let before = |data: &[u8]| Snapshot {
        length: data.len(),
        hash: sha256(data),
        plots: raw::whole_plots(data),
    };
    let mut both = one.clone();
    both.extend(&two);
    assert_eq!(change(&one, Some(&before(&one))), Change::Untouched);
    // The same length, another value: rewritten, whatever its metadata.
    assert_eq!(change(&two, Some(&before(&one))), Change::Written);
    assert_eq!(change(&both, Some(&before(&one))), Change::Appended(1));
    assert_eq!(change(&one, None), Change::Written);
    // Grown, but not after the earlier contents.
    let mut other = two.clone();
    other.extend(&one);
    assert_eq!(change(&other, Some(&before(&one))), Change::Written);
    // Grown after contents that didn't read whole, or held no plot.
    assert_eq!(
        change(&both, Some(&before(&one[..one.len() - 4]))),
        Change::Written
    );
    assert_eq!(change(&both, Some(&before(b""))), Change::Written);
}

#[test]
fn a_header_that_lists_other_than_it_declares_is_refused() {
    let data = binary_plot("Operating Point", false, &[("v(out)", "voltage")], &[0.7]);
    let data = String::from_utf8_lossy(&data).replace("No. Variables: 1", "No. Variables: 2");
    let (plots, problem) = raw::read(data.as_bytes());
    assert!(plots.is_empty());
    let problem = problem.unwrap();
    assert!(
        problem.contains("declares 2 variables and lists 1"),
        "{problem}"
    );
}

/// A stand-in for ngspice, a shell script of `body`.
fn stand_in(directory: &Path, body: &str) -> Ngspice {
    let program = directory.join("ngspice");
    fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    Ngspice {
        program,
        environment: vec![("PATH".into(), "/usr/bin:/bin".into())],
    }
}

/// Whether the process `pid` is gone, within a few seconds, as the system
/// reaps an orphan once it is killed.
fn gone(pid: libc::pid_t) -> bool {
    for _ in 0..300 {
        // SAFETY: signal 0 sends nothing; it asks whether `pid` exists.
        if unsafe { libc::kill(pid, 0) } == -1 {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn a_run_past_its_deadline_is_killed_with_its_children_and_its_raw_files_converted() {
    let directory = scratch("deadline");
    let bin = scratch("deadline_bin");
    let plot = bin.join("plot.raw");
    fs::write(
        &plot,
        binary_plot(
            "Transient Analysis",
            false,
            &[("time", "time"), ("v(out)", "voltage")],
            &[0.0, 1.0, 1e-9, 2.0],
        ),
    )
    .unwrap();
    // It states the analysis's start, starts a process of its own, as a
    // deck's `shell` command does, writes a raw file, says that it is
    // ready, and doesn't end.
    let ngspice = stand_in(
        &bin,
        &format!(
            "echo \"ledare-status: tran started $LEDARE_STATUS $HOME\" >&2\n\
             sleep 600 &\necho $! > grandchild.pid\n\
             echo partial; cp '{}' ./partial.raw\n: > ready\nexec sleep 600",
            plot.display()
        ),
    );
    fs::write(directory.join("deck.cir"), "a deck\n.end\n").unwrap();
    let begun = Instant::now();
    // Long enough for the stand-in to be ready on a loaded machine.
    let ran = run(&ngspice, &directory, Some(Duration::from_secs(5))).unwrap();
    assert!(begun.elapsed() < Duration::from_secs(35));
    assert!(
        directory.join("ready").exists(),
        "the stand-in wasn't ready"
    );
    assert_eq!(ran.status, None);
    let grandchild: libc::pid_t = fs::read_to_string(directory.join("grandchild.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(
        gone(grandchild),
        "the stand-in's process {grandchild} lives on"
    );
    assert_eq!(
        ran.statements,
        [format!(
            "ledare-status: tran started 1 {}",
            directory.display()
        )]
    );
    assert!(ran.unconverted.is_empty(), "{:?}", ran.unconverted);
    assert_eq!(
        ran.converted
            .iter()
            .map(|file| file.arrow.as_str())
            .collect::<Vec<_>>(),
        ["partial.arrow"]
    );
    assert!(directory.join(OUTPUT).join("partial.arrow").is_file());
    let log = fs::read_to_string(directory.join(OUTPUT).join("ngspice.log")).unwrap();
    assert!(log.contains("partial\n"), "{log}");
}

#[test]
fn a_run_converts_only_the_raw_files_that_it_wrote_and_deletes_no_file_of_yours() {
    let directory = scratch("yours");
    let bin = scratch("yours_bin");
    let one = binary_plot("Operating Point", false, &[("v(out)", "voltage")], &[0.7]);
    fs::write(bin.join("op.raw"), &one).unwrap();
    // It rewrites op.raw, and reads reference.raw, as a deck's `load` does.
    let ngspice = stand_in(
        &bin,
        &format!(
            "cat reference.raw > /dev/null || exit 9\ncp '{}' ./op.raw\n\
             echo 'ledare-status: write ./op.raw' >&2",
            bin.join("op.raw").display()
        ),
    );
    fs::write(directory.join("deck.cir"), "a deck\n.end\n").unwrap();
    fs::write(directory.join("reference.raw"), &one).unwrap();
    fs::write(directory.join("reference.arrow"), b"mine").unwrap();
    fs::write(directory.join("op.raw"), b"an earlier run's").unwrap();
    for _ in 0..2 {
        let ran = run(&ngspice, &directory, None).unwrap();
        assert_eq!(ran.status.and_then(|status| status.code()), Some(0));
        assert_eq!(ran.untouched, ["reference.raw"]);
        assert_eq!(
            ran.converted
                .iter()
                .map(|file| file.arrow.as_str())
                .collect::<Vec<_>>(),
            ["op.arrow"]
        );
        assert!(directory.join("reference.raw").is_file());
        assert_eq!(
            fs::read(directory.join("reference.arrow")).unwrap(),
            b"mine"
        );
        assert!(!directory.join(OUTPUT).join("reference.arrow").exists());
    }
    // A file of yours in the program's output, which it refuses to run over.
    fs::write(directory.join(OUTPUT).join("kept.arrow"), b"mine").unwrap();
    let error = run(&ngspice, &directory, None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("holds kept.arrow, which no run wrote"),
        "{error}"
    );
    assert_eq!(
        fs::read(directory.join(OUTPUT).join("kept.arrow")).unwrap(),
        b"mine"
    );
    assert!(directory.join(OUTPUT).join("op.arrow").is_file());
}

#[test]
fn a_raw_file_appended_to_converts_only_the_runs_plots() {
    let directory = scratch("appended_run");
    let bin = scratch("appended_run_bin");
    let one = binary_plot("Operating Point", false, &[("v(a)", "voltage")], &[1.0]);
    let two = binary_plot("Operating Point", false, &[("v(a)", "voltage")], &[2.0]);
    fs::write(bin.join("two.raw"), &two).unwrap();
    // It appends a plot, as ngspice's `appendwrite` does.
    let ngspice = stand_in(
        &bin,
        &format!("cat '{}' >> combined.raw", bin.join("two.raw").display()),
    );
    fs::write(directory.join("deck.cir"), "a deck\n.end\n").unwrap();
    fs::write(directory.join("combined.raw"), &one).unwrap();
    let ran = run(&ngspice, &directory, None).unwrap();
    assert!(ran.unconverted.is_empty(), "{:?}", ran.unconverted);
    assert_eq!(ran.appended, [("combined.raw".to_string(), 1)]);
    assert_eq!(
        ran.converted
            .iter()
            .map(|file| file.arrow.as_str())
            .collect::<Vec<_>>(),
        ["combined.1.arrow"]
    );
    assert_eq!(
        read_back(&directory.join(OUTPUT).join("combined.1.arrow"), SOURCE_KEY).1,
        [[2.0]]
    );
}

#[test]
fn a_run_removes_from_its_output_only_what_it_wrote_there_unchanged() {
    let bin = scratch("record_bin");
    let one = binary_plot("Operating Point", false, &[("v(a)", "voltage")], &[1.0]);
    fs::write(bin.join("op.raw"), &one).unwrap();
    let ngspice = stand_in(&bin, &format!("cp '{}' .", bin.join("op.raw").display()));
    let ready = |name: &str| {
        let directory = scratch(name);
        fs::write(directory.join("deck.cir"), "a deck\n.end\n").unwrap();
        run(&ngspice, &directory, None).unwrap();
        assert!(directory.join(OUTPUT).join("op.arrow").is_file());
        directory
    };
    let refused = |directory: &Path, says: &str| {
        let error = run(&ngspice, directory, None).unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
    };
    // A record that names a file outside the output.
    let directory = ready("record_outside");
    fs::write(directory.join("reference.arrow"), b"mine").unwrap();
    let record = directory.join(OUTPUT).join(".written");
    let mut text = fs::read_to_string(&record).unwrap();
    text.push_str(&format!("{}  ../reference.arrow\n", sha256(b"mine")));
    fs::write(&record, text).unwrap();
    refused(&directory, "isn't a SHA-256 and a plain file's name");
    assert_eq!(
        fs::read(directory.join("reference.arrow")).unwrap(),
        b"mine"
    );
    assert!(directory.join(OUTPUT).join("op.arrow").is_file());
    // A file of a run cut short, recorded pending, whatever it holds now.
    let directory = ready("record_pending");
    let record = directory.join(OUTPUT).join(".written");
    let mut text = fs::read_to_string(&record).unwrap();
    text.push_str("pending  half.arrow\n");
    fs::write(&record, text).unwrap();
    fs::write(directory.join(OUTPUT).join("half.arrow"), b"half written").unwrap();
    run(&ngspice, &directory, None).unwrap();
    assert!(!directory.join(OUTPUT).join("half.arrow").exists());
    // The record's temporary file, which a run cut short while it wrote the
    // record leaves, whatever it holds.
    let directory = ready("record_temporary");
    let temporary = directory.join(OUTPUT).join(".written.new");
    fs::write(&temporary, b"a record half writ").unwrap();
    run(&ngspice, &directory, None).unwrap();
    assert!(!temporary.exists());
    assert!(directory.join(OUTPUT).join(".written").is_file());
    // A file of yours under the name of one that it wrote.
    let directory = ready("record_replaced");
    fs::write(directory.join(OUTPUT).join("op.arrow"), b"mine").unwrap();
    refused(
        &directory,
        "holds op.arrow, which isn't what the program wrote there",
    );
    assert_eq!(
        fs::read(directory.join(OUTPUT).join("op.arrow")).unwrap(),
        b"mine"
    );
    // An output that is a link.
    let directory = scratch("record_link");
    fs::write(directory.join("deck.cir"), "a deck\n.end\n").unwrap();
    let elsewhere = scratch("record_link_target");
    fs::write(elsewhere.join("mine.arrow"), b"mine").unwrap();
    std::os::unix::fs::symlink(&elsewhere, directory.join(OUTPUT)).unwrap();
    refused(&directory, "is a link or a file");
    assert_eq!(fs::read(elsewhere.join("mine.arrow")).unwrap(), b"mine");
}

/// The variable that has [`interrupted_run`] run, naming its directory and
/// its stand-in's, `<directory>:<bin>`.
const INTERRUPTED: &str = "SESSION_DECK_INTERRUPTED";

/// A run of a stand-in for ngspice that writes its pid, a raw file and its
/// log, says that it is ready, and never ends: the program that
/// [`a_run_cut_short_by_a_signal_leaves_nothing_that_the_next_refuses`]
/// kills, run by the test's own binary.
#[test]
#[ignore = "the process that the signal test kills, not a test of its own"]
fn interrupted_run() {
    let Some(given) = std::env::var_os(INTERRUPTED) else {
        return;
    };
    let given = given.to_string_lossy().into_owned();
    let (directory, bin) = given.split_once(':').unwrap();
    let plot = binary_plot("Operating Point", false, &[("v(a)", "voltage")], &[1.0]);
    fs::write(Path::new(bin).join("plot.raw"), plot).unwrap();
    let ngspice = stand_in(
        Path::new(bin),
        &format!(
            "echo $$ > ngspice.pid\necho 'ledare-status: op started' >&2\n\
             cp '{bin}/plot.raw' ./partial.raw\n: > ready\nexec sleep 600"
        ),
    );
    let _ = run(&ngspice, Path::new(directory), None);
}

#[test]
fn a_run_cut_short_by_a_signal_leaves_nothing_that_the_next_refuses() {
    for (signal, name) in [(libc::SIGINT, "sigint"), (libc::SIGKILL, "sigkill")] {
        let directory = scratch(&format!("cut_{name}"));
        let bin = scratch(&format!("cut_{name}_bin"));
        fs::write(directory.join("deck.cir"), "a deck\n.end\n").unwrap();
        let mut program = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::interrupted_run",
                "--ignored",
                "--test-threads=1",
            ])
            .env(
                INTERRUPTED,
                format!("{}:{}", directory.display(), bin.display()),
            )
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let begun = Instant::now();
        while !directory.join("ready").exists() {
            assert!(
                begun.elapsed() < Duration::from_secs(30),
                "the run never got ready"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let pid = libc::pid_t::try_from(program.id()).unwrap();
        // SAFETY: the test's own child, not yet reaped.
        unsafe { libc::kill(pid, signal) };
        program.wait().unwrap();
        let ngspice: libc::pid_t = fs::read_to_string(directory.join("ngspice.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        if signal == libc::SIGINT {
            // The program killed ngspice's group before it ended.
            assert!(gone(ngspice), "{name}: ngspice {ngspice} lives on");
        } else {
            // SIGKILL leaves the program no chance; the test cleans up.
            // SAFETY: the stand-in's group, which it leads.
            unsafe { libc::kill(-ngspice, libc::SIGKILL) };
        }
        let log = directory.join(OUTPUT).join("ngspice.log");
        assert!(
            fs::read_to_string(&log).unwrap().contains("op started"),
            "{name}"
        );
        // The next run proceeds, and replaces the log of the one cut short.
        let next = stand_in(&bin, "echo 'ledare-status: tran started' >&2");
        let ran = run(&next, &directory, None).unwrap();
        assert_eq!(ran.statements, ["ledare-status: tran started"], "{name}");
        assert!(
            !fs::read_to_string(&log).unwrap().contains("op started"),
            "{name}"
        );
    }
}

#[test]
fn a_raw_file_that_doesnt_convert_leaves_the_others_converted() {
    let directory = scratch("torn");
    let bin = scratch("torn_bin");
    let one = binary_plot("Operating Point", false, &[("v(out)", "voltage")], &[0.7]);
    fs::write(bin.join("good.raw"), &one).unwrap();
    // A header torn before its line Binary:.
    fs::write(bin.join("torn.raw"), &one[..40]).unwrap();
    let ngspice = stand_in(
        &bin,
        &format!("cp '{0}/good.raw' '{0}/torn.raw' .", bin.display()),
    );
    fs::write(directory.join("deck.cir"), "a deck\n.end\n").unwrap();
    let ran = run(&ngspice, &directory, None).unwrap();
    assert_eq!(
        ran.converted
            .iter()
            .map(|file| file.arrow.as_str())
            .collect::<Vec<_>>(),
        ["good.arrow"]
    );
    assert_eq!(ran.unconverted.len(), 1);
    assert!(
        ran.unconverted[0].starts_with("torn.raw: plot 0: "),
        "{:?}",
        ran.unconverted
    );
}

#[test]
fn a_run_that_ngspice_ends_gives_its_exit_status() {
    let directory = scratch("ended");
    let bin = scratch("ended_bin");
    let ngspice = stand_in(
        &bin,
        "[ \"$1\" = -b ] && [ \"$2\" = deck.cir ] || exit 9\n\
         echo 'ledare-status: tran aborted 106' >&2\n\
         echo 'doAnalyses: TRAN:  Timestep too small' >&2\nexit 1",
    );
    fs::write(directory.join("deck.cir"), "a deck\n.end\n").unwrap();
    let ran = run(&ngspice, &directory, None).unwrap();
    assert_eq!(ran.status.and_then(|status| status.code()), Some(1));
    assert_eq!(ran.statements, ["ledare-status: tran aborted 106"]);
    assert_eq!(ran.errors, ["doAnalyses: TRAN:  Timestep too small"]);
    assert!(ran.converted.is_empty());
}

#[test]
fn a_directory_without_a_deck_runs_nothing() {
    let directory = scratch("no_deck");
    let ngspice = stand_in(&scratch("no_deck_bin"), "exit 0");
    let error = run(&ngspice, &directory, None).unwrap_err();
    assert!(error.to_string().contains("holds no deck.cir"), "{error}");
    assert!(!directory.join(OUTPUT).exists());
}

#[test]
fn a_wrong_command_line_is_a_usage_error() {
    let bundle = Bundle {
        ngspice: "",
        model_sets: "",
        simulator: "//pdk:ngspice",
    };
    let usage = |arguments: &[&str]| {
        matches!(
            command(&bundle, arguments.iter().map(|a| a.into()).collect()),
            Err(Failure::Usage(_))
        )
    };
    assert!(usage(&[]));
    assert!(usage(&["simulate"]));
    assert!(usage(&["run"]));
    assert!(usage(&["deck", "ab12"]));
    assert!(usage(&["deck", "not hexadecimal", "directory"]));
    for timeout in ["0", "-1", "nan", "1e400", "1e300", "soon"] {
        assert!(
            usage(&["run", "--timeout-s", timeout, "directory"]),
            "{timeout}"
        );
    }
}

fn write_request(pool: &Path, set: &str, stage: u32, session: &str) {
    let directory = pool.join(format!("{set}_requests_{stage}"));
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join(format!("{session}.binpb")), b"request").unwrap();
}

fn write_compiled(pool: &Path, stage: u32, members: Vec<Member>, simulations: Vec<Located>) {
    let compiled = Compiled {
        stage,
        members,
        simulations,
        ..Default::default()
    };
    fs::write(
        pool.join(format!("compiled_{stage}.binpb")),
        compiled.encode_to_vec(),
    )
    .unwrap();
}

fn write_simulations(pool: &Path, stage: u32, simulations: Vec<StageSimulation>) {
    let given = StageSimulations {
        simulations,
        ..Default::default()
    };
    fs::write(
        pool.join(format!("simulations_{stage}.binpb")),
        given.encode_to_vec(),
    )
    .unwrap();
}

fn member(stage: u32, session: &str) -> Member {
    Member {
        stage,
        session: session.to_string(),
        ..Default::default()
    }
}

fn located(member: u32, seed: u32) -> Located {
    Located {
        member,
        seed,
        ..Default::default()
    }
}

fn simulation(invocation: &str, position: u32, name: &str) -> StageSimulation {
    StageSimulation {
        invocation: invocation.to_string(),
        position,
        name: name.to_string(),
        ..Default::default()
    }
}

#[test]
fn list_names_missing_compiled_indexes_and_gives_download_advice_once() {
    let root = scratch("list_missing_compiled");
    let first = root.join("pool_a");
    let second = root.join("pool_b");
    let session_a = digest("aa");
    let session_b = digest("bb");
    write_request(&first, "ordinary", 0, &session_a);
    write_request(&second, "ordinary", 0, &session_b);
    let printed = list(&root).unwrap();
    assert!(
        printed.contains(&format!(
            "  index: {}: not on disk\n",
            first.join("compiled_0.binpb").display()
        )),
        "{printed}"
    );
    assert!(
        printed.contains(&format!(
            "  index: {}: not on disk\n",
            first.join("simulations_0.binpb").display()
        )),
        "{printed}"
    );
    assert!(
        printed.contains(&format!(
            "  index: {}: not on disk\n",
            second.join("compiled_0.binpb").display()
        )),
        "{printed}"
    );
    assert!(
        printed.contains(&format!(
            "  index: {}: not on disk\n",
            second.join("simulations_0.binpb").display()
        )),
        "{printed}"
    );
    assert_eq!(
        printed
            .matches("      stage 0's index is not on disk\n")
            .count(),
        2,
        "{printed}"
    );
    assert_eq!(
        printed
            .matches("bazel build --remote_download_regex=")
            .count(),
        1,
        "{printed}"
    );
}

#[test]
fn list_names_missing_simulations_file_and_gives_download_advice() {
    let root = scratch("list_missing_simulations");
    let pool = root.join("pool");
    let session = digest("cc");
    write_request(&pool, "ordinary", 0, &session);
    write_compiled(&pool, 0, vec![member(0, &session)], vec![located(0, 0)]);
    let printed = list(&root).unwrap();
    assert!(
        printed.contains(&format!(
            "  index: {}: not on disk\n",
            pool.join("simulations_0.binpb").display()
        )),
        "{printed}"
    );
    assert!(
        printed.contains("      stage 0's simulation 0\n"),
        "{printed}"
    );
    assert_eq!(
        printed
            .matches("bazel build --remote_download_regex=")
            .count(),
        1,
        "{printed}"
    );
}

#[test]
fn list_reports_decode_errors_without_download_advice() {
    let root = scratch("list_corrupt_indexes");
    // Corrupt simulations_0.binpb beside a readable compiled_0.binpb.
    let bad_simulations = root.join("pool_a");
    let session_a = digest("dd");
    write_request(&bad_simulations, "ordinary", 0, &session_a);
    write_compiled(
        &bad_simulations,
        0,
        vec![member(0, &session_a)],
        vec![located(0, 0)],
    );
    // Wire type 7 is invalid in protobuf, so decoding always returns a DecodeError.
    fs::write(bad_simulations.join("simulations_0.binpb"), [0x0f]).unwrap();
    // Corrupt compiled_0.binpb beside a present simulations_0.binpb.
    let bad_compiled = root.join("pool_b");
    let session_b = digest("ee");
    write_request(&bad_compiled, "ordinary", 0, &session_b);
    fs::write(bad_compiled.join("compiled_0.binpb"), [0x0f]).unwrap();
    write_simulations(&bad_compiled, 0, vec![]);
    // Non-NotFound I/O error: a directory in place of compiled_0.binpb or
    // simulations_0.binpb.
    let dir_compiled = root.join("pool_c");
    let session_c = digest("f1");
    write_request(&dir_compiled, "ordinary", 0, &session_c);
    fs::create_dir_all(dir_compiled.join("compiled_0.binpb")).unwrap();
    write_simulations(&dir_compiled, 0, vec![]);
    let dir_simulations = root.join("pool_d");
    let session_d = digest("f2");
    write_request(&dir_simulations, "ordinary", 0, &session_d);
    write_compiled(
        &dir_simulations,
        0,
        vec![member(0, &session_d)],
        vec![located(0, 0)],
    );
    fs::create_dir_all(dir_simulations.join("simulations_0.binpb")).unwrap();

    let printed = list(&root).unwrap();
    let sim_prefix = format!(
        "  index: {}: ",
        bad_simulations.join("simulations_0.binpb").display()
    );
    let sim_line = printed
        .lines()
        .find(|line| line.starts_with(&sim_prefix))
        .unwrap_or_else(|| panic!("missing simulations error in:\n{printed}"));
    assert!(!sim_line.contains("not on disk"), "{sim_line}");
    assert!(
        printed.contains("      stage 0's simulation 0\n"),
        "{printed}"
    );
    let compiled_prefix = format!(
        "  index: {}: ",
        bad_compiled.join("compiled_0.binpb").display()
    );
    let compiled_line = printed
        .lines()
        .find(|line| line.starts_with(&compiled_prefix))
        .unwrap_or_else(|| panic!("missing compiled error in:\n{printed}"));
    assert!(!compiled_line.contains("not on disk"), "{compiled_line}");
    assert_eq!(
        printed
            .matches("      stage 0's index didn't read\n")
            .count(),
        2,
        "{printed}"
    );
    for (label, path) in [
        ("compiled dir", dir_compiled.join("compiled_0.binpb")),
        (
            "simulations dir",
            dir_simulations.join("simulations_0.binpb"),
        ),
    ] {
        let prefix = format!("  index: {}: ", path.display());
        let line = printed
            .lines()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("missing {label} error in:\n{printed}"));
        assert!(!line.contains("not on disk"), "{line}");
    }
    assert!(
        !printed.contains("bazel build --remote_download_regex="),
        "{printed}"
    );

    // Corrupt compiled_0.binpb with simulations_0.binpb absent still reports
    // the missing simulations file and prints download advice.
    fs::remove_file(bad_compiled.join("simulations_0.binpb")).unwrap();
    let with_missing_sim = list(&bad_compiled).unwrap();
    assert!(
        with_missing_sim.contains(&format!(
            "  index: {}: not on disk\n",
            bad_compiled.join("simulations_0.binpb").display()
        )),
        "{with_missing_sim}"
    );
    assert_eq!(
        with_missing_sim
            .matches("bazel build --remote_download_regex=")
            .count(),
        1,
        "{with_missing_sim}"
    );
}

#[test]
fn list_distinguishes_an_unmatched_digest_when_its_stages_index_reads() {
    let root = scratch("list_unmatched_digest");
    let pool = root.join("pool");
    let named = digest("11");
    let unmatched = digest("22");
    write_request(&pool, "ordinary", 0, &named);
    write_request(&pool, "ordinary", 0, &unmatched);
    write_compiled(&pool, 0, vec![member(0, &named)], vec![located(0, 0)]);
    write_simulations(&pool, 0, vec![simulation("gain/0/dc/0", 0, "")]);
    let printed = list(&root).unwrap();
    assert!(!printed.contains("  index:"), "{printed}");
    assert!(!printed.contains("--remote_download_regex"), "{printed}");
    assert!(printed.contains("      gain/0/dc/0 #0\n"), "{printed}");
    assert!(
        printed.contains("      not named by stage 0's index\n"),
        "{printed}"
    );
}

#[test]
fn list_handles_cross_stage_reuse_final_round_simulations_and_missing_later_stage() {
    let root = scratch("list_multistage");
    let pool = root.join("pool");
    let session = digest("33");
    write_request(&pool, "ordinary", 0, &session);
    // Stage 1 reused stage 0's session, so its requests directory is empty.
    fs::create_dir_all(pool.join("ordinary_requests_1")).unwrap();
    write_compiled(&pool, 0, vec![member(0, &session)], vec![located(0, 0)]);
    write_simulations(&pool, 0, vec![simulation("search/0/step/0", 0, "")]);
    write_compiled(&pool, 1, vec![member(0, &session)], vec![located(0, 0)]);
    write_simulations(&pool, 1, vec![simulation("search/0/step/1", 0, "iter 1")]);
    // Final planning round writes simulations_2.binpb with no compiled_2.binpb.
    write_simulations(&pool, 2, vec![]);

    let printed = list(&root).unwrap();
    assert!(!printed.contains("  index:"), "{printed}");
    assert!(!printed.contains("--remote_download_regex"), "{printed}");
    assert!(printed.contains("      search/0/step/0 #0\n"), "{printed}");
    assert!(
        printed.contains("      \"iter 1\" (search/0/step/1 #0), of stage 1\n"),
        "{printed}"
    );

    // Stage 1 is still discovered from compiled_1.binpb alone when no stage 1
    // requests directory is on disk.
    fs::remove_dir(pool.join("ordinary_requests_1")).unwrap();
    let compiled_only = list(&root).unwrap();
    assert!(!compiled_only.contains("  index:"), "{compiled_only}");
    assert!(
        compiled_only.contains("      \"iter 1\" (search/0/step/1 #0), of stage 1\n"),
        "{compiled_only}"
    );

    // Removing compiled_1.binpb while ordinary_requests_1 remains on disk
    // reports stage 1's missing index and prints download advice.
    fs::create_dir_all(pool.join("ordinary_requests_1")).unwrap();
    fs::remove_file(pool.join("compiled_1.binpb")).unwrap();
    let missing_later = list(&root).unwrap();
    assert!(
        missing_later.contains(&format!(
            "  index: {}: not on disk\n",
            pool.join("compiled_1.binpb").display()
        )),
        "{missing_later}"
    );
    assert!(
        missing_later.contains("      search/0/step/0 #0\n"),
        "{missing_later}"
    );
    assert_eq!(
        missing_later
            .matches("bazel build --remote_download_regex=")
            .count(),
        1,
        "{missing_later}"
    );
}
