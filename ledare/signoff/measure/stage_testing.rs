// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fixtures of a pool's stages that the tests of both crates share,
//! `signoff_prepared`'s and `signoff_layout_pools`': the test's runfiles
//! (`runfile`), gf180mcuD's descriptor among them (`gf180`); a pool's results written as the solver
//! writes them, each session's directory of its files, of raw plots given by
//! name (`write_result`), an operating point's among them; and a directory
//! of the test's own (`Scratch`).

use std::path::Path;

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
use simulator_facts_rust_proto::ledare::SimulatorFacts;

use crate::testing::raw;

/// The path of the runfile that the environment's `variable` names.
pub fn runfile_path(variable: &str) -> std::path::PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the runfile's path");
    runfiles.rlocation(&path).expect("the runfile")
}

/// The runfile that the environment's `variable` names, its bytes.
pub fn runfile(variable: &str) -> Vec<u8> {
    std::fs::read(runfile_path(variable)).expect("the runfile's bytes")
}

/// gf180mcuD's descriptor.
pub fn gf180() -> Pdk {
    Pdk::decode_from_slice(&runfile("GF180MCUD_DESCRIPTOR")).expect("the descriptor")
}

/// What Ledare's planning reads of gf180mcuD's simulator, its corners
/// among them.
pub fn gf180_facts() -> SimulatorFacts {
    SimulatorFacts::decode_from_slice(&runfile("GF180MCUD_FACTS")).expect("the simulator's facts")
}

/// The result of the request `digest` in `directory`, as the solver writes
/// it, the session's directory of its files: of each output, its name and
/// its bytes, a `.raw` one a raw plot.
pub fn write_result(directory: &Path, digest: &str, outputs: &[(&str, Vec<u8>)]) {
    let given: Vec<(&str, &[u8])> = outputs
        .iter()
        .map(|(name, bytes)| (*name, bytes.as_slice()))
        .collect();
    session_testing::write_session(&directory.join(digest), digest, &given);
}

/// An operating point's raw plot of the real `vectors`, each its name and
/// its value.
pub fn operating_point(vectors: &[(&str, f64)]) -> Vec<u8> {
    let given: Vec<(&str, Vec<(f64, f64)>)> = vectors
        .iter()
        .map(|(name, value)| (*name, vec![(*value, 0.0)]))
        .collect();
    raw("Operating Point", &given, false)
}

/// A temporary directory of the test's own, removed when dropped.
pub struct Scratch(pub std::path::PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let base = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
        let path = base.join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a scratch directory");
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
