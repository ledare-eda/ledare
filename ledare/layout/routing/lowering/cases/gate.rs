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
//! It says of each case whether its requests are the recording's, the first
//! that differs where one does and at which byte, then how many cases are
//! equal; it ends 1 where any differs or its recording is missing, 2 on a
//! wrong command line. `--built=<dir>` writes each built request there too,
//! as `<case>.<n>.binpb`, for a reader to compare. Step 17 deletes it with
//! the recorder.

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

/// The gate's run, its command line `std::env::args()`'s, of the program
/// `name`, on `cases`, each ported case by its Python test's id with the
/// requests that it builds, in their order: how the program ends.
pub fn run(name: &str, cases: &[(&str, Vec<lowering::LoweringRequest>)]) -> ExitCode {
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
    if equal == cases.len() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
