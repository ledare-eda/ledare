// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Sessions' results for the Rust tests of their readers, written as the
//! kernel (toolbox/ngspice/solver) writes them, of outputs that a test makes:
//! a raw plot's Arrow file (`write_plot`), read back (`plot`), and a
//! session's directory of its protobuf and its plots' files
//! (`write_session`); and the kernel run into a session's directory as a
//! solver action runs it (`simulate`). A raw plot is read with `raw_plot`,
//! which names its vectors in lower case, as the kernel does, and written
//! with `waveforms_write`. Test-only.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use buffa::Message;
use session_buffa_proto::ledare::sim::{SessionRequest, SessionResult, Waveform};
use waveforms_read::Waveforms;
use waveforms_write::{Plot, Vector, write_columns};

/// The file of a session's protobuf in its directory (the kernel's
/// `SESSION`).
pub const SESSION: &str = "session.binpb";

/// Writes the Arrow file at `path` of `raw`, a binary raw plot of one plot,
/// as the kernel writes it; or, where `raw` is no one plot, `raw` itself,
/// which the reader refuses. True where it wrote a plot.
pub fn write_plot(path: &Path, raw: &[u8]) -> bool {
    let Ok(plots) = raw_plot::read(raw) else {
        std::fs::write(path, raw).expect("a plot's file");
        return false;
    };
    let [found] = plots.as_slice() else {
        std::fs::write(path, raw).expect("a plot's file");
        return false;
    };
    let plot = Plot {
        name: found.name.clone(),
        complex: found.complex,
        vectors: found
            .variables
            .iter()
            .map(|variable| Vector {
                name: variable.name.clone(),
                kind: variable.kind.clone(),
                // A raw plot states no unit.
                unit: String::new(),
            })
            .collect(),
    };
    let mut columns: Vec<Vec<f64>> = Vec::new();
    for index in 0..found.variables.len() {
        match found.vector(index) {
            raw_plot::Vector::Real(values) => columns.push(values),
            raw_plot::Vector::Complex(values) => {
                columns.push(values.iter().map(|(re, _)| *re).collect());
                columns.push(values.iter().map(|(_, im)| *im).collect());
            }
        }
    }
    if plot.vectors.is_empty() {
        std::fs::write(path, raw).expect("a plot's file");
        return false;
    }
    let given: Vec<&[f64]> = columns.iter().map(Vec::as_slice).collect();
    write_columns(&plot, &given, File::create(path).expect("a plot's file"))
        .expect("a plot written");
    true
}

/// A directory of the test's own, in its temporary directory, which Bazel
/// removes after it.
fn scratch() -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let base: PathBuf =
        std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
    let path = base.join(format!(
        "session_testing-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&path).expect("a directory");
    path
}

/// The plot of `raw`, a binary raw plot of one plot, written as the kernel
/// writes it in a file of the test's own, which it never changes, and
/// mapped.
pub fn plot(raw: &[u8]) -> Waveforms {
    let path = scratch().join("plot.arrow");
    assert!(write_plot(&path, raw), "one raw plot");
    // SAFETY: the file is this test's own, written above, and nothing
    // modifies or truncates it.
    unsafe { Waveforms::open(&path) }.expect("a plot's file")
}

/// The file name of the plot output `name`: `name` with `.raw` replaced by
/// `.arrow`.
pub fn plot_file(name: &str) -> String {
    format!(
        "{}.arrow",
        name.strip_suffix(".raw")
            .expect("a plot's output ends with .raw")
    )
}

/// Writes a session's files in `directory`, which is made, as the kernel
/// writes them, of `outputs`, each its name and its bytes: its protobuf, of
/// `digest` and of each output whose name doesn't end with `.raw`, as text;
/// and each `.raw` output's Arrow file (`write_plot`).
pub fn write_session(directory: &Path, digest: &str, outputs: &[(&str, &[u8])]) {
    std::fs::create_dir_all(directory).expect("a session's directory");
    let mut result = SessionResult {
        request_digest: digest.to_string(),
        ..Default::default()
    };
    for (name, bytes) in outputs {
        if name.ends_with(".raw") {
            write_plot(&directory.join(plot_file(name)), bytes);
        } else {
            result.waveforms.push(Waveform {
                name: name.to_string(),
                raw: bytes.to_vec(),
                ..Default::default()
            });
        }
    }
    std::fs::write(directory.join(SESSION), result.encode_to_vec()).expect("a session's protobuf");
}

/// Runs the solver's kernel, `kernel`, on the request at `request` with the
/// models in `models`, as a solver action runs it (simulation.bzl's
/// `_solve`), writing the session's files in `directory`, which is made:
/// its protobuf, and each plot output's Arrow file, given as the template
/// declares them; with a deadline of 600 s.
pub fn simulate(kernel: &Path, request: &Path, directory: &Path, models: &Path) -> Output {
    let given = SessionRequest::decode_from_slice(&std::fs::read(request).expect("the request"))
        .expect("a request");
    std::fs::create_dir_all(directory).expect("the session's directory");
    let plots: Vec<String> = given
        .outputs
        .iter()
        .filter(|output| !output.text)
        .map(|output| {
            format!(
                "--plot={}",
                directory.join(plot_file(&output.name)).display()
            )
        })
        .collect();
    Command::new(kernel)
        .arg(format!("--request={}", request.display()))
        .arg(format!("--output={}", directory.join(SESSION).display()))
        .args(plots)
        .arg(format!("--model-root={}", models.display()))
        .arg("--timeout-s=600")
        .output()
        .expect("the kernel")
}
