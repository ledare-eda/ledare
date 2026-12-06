// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the plots' crate finds, refuses and opens: a plot in the first
//! directory of its models that has it, names that aren't one entry's, what
//! is missing or wrong in the data, and what the filesystem fails to give.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use waveforms_read::Values;
use waveforms_write::{Plot as Written, Vector, write_columns};

use super::*;

/// A directory of the test's own, `name`, made empty.
fn scratch(name: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = base.join(format!("plots_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory");
    path
}

/// A transient's plot of `columns` in `path`, its vectors `time`, then
/// `v(n<k>)` of each further column.
fn written(path: &Path, columns: &[&[f64]]) {
    let plot = Written {
        name: "Transient Analysis".to_string(),
        complex: false,
        vectors: (0..columns.len())
            .map(|k| Vector {
                name: if k == 0 {
                    "time".to_string()
                } else {
                    format!("v(n{k})")
                },
                kind: if k == 0 { "time" } else { "voltage" }.to_string(),
            })
            .collect(),
    };
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a session");
    let file = std::fs::File::create(path).expect("created");
    write_columns(&plot, columns, file).expect("written");
}

fn reference(session: &str, file: &str, points: u64) -> Reference {
    Reference {
        mismatch_models: false,
        session: session.to_string(),
        file: file.to_string(),
        points,
    }
}

/// The plots of `results`, which are the test's own and which nothing
/// modifies while it reads them.
fn directories(results: Vec<PathBuf>, mismatch: Vec<PathBuf>) -> Arc<Directories> {
    // SAFETY: the test's own directories, which nothing else writes; a
    // test that removes a file unlinks it, which leaves a mapped file as it
    // is.
    Arc::new(unsafe { Directories::new(results, mismatch) })
}

fn real(values: Values) -> Vec<f64> {
    match values {
        Values::Real(series) => series.to_vec(),
        Values::Complex { .. } => panic!("a real plot's vector read as complex"),
    }
}

#[test]
fn names_that_are_not_one_entrys_are_refused() {
    let plots = directories(vec![scratch("names")], vec![]);
    for (session, file, what) in [
        ("", "0_0.arrow", "''"),
        (".", "0_0.arrow", "'.'"),
        ("..", "0_0.arrow", "'..'"),
        ("a/b", "0_0.arrow", "'a/b'"),
        ("digest", "", "''"),
        ("digest", "..", "'..'"),
        ("digest", "../0_0.arrow", "'../0_0.arrow'"),
        ("digest", "a\0b", "'a\\x00b'"),
    ] {
        let kind = if component(session) {
            "a plot's file"
        } else {
            "a session's directory"
        };
        assert_eq!(
            plots.plot(reference(session, file, 1)).map(|_| ()),
            Err(Unread::Data(format!("{what} isn't the name of {kind}"))),
            "{session:?} {file:?}"
        );
    }
}

#[test]
fn a_plot_is_found_in_the_first_directory_of_its_models_that_has_it() {
    let (first, second, mismatch) = (scratch("first"), scratch("second"), scratch("mismatch"));
    written(
        &second.join("s").join("0_0.arrow"),
        &[&[1.0, 2.0], &[3.0, 4.0]],
    );
    written(
        &first.join("s").join("0_1.arrow"),
        &[&[5.0, 6.0], &[7.0, 8.0]],
    );
    written(
        &second.join("s").join("0_1.arrow"),
        &[&[9.0, 9.0], &[9.0, 9.0]],
    );
    written(
        &mismatch.join("s").join("0_0.arrow"),
        &[&[0.5, 0.5], &[-1.0, -2.0]],
    );
    let plots = directories(vec![first.clone(), second], vec![mismatch]);
    let read = |reference: Reference, index: usize| {
        real(
            plots
                .plot(reference)
                .expect("named")
                .vector(index)
                .expect("read"),
        )
    };
    // Where the first lacks the session's file, the second's.
    assert_eq!(read(reference("s", "0_0.arrow", 2), 1), vec![3.0, 4.0]);
    // Where both have it, the first's.
    assert_eq!(read(reference("s", "0_1.arrow", 2), 1), vec![7.0, 8.0]);
    // Of the models that deal mismatch, among their own directories alone.
    let dealt = Reference {
        mismatch_models: true,
        ..reference("s", "0_0.arrow", 2)
    };
    assert_eq!(read(dealt, 1), vec![-1.0, -2.0]);
    let missing = Reference {
        mismatch_models: true,
        ..reference("s", "0_1.arrow", 2)
    };
    assert_eq!(
        plots.plot(missing).expect("named").vector(0).map(real),
        Err(Unread::Data(
            "missing plot '0_1.arrow' of 's' with the models that deal mismatch".to_string()
        ))
    );
    let _ = std::fs::remove_dir_all(first);
}

#[test]
fn what_the_data_holds_wrongly_is_the_datas() {
    let results = scratch("data");
    written(
        &results.join("s").join("0_0.arrow"),
        &[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]],
    );
    std::fs::write(results.join("s").join("empty.arrow"), b"").expect("written");
    std::fs::write(
        results.join("s").join("junk.arrow"),
        b"not an Arrow file at all, and long enough",
    )
    .expect("written");
    let plots = directories(vec![results.join("absent"), results.clone()], vec![]);
    let read = |file: &str, points: u64, index: usize| {
        plots
            .plot(reference("s", file, points))
            .expect("named")
            .vector(index)
            .map(real)
    };
    assert_eq!(
        read("0_2.arrow", 3, 0),
        Err(Unread::Data("missing plot '0_2.arrow' of 's'".to_string()))
    );
    assert_eq!(
        read("empty.arrow", 3, 0),
        Err(Unread::Data(
            "'empty.arrow' of 's' doesn't read as a plot: the file is empty".to_string()
        ))
    );
    assert!(
        matches!(read("junk.arrow", 3, 0), Err(Unread::Data(why)) if why.starts_with("'junk.arrow' of 's' doesn't read as a plot: ")),
        "a file that isn't one is the data's"
    );
    assert_eq!(
        read("0_0.arrow", 4, 0),
        Err(Unread::Data(
            "'0_0.arrow' of 's' doesn't read as a plot: it has 3 points, where its result says 4"
                .to_string()
        ))
    );
    assert_eq!(
        read("0_0.arrow", 3, 2),
        Err(Unread::Data(
            "'0_0.arrow' of 's' doesn't read as a plot: the plot has 2 vectors, and vector 2 was asked for"
                .to_string()
        ))
    );
    assert_eq!(read("0_0.arrow", 3, 1), Ok(vec![4.0, 5.0, 6.0]));
    let _ = std::fs::remove_dir_all(results);
}

#[test]
fn what_the_filesystem_fails_to_give_is_the_machines() {
    let results = scratch("machine");
    // A file where a session's directory is.
    std::fs::write(results.join("s"), b"a file").expect("written");
    // A directory where a plot's file is.
    std::fs::create_dir_all(results.join("t").join("0_0.arrow")).expect("made");
    let plots = directories(vec![results.clone()], vec![]);
    for (session, why) in [("s", "Not a directory"), ("t", "not a file")] {
        match plots
            .plot(reference(session, "0_0.arrow", 1))
            .expect("named")
            .vector(0)
            .map(real)
        {
            Err(Unread::Io(found)) => assert!(
                found.starts_with(&results.display().to_string()) && found.contains(why),
                "{found}"
            ),
            other => panic!("{session}: {other:?}"),
        }
    }
    let _ = std::fs::remove_dir_all(results);
}

#[test]
fn a_plot_opens_at_its_first_read_and_once() {
    let results = scratch("once");
    let path = results.join("s").join("0_0.arrow");
    let plots = directories(vec![results.clone()], vec![]);
    // Named before its file is there: nothing is opened until a read.
    let plot = plots.plot(reference("s", "0_0.arrow", 2)).expect("named");
    assert_eq!(plot.points(), 2);
    written(&path, &[&[1.0, 2.0], &[3.0, 4.0], &[5.0, 6.0]]);
    assert_eq!(plot.vector(2).map(real), Ok(vec![5.0, 6.0]));
    // Its name gone, the file that it opened reads on.
    std::fs::remove_file(&path).expect("removed");
    assert_eq!(plot.vector(1).map(real), Ok(vec![3.0, 4.0]));
    // A refusal is kept as well: the file is looked for once.
    let other = plots.plot(reference("s", "0_1.arrow", 2)).expect("named");
    let refused = other.vector(0).map(real);
    written(&results.join("s").join("0_1.arrow"), &[&[1.0, 2.0]]);
    assert_eq!(other.vector(0).map(real), refused);
    let _ = std::fs::remove_dir_all(results);
}

#[test]
fn values_are_copied_as_their_bytes() {
    let results = scratch("bytes");
    let values = [
        0.0,
        -0.0,
        f64::INFINITY,
        f64::from_bits(0x7ff0_0000_0000_0001),
    ];
    written(&results.join("s").join("0_0.arrow"), &[&[1.0; 4], &values]);
    let plots = directories(vec![results.clone()], vec![]);
    let plot = plots.plot(reference("s", "0_0.arrow", 4)).expect("named");
    let Values::Real(series) = plot.vector(1).expect("read") else {
        panic!("a real plot's vector read as complex");
    };
    let mut into = vec![0u8; 32];
    copy_values(&series, &mut into).expect("copied");
    let want: Vec<u8> = values
        .iter()
        .flat_map(|value| value.to_ne_bytes())
        .collect();
    assert_eq!(into, want);
    assert_eq!(
        copy_values(&series, &mut [0u8; 31]),
        Err("31 bytes for 4 values".to_string())
    );
    let _ = std::fs::remove_dir_all(results);
}
