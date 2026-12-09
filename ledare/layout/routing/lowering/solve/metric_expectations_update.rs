// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes metric_expectations.txtpb from the native solver through the
//! crate `cpsat`: each of metric_corpus.binpb's models minimized from its
//! hint with a budget of 20, and narrowed with a budget of 20, each at the
//! limits that it was recorded at, a work limit of 10 (`CORPUS_LIMITS`),
//! which the crate's tests hold its calls to (metric_expectations.proto). Run it where
//! OR-Tools, cpsat.h or the corpus changes what the calls give:
//!
//! ```text
//! bazel run //ledare/layout/routing/lowering/solve:metric_expectations_update
//! ```

use std::ffi::c_int;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cpsat::{Objective, Outcome, Rows, SolveLimits, minimize, narrow};
use metric_corpus_rust_proto::ledare::routing::MetricCorpus;
use sha2::{Digest, Sha256};

/// The limits of every call on the corpus: the work limit of 10 that it was
/// recorded at, a build's then and a narrowing's now, with a build's
/// conflicts and workers, so that a raised build's work limit doesn't move
/// what the calls give (cpsat_tests.rs's copy holds the same).
const CORPUS_LIMITS: SolveLimits = SolveLimits {
    work: 10.0,
    ..SolveLimits::DEFAULT
};

const PACKAGE: &str = "ledare/layout/routing/lowering";

const HEADER: &str = "\
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# proto-file: ledare/layout/routing/lowering/metric_expectations.proto
# proto-message: ledare.routing.MetricExpectations
#
# What the native solver gave, through the crate `cpsat`, on each of
# metric_corpus.binpb's models, minimized from its hint and narrowed, each
# with a budget of 20, which cpsat_tests.rs holds the crate's calls to.
# Written by metric_expectations_update.rs; don't edit it by hand.

";

/// One call's answer, as metric_expectations.proto's `MetricExpectation`
/// holds it.
struct Call {
    layout: String,
    number: i32,
    call: &'static str,
    outcome: i32,
    objective: i64,
    point_sha256: String,
    work_bits: u64,
    conflicts: i64,
    rows: Vec<i32>,
    solves: i32,
}

/// `point`'s SHA-256, its values as little-endian int64s, in hex.
fn sha256(point: &[i64]) -> String {
    let bytes: Vec<u8> = point.iter().flat_map(|v| v.to_le_bytes()).collect();
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// cpsat.h's `Outcome`, by its value.
fn outcome_value(outcome: Outcome) -> i32 {
    match outcome {
        Outcome::Optimal => 0,
        Outcome::Infeasible => 1,
        Outcome::Unanchored => 2,
        Outcome::WorkLimit => 3,
        Outcome::Budget => 4,
        Outcome::ConflictLimit => 5,
    }
}

/// What the solver gives on each of `corpus`'s models: its minimum from its
/// hint, then its narrowing.
fn calls(corpus: &MetricCorpus) -> Vec<Call> {
    let mut found = Vec::new();
    for model in &corpus.models {
        let rows = Rows {
            starts: &model.starts,
            columns: &model.columns,
            coefficients: &model.coefficients,
            lower: &model.lower,
            upper: &model.upper,
            column_lower: &model.column_lower,
            column_upper: &model.column_upper,
            enforcement_column: &[],
            enforcement_negated: &[],
        };
        let objective = Objective {
            columns: &model.objective,
            costs: &model.costs,
        };
        let at = format!("{} {}", model.layout, model.number);
        let solution = minimize(&rows, &objective, &model.hint, 20.0, CORPUS_LIMITS)
            .unwrap_or_else(|fault| panic!("{at}: {fault}"));
        found.push(Call {
            layout: model.layout.clone(),
            number: model.number,
            call: "minimize",
            outcome: outcome_value(solution.outcome),
            objective: solution.objective,
            point_sha256: sha256(&solution.point),
            work_bits: solution.work.to_bits(),
            conflicts: solution.conflicts,
            rows: Vec::new(),
            solves: 0,
        });
        let conflict =
            narrow(&rows, 20.0, CORPUS_LIMITS).unwrap_or_else(|fault| panic!("{at}: {fault}"));
        found.push(Call {
            layout: model.layout.clone(),
            number: model.number,
            call: "narrow",
            outcome: outcome_value(conflict.outcome),
            objective: 0,
            point_sha256: String::new(),
            work_bits: conflict.work.to_bits(),
            conflicts: conflict.conflicts,
            rows: conflict.rows,
            solves: conflict.solves,
        });
    }
    found
}

/// `text` as a protobuf text format string, quoted, with what isn't
/// printable ASCII escaped.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for byte in text.bytes() {
        match byte {
            b'"' => out.push_str("\\\""),
            b'\'' => out.push_str("\\'"),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            b' '..=b'~' => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "\\{byte:03o}");
            }
        }
    }
    out.push('"');
    out
}

/// `calls` in protobuf's text format, as Python's `text_format` writes a
/// `MetricExpectations`: the fields in their numbers' order, each that
/// holds its type's default left out.
fn text(calls: &[Call]) -> String {
    let mut out = String::new();
    for call in calls {
        out.push_str("calls {\n");
        let mut field = |name: &str, value: String| {
            let _ = writeln!(out, "  {name}: {value}");
        };
        if !call.layout.is_empty() {
            field("layout", quoted(&call.layout));
        }
        if call.number != 0 {
            field("number", call.number.to_string());
        }
        field("call", quoted(call.call));
        if call.outcome != 0 {
            field("outcome", call.outcome.to_string());
        }
        if call.objective != 0 {
            field("objective", call.objective.to_string());
        }
        if !call.point_sha256.is_empty() {
            field("point_sha256", quoted(&call.point_sha256));
        }
        if call.work_bits != 0 {
            field("work_bits", call.work_bits.to_string());
        }
        if call.conflicts != 0 {
            field("conflicts", call.conflicts.to_string());
        }
        for row in &call.rows {
            field("rows", row.to_string());
        }
        if call.solves != 0 {
            field("solves", call.solves.to_string());
        }
        out.push_str("}\n");
    }
    out
}

/// Writes `data` to `path` whole or not at all: into a file beside it,
/// synced, then renamed over it, so that a write that fails, a full disk or
/// a limit on a file's size among them, leaves the file that stood there as
/// it was, and the file beside it removed.
fn written(path: &Path, data: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let mut partial = name.to_os_string();
    partial.push(format!(".{}.partial", std::process::id()));
    let beside = path.with_file_name(partial);
    let wrote = File::create_new(&beside)
        .and_then(|mut file| {
            file.write_all(data)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&beside, path));
    if wrote.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    wrote
}

// The signal that a write past the file-size limit raises, on Linux, the
// one platform that the build targets, and its disposition that ignores it
// (signal.h's SIGXFSZ and SIG_IGN), as `lower` ignores it.
const SIGXFSZ: c_int = 25;
const SIG_IGN: usize = 1;

unsafe extern "C" {
    /// signal(2), from the C library that the standard library links.
    fn signal(signum: c_int, handler: usize) -> usize;
}

fn main() -> ExitCode {
    // A write past the file-size limit then fails with EFBIG, which the
    // updater reports, rather than the signal ending it with the file beside
    // the expectations left behind.
    // SAFETY: setting a signal's disposition to ignored, before any thread
    // starts, runs no handler.
    unsafe {
        signal(SIGXFSZ, SIG_IGN);
    }
    let corpus = build_decode::decode::<MetricCorpus>(include_bytes!(env!("METRIC_CORPUS")))
        .expect("the corpus decodes");
    let workspace = std::env::var_os("BUILD_WORKSPACE_DIRECTORY")
        .expect("run with `bazel run`, which names the workspace");
    let path: PathBuf = [
        workspace,
        PACKAGE.into(),
        "metric_expectations.txtpb".into(),
    ]
    .iter()
    .collect();
    let text = format!("{HEADER}{}", text(&calls(&corpus)));
    match written(&path, text.as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "metric_expectations_update: can't write {}: {error}; it is as it was",
                path.display()
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "metric_expectations_update_tests.rs"]
mod tests;
