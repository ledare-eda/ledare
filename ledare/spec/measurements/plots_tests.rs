// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the plots' crate finds, refuses and opens: a plot in the first
//! directory of its models that holds its session, names that aren't one
//! entry's, what is missing or wrong in the data, what the filesystem fails
//! to give, which the directories keep, a plot opened once for a result,
//! and a plot read of a private copy; and what plots held in memory give,
//! refuse in the directories' words, and never replace.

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
/// `v(n<k>)` of each further column, each of its kind's unit, without its
/// session's protobuf.
fn orphan(path: &Path, columns: &[&[f64]]) {
    let plot = Written {
        name: "tran".to_string(),
        complex: false,
        vectors: (0..columns.len())
            .map(|k| Vector {
                name: if k == 0 {
                    "time".to_string()
                } else {
                    format!("v(n{k})")
                },
                kind: if k == 0 { "time" } else { "voltage" }.to_string(),
                unit: if k == 0 { "s" } else { "V" }.to_string(),
            })
            .collect(),
    };
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a session");
    let file = std::fs::File::create(path).expect("created");
    write_columns(&plot, columns, file).expect("written");
}

/// The plot of `orphan` in its session's directory, which holds the
/// session's protobuf, whose bytes the reader never reads.
fn written(path: &Path, columns: &[&[f64]]) {
    orphan(path, columns);
    std::fs::write(path.with_file_name(SESSION), b"").expect("a session's protobuf");
}

fn reference(session: &str, file: &str, points: u64) -> Reference {
    Reference {
        set: "ordinary".to_string(),
        session: session.to_string(),
        file: file.to_string(),
        points,
    }
}

/// The plots of `results`, of the set `ordinary`, and of `mismatch`, of
/// the set `mismatch`, which are the test's own and which nothing modifies
/// while it reads them, mapped in place.
fn directories(results: Vec<PathBuf>, mismatch: Vec<PathBuf>) -> Arc<Directories> {
    let given = results
        .into_iter()
        .map(|directory| ("ordinary".to_string(), directory))
        .chain(
            mismatch
                .into_iter()
                .map(|directory| ("mismatch".to_string(), directory)),
        )
        .collect();
    // SAFETY: the test's own directories, which nothing else writes; a
    // test that removes a file unlinks it, which leaves a mapped file as it
    // is.
    Arc::new(unsafe { Directories::new(given) })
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
fn a_name_longer_than_an_entrys_may_be_is_the_datas() {
    // One entry's name by its characters, and longer than a filesystem lets
    // a name be (255 bytes on those that Ledare runs on), which the
    // filesystem says where the name is looked up: the request's fault, not
    // the machine's, so the directories keep no failure of it.
    let root = scratch("long");
    written(&root.join("digest").join("0_0.arrow"), &[&[0.0], &[1.0]]);
    let plots = directories(vec![root], vec![]);
    let long = "a".repeat(300);
    for (session, file, kind) in [
        (long.as_str(), "0_0.arrow", "a session's directory"),
        ("digest", long.as_str(), "a plot's file"),
    ] {
        let plot = plots
            .plot(reference(session, file, 1))
            .expect("one entry's");
        assert_eq!(
            plot.vector(0).map(|_| ()),
            Err(Unread::Data(format!("'{long}' isn't the name of {kind}"))),
            "{kind}"
        );
    }
    assert_eq!(plots.failure(), None);
}

#[test]
fn a_plot_is_read_of_the_first_directory_of_its_set_that_holds_its_session() {
    let (first, second, mismatch) = (scratch("first"), scratch("second"), scratch("mismatch"));
    // An orphan of the same points in the first, without its session's
    // protobuf, as a stale result leaves one: passed over.
    orphan(
        &first.join("s").join("0_0.arrow"),
        &[&[1.0, 2.0], &[9.0, 9.0]],
    );
    written(
        &second.join("s").join("0_0.arrow"),
        &[&[1.0, 2.0], &[3.0, 4.0]],
    );
    // A session in both: the first's, which lacks the file.
    written(
        &first.join("t").join("0_0.arrow"),
        &[&[5.0, 6.0], &[7.0, 8.0]],
    );
    written(
        &second.join("t").join("0_1.arrow"),
        &[&[9.0, 9.0], &[9.0, 9.0]],
    );
    written(
        &mismatch.join("s").join("0_0.arrow"),
        &[&[0.5, 0.5], &[-1.0, -2.0]],
    );
    let plots = directories(
        vec![first.join("absent"), first.clone(), second],
        vec![mismatch],
    );
    let read = |reference: Reference, index: usize| {
        plots
            .plot(reference)
            .expect("named")
            .vector(index)
            .map(real)
    };
    assert_eq!(read(reference("s", "0_0.arrow", 2), 1), Ok(vec![3.0, 4.0]));
    assert_eq!(read(reference("t", "0_0.arrow", 2), 1), Ok(vec![7.0, 8.0]));
    assert_eq!(
        read(reference("t", "0_1.arrow", 2), 1),
        Err(Unread::Data(
            "the session 't' has no plot '0_1.arrow'".to_string()
        ))
    );
    // Of the set `mismatch`, among its own directories alone.
    let dealt = Reference {
        set: "mismatch".to_string(),
        ..reference("s", "0_0.arrow", 2)
    };
    assert_eq!(read(dealt, 1), Ok(vec![-1.0, -2.0]));
    let missing = Reference {
        set: "mismatch".to_string(),
        ..reference("t", "0_0.arrow", 2)
    };
    assert_eq!(
        read(missing, 0),
        Err(Unread::Data(
            "missing simulation result 't' of the set 'mismatch'".to_string()
        ))
    );
    // Of a set that no directory was given of.
    let unknown = Reference {
        set: "other".to_string(),
        ..reference("s", "0_0.arrow", 2)
    };
    assert_eq!(
        read(unknown, 0),
        Err(Unread::Data(
            "missing simulation result 's' of the set 'other'".to_string()
        ))
    );
    assert_eq!(plots.failure(), None);
    let _ = std::fs::remove_dir_all(first);
}

#[test]
fn what_the_data_holds_wrongly_is_the_datas() {
    let results = scratch("data");
    let session = results.join("s");
    written(
        &session.join("0_0.arrow"),
        &[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]],
    );
    std::fs::write(session.join("empty.arrow"), b"").expect("written");
    std::fs::write(
        session.join("junk.arrow"),
        b"not an Arrow file at all, and long enough",
    )
    .expect("written");
    let plots = directories(vec![results.clone()], vec![]);
    let read = |session: &str, file: &str, points: u64, index: usize| {
        plots
            .plot(reference(session, file, points))
            .expect("named")
            .vector(index)
            .map(real)
    };
    assert_eq!(
        read("s2", "0_0.arrow", 3, 0),
        Err(Unread::Data(
            "missing simulation result 's2' of the set 'ordinary'".to_string()
        ))
    );
    assert_eq!(
        read("s", "0_2.arrow", 3, 0),
        Err(Unread::Data(
            "the session 's' has no plot '0_2.arrow'".to_string()
        ))
    );
    assert_eq!(
        read("s", "empty.arrow", 3, 0),
        Err(Unread::Data(
            "'empty.arrow' of 's' doesn't read as a plot: the file is empty".to_string()
        ))
    );
    assert!(
        matches!(read("s", "junk.arrow", 3, 0), Err(Unread::Data(why)) if why.starts_with("'junk.arrow' of 's' doesn't read as a plot: ")),
        "a file that isn't one is the data's"
    );
    assert_eq!(
        read("s", "0_0.arrow", 4, 0),
        Err(Unread::Data(
            "'0_0.arrow' of 's' doesn't read as a plot: it has 3 points, where its result says 4"
                .to_string()
        ))
    );
    assert_eq!(
        read("s", "0_0.arrow", 3, 2),
        Err(Unread::Data(
            "'0_0.arrow' of 's' doesn't read as a plot: the plot has 2 vectors, and vector 2 was asked for"
                .to_string()
        ))
    );
    assert_eq!(read("s", "0_0.arrow", 3, 1), Ok(vec![4.0, 5.0, 6.0]));
    assert_eq!(plots.failure(), None, "the data's errors fail no program");
    let _ = std::fs::remove_dir_all(results);
}

#[test]
fn what_the_filesystem_fails_to_give_is_the_machines_and_kept() {
    let results = scratch("machine");
    // A file where a session's directory is.
    std::fs::write(results.join("s"), b"a file").expect("written");
    // A directory where a plot's file is.
    written(&results.join("t").join("0_1.arrow"), &[&[1.0]]);
    std::fs::create_dir_all(results.join("t").join("0_0.arrow")).expect("made");
    // A FIFO where a plot's file is, which would block a reader that
    // opened it until a writer came.
    let fifo = std::ffi::CString::new(
        results
            .join("t")
            .join("fifo.arrow")
            .into_os_string()
            .into_encoded_bytes(),
    )
    .expect("a path");
    // SAFETY: `fifo` is a NUL-terminated path that lives across the call.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0, "a FIFO");
    let plots = directories(vec![results.clone()], vec![]);
    for (session, file, why) in [
        ("s", "0_0.arrow", "Not a directory"),
        ("t", "0_0.arrow", "not a regular file"),
        ("t", "fifo.arrow", "not a regular file"),
    ] {
        match plots
            .plot(reference(session, file, 1))
            .expect("named")
            .vector(0)
            .map(real)
        {
            Err(Unread::Io(found)) => assert!(
                found.starts_with(&results.display().to_string()) && found.contains(why),
                "{found}"
            ),
            other => panic!("{session}/{file}: {other:?}"),
        }
    }
    // The first that a read met, which the program fails of.
    assert!(
        plots
            .failure()
            .is_some_and(|why| why.starts_with(&results.join("s").display().to_string())),
        "{:?}",
        plots.failure()
    );
    let _ = std::fs::remove_dir_all(results);
}

#[test]
fn a_plot_opens_at_its_first_read_once_for_its_result() {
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
    // A refusal is kept as well: the file is looked for once for a result.
    let other = plots.plot(reference("s", "0_1.arrow", 2)).expect("named");
    let refused = other.vector(0).map(real);
    written(&results.join("s").join("0_1.arrow"), &[&[1.0, 2.0]]);
    assert_eq!(other.vector(0).map(real), refused);
    // Another result that names the same plot opens it on its own.
    let again = plots.plot(reference("s", "0_1.arrow", 2)).expect("named");
    assert_eq!(again.vector(0).map(real), Ok(vec![1.0, 2.0]));
    let _ = std::fs::remove_dir_all(results);
}

#[test]
fn a_plot_read_of_a_copy_keeps_what_it_read_as_its_file_is_rewritten() {
    let results = scratch("copied");
    let path = results.join("s").join("0_0.arrow");
    written(&path, &[&[1.0, 2.0], &[3.0, 4.0]]);
    let plots = Arc::new(Directories::copying(vec![(
        "ordinary".to_string(),
        results.clone(),
    )]));
    let plot = plots.plot(reference("s", "0_0.arrow", 2)).expect("named");
    assert_eq!(plot.vector(1).map(real), Ok(vec![3.0, 4.0]));
    // Rewritten in place, as another process might: what it maps is its
    // own copy's.
    let mut rewritten = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&path)
        .expect("opened");
    std::io::Write::write_all(&mut rewritten, b"").expect("truncated");
    drop(rewritten);
    assert_eq!(plot.vector(1).map(real), Ok(vec![3.0, 4.0]));
    assert_eq!(plot.vector(0).map(real), Ok(vec![1.0, 2.0]));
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

/// Whether two vectors that a store of memory holds are of the same values,
/// bit for bit.
fn same() -> impl Fn(&Vec<f64>, &Vec<f64>) -> bool {
    |one, other| {
        one.iter()
            .map(|v| v.to_bits())
            .eq(other.iter().map(|v| v.to_bits()))
    }
}

#[test]
fn memory_gives_what_it_holds_and_refuses_the_rest_in_the_directories_words() {
    let mut held = Memory::default();
    let plot = reference("s", "0_0.arrow", 3);
    held.hold(&plot, 1, vec![4.0, 5.0, 6.0], same())
        .expect("held");
    let mut dealt = reference("s", "0_0.arrow", 3);
    dealt.set = "mismatch".to_string();
    held.hold(&dealt, 0, vec![7.0, 8.0, 9.0], same())
        .expect("held");
    assert_eq!(held.vector(&plot, 1), Ok(&vec![4.0, 5.0, 6.0]));
    assert_eq!(held.vector(&dealt, 0), Ok(&vec![7.0, 8.0, 9.0]));
    // What a directory of the same plot's file refuses, in its words.
    let results = scratch("memory");
    written(
        &results.join("s").join("0_0.arrow"),
        &[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]],
    );
    let plots = directories(vec![results.clone()], vec![]);
    for (session, file, points) in [
        ("s2", "0_0.arrow", 3),
        ("s", "0_2.arrow", 3),
        ("s", "0_0.arrow", 4),
        ("..", "0_0.arrow", 3),
        ("s", "a/b", 3),
    ] {
        let wanted = reference(session, file, points);
        let from_files = plots
            .plot(wanted.clone())
            .and_then(|found| found.vector(1).map(real));
        assert_eq!(
            held.vector(&wanted, 1).cloned(),
            from_files,
            "{session} {file} {points}"
        );
    }
    // Of the set `mismatch`, the session that its directories don't hold.
    let mut other_models = reference("s", "0_1.arrow", 3);
    other_models.set = "mismatch".to_string();
    assert_eq!(
        held.vector(&other_models, 0),
        Err(Unread::Data(
            "the session 's' has no plot '0_1.arrow'".to_string()
        ))
    );
    other_models.session = "t".to_string();
    assert_eq!(
        held.vector(&other_models, 0),
        Err(Unread::Data(
            "missing simulation result 't' of the set 'mismatch'".to_string()
        ))
    );
    // A vector of a plot that it holds, which its results didn't name.
    assert_eq!(
        held.vector(&plot, 0),
        Err(Unread::Data(
            "'0_0.arrow' of 's' doesn't read as a plot: its vector 0 isn't held".to_string()
        ))
    );
    let _ = std::fs::remove_dir_all(results);
}

#[test]
fn memory_never_replaces_what_it_holds() {
    let mut held = Memory::default();
    let plot = reference("s", "0_0.arrow", 2);
    held.hold(&plot, 0, vec![1.0, -0.0], same()).expect("held");
    // The same values again, as of another call of the same request.
    held.hold(&plot, 0, vec![1.0, -0.0], same())
        .expect("held once");
    assert_eq!(
        held.hold(&plot, 0, vec![1.0, 0.0], same()),
        Err("vector 0 of '0_0.arrow' of 's' is held of other values than given".to_string())
    );
    assert_eq!(
        held.hold(&reference("s", "0_0.arrow", 3), 1, vec![0.0; 3], same()),
        Err("'0_0.arrow' of 's' is held of 2 points, and given of 3".to_string())
    );
    assert_eq!(held.vector(&plot, 0), Ok(&vec![1.0, -0.0]));
    assert_eq!(
        held.vectors()
            .map(|(reference, index, values)| (reference, index, values.clone()))
            .collect::<Vec<_>>(),
        vec![(plot, 0, vec![1.0, -0.0])]
    );
}
