//! The parity gate of the routing's cases built in Rust: each ported case's
//! requests held byte for byte to the requests that its Python test made,
//! as the recorder of the lowering's requests recorded them at a base, each
//! entry `<dir>/tests/<case>.binpb` (lowering_corpus.proto's
//! `CorpusEntry`). Each package of cases runs it as a program of its own on
//! its cases (`run`), the recorder at the base and the program at the head,
//! both from the top of the checkout, their paths relative to where
//! `bazel run` runs:
//!
//!     bazel run //framework_tests:lowering_requests_record -- --output=<dir>
//!     bazel run //ledare/layout/routing/lowering:cases_parity -- <dir>
//!     bazel run //ledare/layout/draw/lowering_cases:rows_cases_parity -- <dir>
//!
//! It first holds the gate's cases to the tests that it ports, each a
//! module, a class or a test by its dotted name, which the gate's program
//! names, as no case's run can: it says of each recorded entry of a test
//! that the gate ports that no case is, and of each case of no test that it
//! ports. Then it says of each case whether its requests are the
//! recording's, the first that differs where one does and at which byte,
//! then how many cases are equal. It ends 1 where any differs, its
//! recording is missing or the ids aren't the same, 2 on a wrong command
//! line. `--built=<dir>` writes each built request there too, as
//! `<case>.<n>.binpb`, for a reader to compare. Step 17 deletes it with the
//! recorder.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use lowering_rust_proto::ledare::lowering;

/// A varint of `bytes` at `at`, and where it ends.
fn varint(bytes: &[u8], mut at: usize) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(at)?;
        at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some((value, at));
        }
    }
    None
}

/// The requests of a recorded entry (lowering_corpus.proto's
/// `CorpusEntry`, its field 2), each as the recorder wrote its bytes; its
/// name, field 1, and any other field skipped.
fn recorded_requests(entry: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut requests = Vec::new();
    let mut at = 0;
    while at < entry.len() {
        let (tag, after) = varint(entry, at)?;
        let (number, wire) = (tag >> 3, tag & 7);
        at = match wire {
            0 => varint(entry, after)?.1,
            1 => after + 8,
            5 => after + 4,
            2 => {
                let (length, start) = varint(entry, after)?;
                let end = start.checked_add(usize::try_from(length).ok()?)?;
                if number == 2 {
                    requests.push(entry.get(start..end)?.to_vec());
                }
                end
            }
            _ => return None,
        };
    }
    Some(requests)
}

/// Where `a` and `b` first differ.
fn first_difference(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()))
}

/// Whether `case`'s `built` requests are its recording's, in `dir`'s
/// entries, said on stdout.
fn held(dir: &Path, case: &str, built: &[Vec<u8>]) -> bool {
    let path = dir.join("tests").join(format!("{case}.binpb"));
    let Ok(entry) = std::fs::read(&path) else {
        println!("{case}: no recording at {}", path.display());
        return false;
    };
    let Some(recorded) = recorded_requests(&entry) else {
        println!("{case}: its recording isn't an entry");
        return false;
    };
    if recorded.len() != built.len() {
        println!(
            "{case}: {} requests built, {} recorded",
            built.len(),
            recorded.len()
        );
        return false;
    }
    for (n, (b, r)) in built.iter().zip(&recorded).enumerate() {
        if b != r {
            println!(
                "{case}: request {n} differs at byte {} ({} bytes built, {} recorded)",
                first_difference(b, r),
                b.len(),
                r.len()
            );
            return false;
        }
    }
    println!("{case}: equal, {} requests", built.len());
    true
}

/// Whether the test `id` is of `name`, a module, a class or a test by its
/// dotted name: `name` itself or under it.
fn of(id: &str, name: &str) -> bool {
    id.strip_prefix(name)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The ids of the entries in `dir`'s recording, each its file's name less
/// `.binpb`, sorted; none where it holds no entries' directory.
fn recorded_ids(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir.join("tests")) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".binpb").map(str::to_owned)
        })
        .collect();
    ids.sort();
    ids
}

/// Where `cases`' ids aren't those of the tests that `ported` names, each a
/// module, a class or a test by its dotted name: the cases of none of them,
/// in their order, and the recorded entries in `dir` of one that no case
/// is, by their ids, sorted. Both are empty where each recorded entry of a
/// test that the gate ports is a case and each case is of one.
pub fn strays(dir: &Path, ported: &[&str], cases: &[&str]) -> (Vec<String>, Vec<String>) {
    let unported = cases
        .iter()
        .filter(|case| !ported.iter().any(|name| of(case, name)))
        .map(|case| (*case).to_owned())
        .collect();
    let uncased = recorded_ids(dir)
        .into_iter()
        .filter(|id| ported.iter().any(|name| of(id, name)) && !cases.contains(&id.as_str()))
        .collect();
    (unported, uncased)
}

/// The gate's run, its command line `std::env::args()`'s, of the program
/// `name`, on `cases`, each ported case by its Python test's id with the
/// requests that it builds, in their order, and `ported`, the tests that
/// the gate ports, each a module, a class or a test by its dotted name,
/// every recorded entry of which is to be a case: how the program ends.
pub fn run(
    name: &str,
    ported: &[&str],
    cases: &[(&str, Vec<lowering::LoweringRequest>)],
) -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut written: Option<PathBuf> = None;
    for argument in std::env::args().skip(1) {
        match argument.strip_prefix("--built=") {
            Some(path) => written = Some(PathBuf::from(path)),
            None if dir.is_none() && !argument.starts_with("--") => {
                dir = Some(PathBuf::from(argument));
            }
            None => {
                eprintln!("usage: {name} [--built=<dir>] <recording's dir>");
                return ExitCode::from(2);
            }
        }
    }
    let Some(dir) = dir else {
        eprintln!("usage: {name} [--built=<dir>] <recording's dir>");
        return ExitCode::from(2);
    };
    // `bazel run` runs it in its runfiles: the paths given are relative to
    // where it was invoked.
    let here = std::env::var_os("BUILD_WORKING_DIRECTORY").map(PathBuf::from);
    let place = |path: PathBuf| match &here {
        Some(here) if path.is_relative() => here.join(path),
        _ => path,
    };
    let dir = place(dir);
    let written = written.map(place);
    let ids: Vec<&str> = cases.iter().map(|(case, _)| *case).collect();
    let (unported, uncased) = strays(&dir, ported, &ids);
    for case in &unported {
        println!("{case}: a case of no test that the gate ports");
    }
    for id in &uncased {
        println!("{id}: recorded, of a test that the gate ports, and no case");
    }
    let same = unported.is_empty() && uncased.is_empty();
    let mut equal = 0;
    for (case, requests) in cases {
        let built: Vec<Vec<u8>> = requests.iter().map(Message::encode_to_vec).collect();
        if let Some(out) = &written {
            std::fs::create_dir_all(out).expect("the built requests' directory");
            for (n, bytes) in built.iter().enumerate() {
                std::fs::write(out.join(format!("{case}.{n}.binpb")), bytes)
                    .expect("a built request written");
            }
        }
        if held(&dir, case, &built) {
            equal += 1;
        }
    }
    println!("{equal} of {} cases equal", cases.len());
    if !same {
        println!("the cases aren't the tests that the gate ports, as recorded");
    }
    if same && equal == cases.len() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
