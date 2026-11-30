// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Streaming Rust comparator for compiled `ledare.measurements.Responses` files
//! (`//ledare/sim/compile:compare_responses`, proposals/measurement_api.md Step
//! 4f-2).
//!
//! Supports two modes:
//!
//! 1. `compare_responses pair --plans=<path> --python=<path> --rust=<path>`
//!    Streams the three `Responses` binary protobuf files record-by-record
//!    (never loading whole >1 GiB response files into RAM), takes a raw-bytes
//!    fast path per `Response`, falls back to full field-by-field and
//!    normalized whole-message byte comparison with Decided 4 structural Monte
//!    Carlo pairing on any difference, rejects non-finite float values (and
//!    compares finite float bits via `f64::to_bits()`), and never counts
//!    refusals/done/passthrough-error responses as compared request bytes.
//!
//! 2. `compare_responses pool --compile-python=<bin> --compile-rust=<bin>
//!     --cell-devices=<path> --manifest=<path> --stages=<N>
//!     [--empty-pool | --expected-type=<t>...] [--inputs=<t>=<path>...]
//!     [--plans=<stage>=<t>=<path>...] [--final-plans=<t>=<path>...]`
//!    Independently derives required inventories from the raw round plan files
//!    (`0..=stages`) and `Preparation` manifest, runs `:compile` and
//!    `:compile_rust` **sequentially** on every `(type, stage)` round (passing
//!    `--subset` for `stage > 0`, including the terminal `stage == stages`
//!    round's `done` and `error` responses), streams each output pair through
//!    `compare_response_files` before deleting temporary outputs, and verifies
//!    1:1 round/plan/manifest/session/stress coverage.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU64, Ordering};

use buffa::Message;
use dealt_mc::strip_dealt_mc;
use lexopt::Arg;
use preparation_rust_proto::ledare::spec::{
    Preparation, PreparedInvocation, PreparedSession, StressedModule, StressedSession,
    WorkflowState,
};
use protocol_rust_proto::ledare::measurements::{
    CompileInputs, Planned, PlannedSimulation, Response, response,
};
use sha2::{Digest as _, Sha256};

#[cfg(test)]
#[path = "compare_responses_tests.rs"]
mod tests;

/// Wire tag for `Responses.responses` (field 1, wire type 2 = length-delimited).
const RESPONSES_FIELD_TAG: u8 = (1 << 3) | 2;

const USAGE: &str = "\
usage:
  compare_responses pair --plans=<path> --python=<path> --rust=<path>
  compare_responses pool --compile-python=<bin> --compile-rust=<bin> \
--cell-devices=<path> --manifest=<path> --stages=<N> \
[--print-rust-digests] [--empty-pool | --expected-type=<t>...] \
[--inputs=<t>=<path>...] [--plans=<stage>=<t>=<path>...] \
[--final-plans=<t>=<path>...]";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Result<Self, String> {
        let base = std::env::var_os("TEST_TMPDIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let pid = std::process::id();
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = base.join(format!("{prefix}_{pid}_{seq}"));
        fs::create_dir_all(&path)
            .map_err(|e| format!("create temp dir {}: {e}", path.display()))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// One length-delimited `Responses.responses` (field 1) record, retaining the
/// exact outer framing bytes (`tag + raw length varint`) alongside the payload
/// so wire-level framing differences (such as extended length varints) cannot
/// be lost before comparison.
#[derive(Debug, PartialEq, Eq)]
struct RawRecord {
    frame_prefix: Vec<u8>,
    payload: Vec<u8>,
}

/// Strict streaming wire reader for `ledare.measurements.Responses` (`repeated Response responses = 1`).
///
/// Reads one raw length-delimited `Response` record at a time without loading
/// the full file into memory. Refuses unexpected tags, truncated varints,
/// non-minimal (extended) varints, varint overflows, and truncated payloads
/// without allocating unbounded memory from a corrupt declared length.
struct ResponseStream<R: BufRead> {
    reader: R,
    label: String,
    index: usize,
}

struct HashingReader<R: Read> {
    inner: R,
    hasher: Sha256,
    bytes_read: u64,
}

impl<R: Read> HashingReader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            bytes_read: 0,
        }
    }

    fn finish(self) -> (u64, String) {
        let digest = self.hasher.finalize();
        let mut out = String::with_capacity(64);
        for byte in digest {
            let _ = write!(&mut out, "{byte:02x}");
        }
        (self.bytes_read, out)
    }
}

impl<R: Read> Read for HashingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
            self.bytes_read += n as u64;
        }
        Ok(n)
    }
}

impl ResponseStream<BufReader<File>> {
    fn open(path: &Path, label: &str) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("open {label} {}: {e}", path.display()))?;
        Ok(Self {
            reader: BufReader::with_capacity(1 << 20, file),
            label: format!("{label} ({})", path.display()),
            index: 0,
        })
    }
}

impl ResponseStream<BufReader<HashingReader<File>>> {
    fn open_hashing(path: &Path, label: &str) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("open {label} {}: {e}", path.display()))?;
        Ok(Self {
            reader: BufReader::with_capacity(1 << 20, HashingReader::new(file)),
            label: format!("{label} ({})", path.display()),
            index: 0,
        })
    }

    fn finish_hash(self) -> (u64, String) {
        debug_assert!(self.reader.buffer().is_empty());
        self.reader.into_inner().finish()
    }
}

impl<R: BufRead> ResponseStream<R> {
    #[cfg(test)]
    fn from_reader(reader: R, label: impl Into<String>) -> Self {
        Self {
            reader,
            label: label.into(),
            index: 0,
        }
    }

    fn read_varint(&mut self) -> Result<(u64, Vec<u8>), String> {
        let mut value = 0u64;
        let mut shift = 0u32;
        let mut raw = Vec::with_capacity(10);
        let mut byte = [0u8; 1];
        for _ in 0..10 {
            self.reader.read_exact(&mut byte).map_err(|e| {
                format!(
                    "{}: truncated varint at response[{}]: {e}",
                    self.label, self.index
                )
            })?;
            let b = byte[0];
            raw.push(b);
            if shift == 63 && b > 1 {
                return Err(format!(
                    "{}: varint overflow at response[{}]",
                    self.label, self.index
                ));
            }
            value |= u64::from(b & 0x7f) << shift;
            if (b & 0x80) == 0 {
                if raw.len() > 1 && b == 0 {
                    return Err(format!(
                        "{}: non-minimal varint length at response[{}]: {:02x?}",
                        self.label, self.index, raw
                    ));
                }
                return Ok((value, raw));
            }
            shift += 7;
        }
        Err(format!(
            "{}: varint exceeded 10 bytes at response[{}]",
            self.label, self.index
        ))
    }

    fn next_record(&mut self) -> Result<Option<RawRecord>, String> {
        let mut tag = [0u8; 1];
        match self.reader.read_exact(&mut tag) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => return Ok(None),
            Err(err) => {
                return Err(format!(
                    "{}: read error at response[{}]: {err}",
                    self.label, self.index
                ));
            }
        }
        if tag[0] != RESPONSES_FIELD_TAG {
            return Err(format!(
                "{}: unexpected protobuf field tag 0x{:02x} at response[{}] (expected 0x{:02x})",
                self.label, tag[0], self.index, RESPONSES_FIELD_TAG
            ));
        }
        let (len_u64, raw_varint) = self.read_varint()?;
        let mut frame_prefix = Vec::with_capacity(1 + raw_varint.len());
        frame_prefix.push(tag[0]);
        frame_prefix.extend_from_slice(&raw_varint);

        // Read in bounded chunks rather than pre-allocating `len_u64` bytes so a
        // corrupt declared length (e.g. `u64::MAX`) reports truncation cleanly
        // with exit 1 instead of panicking with capacity overflow.
        const MAX_INITIAL_ALLOC: usize = 1 << 20;
        let init_cap = usize::try_from(len_u64)
            .unwrap_or(MAX_INITIAL_ALLOC)
            .min(MAX_INITIAL_ALLOC);
        let mut payload = Vec::with_capacity(init_cap);
        let mut remaining = len_u64;
        let mut chunk = [0u8; 65536];
        while remaining > 0 {
            let want = usize::try_from(remaining.min(chunk.len() as u64)).expect("<= 65536");
            let n = self.reader.read(&mut chunk[..want]).map_err(|e| {
                format!(
                    "{}: read error at response[{}] payload: {e}",
                    self.label, self.index
                )
            })?;
            if n == 0 {
                return Err(format!(
                    "{}: truncated response[{}] payload (declared {len_u64} bytes, got {} bytes)",
                    self.label,
                    self.index,
                    payload.len()
                ));
            }
            payload.extend_from_slice(&chunk[..n]);
            remaining -= n as u64;
        }
        self.index += 1;
        Ok(Some(RawRecord {
            frame_prefix,
            payload,
        }))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ComparisonStats {
    rounds: usize,
    responses: usize,
    planned_simulations: usize,
    byte_identical: usize,
    mc_mismatch: usize,
    differing_mc_sims: usize,
    done_responses: usize,
    passthrough_errors: usize,
    compile_refusals: usize,
    compared_request_bytes: u64,
}

impl ComparisonStats {
    fn add_assign(&mut self, other: &Self) {
        self.rounds += other.rounds;
        self.responses += other.responses;
        self.planned_simulations += other.planned_simulations;
        self.byte_identical += other.byte_identical;
        self.mc_mismatch += other.mc_mismatch;
        self.differing_mc_sims += other.differing_mc_sims;
        self.done_responses += other.done_responses;
        self.passthrough_errors += other.passthrough_errors;
        self.compile_refusals += other.compile_refusals;
        self.compared_request_bytes += other.compared_request_bytes;
    }
}

/// Compact summary of one compared `PlannedSimulation` (without retaining
/// `SessionRequest` bytes in memory).
#[derive(Clone, Debug)]
struct ComparedSim {
    py_session: PreparedSession,
    rust_digest: String,
    stressed: Option<StressedSession>,
    differing_mc: bool,
}

#[derive(Clone, Debug)]
enum ComparedOutcome {
    Planned(Vec<ComparedSim>),
    Done(Vec<u8>),
    PassthroughError,
    CompileRefusal,
}

#[derive(Clone, Debug)]
struct RoundComparison {
    stats: ComparisonStats,
    outcomes: BTreeMap<String, ComparedOutcome>,
}

fn check_stressed_metadata(
    ctx: &str,
    side: &str,
    sess: &PreparedSession,
    stressed: &StressedSession,
) -> Result<(), String> {
    if stressed.digest != sess.digest
        || stressed.mismatch_models != sess.mismatch_models
        || stressed.read_back != sess.read_back
        || stressed.mosfets != sess.mosfets
        || stressed.fingers != sess.fingers
    {
        return Err(format!(
            "{ctx}: {side} StressedSession metadata inconsistent with PreparedSession"
        ));
    }
    Ok(())
}

fn check_stressed_modules_finite(ctx: &str, mods: &[StressedModule]) -> Result<(), String> {
    for (idx, m) in mods.iter().enumerate() {
        for (s_idx, &s) in m.scales.iter().enumerate() {
            if !s.is_finite() {
                return Err(format!(
                    "{ctx}: StressedSession module[{idx}].scales[{s_idx}] is non-finite: {s:?}"
                ));
            }
        }
    }
    Ok(())
}

fn check_stressed_modules_equal(
    ctx: &str,
    py_mods: &[StressedModule],
    rs_mods: &[StressedModule],
) -> Result<(), String> {
    if py_mods.len() != rs_mods.len() {
        return Err(format!(
            "{ctx}: StressedSession module count mismatch: python={}, rust={}",
            py_mods.len(),
            rs_mods.len()
        ));
    }
    for (idx, (py_m, rs_m)) in py_mods.iter().zip(rs_mods.iter()).enumerate() {
        if py_m.module != rs_m.module
            || py_m.instances != rs_m.instances
            || py_m.scaled != rs_m.scaled
        {
            return Err(format!(
                "{ctx}: StressedSession module[{idx}] metadata mismatch: \
                 python=({:?}, {}, {}), rust=({:?}, {}, {})",
                py_m.module, py_m.instances, py_m.scaled, rs_m.module, rs_m.instances, rs_m.scaled
            ));
        }
        if py_m.scales.len() != rs_m.scales.len() {
            return Err(format!(
                "{ctx}: StressedSession module[{idx}] scales count mismatch: python={}, rust={}",
                py_m.scales.len(),
                rs_m.scales.len()
            ));
        }
        for (s_idx, (&py_s, &rs_s)) in py_m.scales.iter().zip(rs_m.scales.iter()).enumerate() {
            if !py_s.is_finite() || !rs_s.is_finite() {
                return Err(format!(
                    "{ctx}: StressedSession module[{idx}].scales[{s_idx}] is non-finite: \
                     python={py_s:?}, rust={rs_s:?}"
                ));
            }
            if py_s.to_bits() != rs_s.to_bits() {
                return Err(format!(
                    "{ctx}: StressedSession module[{idx}].scales[{s_idx}] bit mismatch: \
                     python={py_s:?} (0x{:016x}), rust={rs_s:?} (0x{:016x})",
                    py_s.to_bits(),
                    rs_s.to_bits()
                ));
            }
        }
    }
    Ok(())
}

fn check_state_equal(
    ctx: &str,
    label: &str,
    expected: Option<&WorkflowState>,
    actual: Option<&WorkflowState>,
) -> Result<(), String> {
    match (expected, actual) {
        (None, None) => Ok(()),
        (Some(a), Some(b)) => {
            if a.encode_to_vec() != b.encode_to_vec() {
                Err(format!("{ctx}: {label} WorkflowState bytes differ"))
            } else {
                Ok(())
            }
        }
        (e, a) => Err(format!(
            "{ctx}: {label} WorkflowState presence mismatch: expected={}, actual={}",
            e.is_some(),
            a.is_some()
        )),
    }
}

fn verify_identical_planned(
    ctx: &str,
    plan_stage: &Planned,
    compiled_stage: &Planned,
    stats: &mut ComparisonStats,
) -> Result<Vec<ComparedSim>, String> {
    if !compiled_stage.plans.is_empty() {
        return Err(format!(
            "{ctx}: compiled Planned still holds {} raw plan(s)",
            compiled_stage.plans.len()
        ));
    }
    check_state_equal(
        ctx,
        "Planned.state",
        plan_stage.state.as_option(),
        compiled_stage.state.as_option(),
    )?;
    if compiled_stage.simulations.is_empty() {
        return Err(format!("{ctx}: compiled Planned has zero simulations"));
    }
    if compiled_stage.simulations.len() != plan_stage.plans.len() {
        return Err(format!(
            "{ctx}: compiled simulation count {} != raw plan count {}",
            compiled_stage.simulations.len(),
            plan_stage.plans.len()
        ));
    }
    let mut sims = Vec::with_capacity(compiled_stage.simulations.len());
    for (idx, sim) in compiled_stage.simulations.iter().enumerate() {
        let sctx = format!("{ctx}/sim[{idx}]");
        let Some(req) = sim.request.as_option() else {
            return Err(format!("{sctx}: missing SessionRequest"));
        };
        let Some(sess) = sim.session.as_option() else {
            return Err(format!("{sctx}: missing PreparedSession"));
        };
        let req_bytes = req.encode_to_vec();
        let digest = sha256_hex(&req_bytes);
        if sess.digest != digest {
            return Err(format!(
                "{sctx}: PreparedSession.digest {:?} != sha256(request) {:?}",
                sess.digest, digest
            ));
        }
        let stressed = match sim.stressed.as_option() {
            Some(st) => {
                check_stressed_metadata(&sctx, "compiled", sess, st)?;
                check_stressed_modules_finite(&sctx, &st.modules)?;
                Some(st.clone())
            }
            None => None,
        };
        stats.planned_simulations += 1;
        stats.byte_identical += 1;
        if sess.mismatch_models {
            stats.mc_mismatch += 1;
        }
        stats.compared_request_bytes += req_bytes.len() as u64;
        sims.push(ComparedSim {
            py_session: sess.clone(),
            rust_digest: sess.digest.clone(),
            stressed,
            differing_mc: false,
        });
    }
    Ok(sims)
}

fn compare_planned_simulation_pair(
    ctx: &str,
    py_sim: &PlannedSimulation,
    rs_sim: &PlannedSimulation,
    stats: &mut ComparisonStats,
) -> Result<ComparedSim, String> {
    let Some(py_req) = py_sim.request.as_option() else {
        return Err(format!("{ctx}: Python PlannedSimulation missing request"));
    };
    let Some(rs_req) = rs_sim.request.as_option() else {
        return Err(format!("{ctx}: Rust PlannedSimulation missing request"));
    };
    let Some(py_sess) = py_sim.session.as_option() else {
        return Err(format!("{ctx}: Python PlannedSimulation missing session"));
    };
    let Some(rs_sess) = rs_sim.session.as_option() else {
        return Err(format!("{ctx}: Rust PlannedSimulation missing session"));
    };

    let py_req_bytes = py_req.encode_to_vec();
    let rs_req_bytes = rs_req.encode_to_vec();
    let py_expected_digest = sha256_hex(&py_req_bytes);
    let rs_expected_digest = sha256_hex(&rs_req_bytes);
    if py_sess.digest != py_expected_digest {
        return Err(format!(
            "{ctx}: Python PreparedSession.digest {:?} != sha256(request) {:?}",
            py_sess.digest, py_expected_digest
        ));
    }
    if rs_sess.digest != rs_expected_digest {
        return Err(format!(
            "{ctx}: Rust PreparedSession.digest {:?} != sha256(request) {:?}",
            rs_sess.digest, rs_expected_digest
        ));
    }

    // Unconditional PreparedSession & probes metadata parity.
    if py_sess.seed != rs_sess.seed {
        return Err(format!(
            "{ctx}: PreparedSession.seed mismatch: python={}, rust={}",
            py_sess.seed, rs_sess.seed
        ));
    }
    if py_sess.commands != rs_sess.commands {
        return Err(format!(
            "{ctx}: PreparedSession.commands mismatch: python={:?}, rust={:?}",
            py_sess.commands, rs_sess.commands
        ));
    }
    if py_sess.plot_prefixes != rs_sess.plot_prefixes {
        return Err(format!(
            "{ctx}: PreparedSession.plot_prefixes mismatch: python={:?}, rust={:?}",
            py_sess.plot_prefixes, rs_sess.plot_prefixes
        ));
    }
    if py_sess.mismatch_models != rs_sess.mismatch_models {
        return Err(format!(
            "{ctx}: PreparedSession.mismatch_models mismatch: python={}, rust={}",
            py_sess.mismatch_models, rs_sess.mismatch_models
        ));
    }
    if py_sess.estimates != rs_sess.estimates {
        return Err(format!(
            "{ctx}: PreparedSession.estimates mismatch: python={:?}, rust={:?}",
            py_sess.estimates, rs_sess.estimates
        ));
    }
    if py_sess.added != rs_sess.added {
        return Err(format!(
            "{ctx}: PreparedSession.added mismatch: python={:?}, rust={:?}",
            py_sess.added, rs_sess.added
        ));
    }
    if py_sess.read_back != rs_sess.read_back {
        return Err(format!(
            "{ctx}: PreparedSession.read_back mismatch: python={:?}, rust={:?}",
            py_sess.read_back, rs_sess.read_back
        ));
    }
    if py_sess.mosfets != rs_sess.mosfets || py_sess.fingers != rs_sess.fingers {
        return Err(format!(
            "{ctx}: PreparedSession mosfets/fingers mismatch: python=({}, {}), rust=({}, {})",
            py_sess.mosfets, py_sess.fingers, rs_sess.mosfets, rs_sess.fingers
        ));
    }
    if py_sim.probes != rs_sim.probes {
        return Err(format!(
            "{ctx}: PlannedSimulation.probes mismatch: python={:?}, rust={:?}",
            py_sim.probes, rs_sim.probes
        ));
    }

    // StressedSession parity (exact presence, metadata, module fields, and scale IEEE-754 bits).
    let stressed = match (py_sim.stressed.as_option(), rs_sim.stressed.as_option()) {
        (None, None) => None,
        (Some(py_st), Some(rs_st)) => {
            check_stressed_metadata(ctx, "python", py_sess, py_st)?;
            check_stressed_metadata(ctx, "rust", rs_sess, rs_st)?;
            check_stressed_modules_equal(ctx, &py_st.modules, &rs_st.modules)?;
            Some(py_st.clone())
        }
        (p, r) => {
            return Err(format!(
                "{ctx}: StressedSession presence mismatch: python={}, rust={}",
                p.is_some(),
                r.is_some()
            ));
        }
    };

    // SessionRequest, digest, shared, and seams comparison.
    let differing_mc = if py_req_bytes == rs_req_bytes {
        if py_sess.digest != rs_sess.digest {
            return Err(format!(
                "{ctx}: PreparedSession.digest mismatch on identical requests: \
                 python={:?}, rust={:?}",
                py_sess.digest, rs_sess.digest
            ));
        }
        if py_sess.shared != rs_sess.shared {
            return Err(format!(
                "{ctx}: PreparedSession.shared mismatch: python={}, rust={}",
                py_sess.shared, rs_sess.shared
            ));
        }
        if py_sess.seams != rs_sess.seams {
            return Err(format!(
                "{ctx}: PreparedSession.seams mismatch: python={:?}, rust={:?}",
                py_sess.seams, rs_sess.seams
            ));
        }
        if py_sim.encode_to_vec() != rs_sim.encode_to_vec() {
            return Err(format!(
                "{ctx}: PlannedSimulation canonical bytes differ (extra or unknown protobuf \
                 fields are forbidden)"
            ));
        }
        false
    } else {
        if !py_sess.mismatch_models || py_sess.seed == 0 {
            return Err(format!(
                "{ctx}: non-MC-mismatch SessionRequest bytes differ \
                 (python {} bytes digest={:?} vs rust {} bytes digest={:?})",
                py_req_bytes.len(),
                &py_sess.digest[..py_sess.digest.len().min(12)],
                rs_req_bytes.len(),
                &rs_sess.digest[..rs_sess.digest.len().min(12)]
            ));
        }
        // Decided 4 paired comparison for dealt Monte Carlo mismatch simulations.
        if py_req.spiceinit != rs_req.spiceinit {
            return Err(format!(
                "{ctx}: MC-mismatch SessionRequest.spiceinit mismatch: python={:?}, rust={:?}",
                py_req.spiceinit, rs_req.spiceinit
            ));
        }
        let py_outs: Vec<Vec<u8>> = py_req.outputs.iter().map(Message::encode_to_vec).collect();
        let rs_outs: Vec<Vec<u8>> = rs_req.outputs.iter().map(Message::encode_to_vec).collect();
        if py_outs != rs_outs {
            return Err(format!(
                "{ctx}: MC-mismatch SessionRequest.outputs mismatch: python={} output(s), rust={} output(s)",
                py_req.outputs.len(),
                rs_req.outputs.len()
            ));
        }
        let py_norm = strip_dealt_mc(py_req, py_sess.shared, &py_sess.seams)
            .map_err(|e| format!("{ctx}: python dealt-MC offset error: {e}"))?;
        let rs_norm = strip_dealt_mc(rs_req, rs_sess.shared, &rs_sess.seams)
            .map_err(|e| format!("{ctx}: rust dealt-MC offset error: {e}"))?;
        let (Some(py_norm), Some(rs_norm)) = (py_norm, rs_norm) else {
            return Err(format!(
                "{ctx}: MC-mismatch SessionRequest differs without positive dealt-MC eligibility"
            ));
        };
        if py_norm.stripped_deck != rs_norm.stripped_deck {
            return Err(format!(
                "{ctx}: MC-mismatch stripped deck differs outside dealt values"
            ));
        }
        if py_norm.dealt_values_stripped != rs_norm.dealt_values_stripped {
            return Err(format!(
                "{ctx}: MC-mismatch stripped value count differs: python={}, rust={}",
                py_norm.dealt_values_stripped, rs_norm.dealt_values_stripped
            ));
        }
        if py_norm.normalized_shared != rs_norm.normalized_shared
            || py_norm.normalized_seams != rs_norm.normalized_seams
        {
            return Err(format!(
                "{ctx}: MC-mismatch normalized shared/seams mismatch: \
                 python=({}, {:?}), rust=({}, {:?})",
                py_norm.normalized_shared,
                py_norm.normalized_seams,
                rs_norm.normalized_shared,
                rs_norm.normalized_seams
            ));
        }
        // Compare complete deterministically encoded normalized `SessionRequest`s
        // and `PlannedSimulation`s (preserving any extra or unknown protobuf fields).
        let mut py_norm_req = py_req.clone();
        py_norm_req.deck = py_norm.stripped_deck.clone();
        let mut rs_norm_req = rs_req.clone();
        rs_norm_req.deck = rs_norm.stripped_deck.clone();
        let py_norm_bytes = py_norm_req.encode_to_vec();
        let rs_norm_bytes = rs_norm_req.encode_to_vec();
        if py_norm_bytes != rs_norm_bytes {
            return Err(format!(
                "{ctx}: MC-mismatch normalized SessionRequest bytes differ \
                 (python {} bytes vs rust {} bytes; extra or unknown top-level \
                 protobuf fields are forbidden)",
                py_norm_bytes.len(),
                rs_norm_bytes.len()
            ));
        }
        let mut py_norm_sim = py_sim.clone();
        py_norm_sim.request.get_or_insert_default().deck = py_norm.stripped_deck;
        {
            let s = py_norm_sim.session.get_or_insert_default();
            s.digest.clear();
            s.shared = py_norm.normalized_shared;
            s.seams = py_norm.normalized_seams;
        }
        if let Some(st) = py_norm_sim.stressed.as_option_mut() {
            st.digest.clear();
        }
        let mut rs_norm_sim = rs_sim.clone();
        rs_norm_sim.request.get_or_insert_default().deck = rs_norm.stripped_deck;
        {
            let s = rs_norm_sim.session.get_or_insert_default();
            s.digest.clear();
            s.shared = rs_norm.normalized_shared;
            s.seams = rs_norm.normalized_seams;
        }
        if let Some(st) = rs_norm_sim.stressed.as_option_mut() {
            st.digest.clear();
        }
        if py_norm_sim.encode_to_vec() != rs_norm_sim.encode_to_vec() {
            return Err(format!(
                "{ctx}: MC-mismatch normalized PlannedSimulation bytes differ \
                 (extra or unknown protobuf fields are forbidden)"
            ));
        }
        true
    };

    stats.planned_simulations += 1;
    if py_sess.mismatch_models {
        stats.mc_mismatch += 1;
    }
    if differing_mc {
        stats.differing_mc_sims += 1;
    } else {
        stats.byte_identical += 1;
    }
    stats.compared_request_bytes += py_req_bytes.len() as u64;

    Ok(ComparedSim {
        py_session: py_sess.clone(),
        rust_digest: rs_sess.digest.clone(),
        stressed,
        differing_mc,
    })
}

fn compare_response_streams<R1: BufRead, R2: BufRead, R3: BufRead>(
    plans_stream: &mut ResponseStream<R1>,
    py_stream: &mut ResponseStream<R2>,
    rs_stream: &mut ResponseStream<R3>,
    context: &str,
) -> Result<RoundComparison, String> {
    let mut stats = ComparisonStats {
        rounds: 1,
        ..Default::default()
    };
    let mut outcomes: BTreeMap<String, ComparedOutcome> = BTreeMap::new();
    let mut idx = 0usize;

    loop {
        let plan_raw = plans_stream.next_record()?;
        let py_raw = py_stream.next_record()?;
        let rs_raw = rs_stream.next_record()?;

        let (plan_rec, py_rec, rs_rec) = match (plan_raw, py_raw, rs_raw) {
            (None, None, None) => break,
            (Some(p), Some(py), Some(rs)) => (p, py, rs),
            (p, py, rs) => {
                return Err(format!(
                    "{context}: response count mismatch at index {idx}: \
                     plans_has={}, python_has={}, rust_has={}",
                    p.is_some(),
                    py.is_some(),
                    rs.is_some()
                ));
            }
        };

        let plan_resp = Response::decode_from_slice(&plan_rec.payload)
            .map_err(|e| format!("{context}[{idx}]: decode raw plan response: {e}"))?;
        let rctx = format!("{context}/{}[{idx}]", plan_resp.id);
        if outcomes.contains_key(&plan_resp.id) {
            return Err(format!("{rctx}: duplicate response id {:?}", plan_resp.id));
        }

        let outcome = if py_rec == rs_rec {
            // Fast path: exact outer wire framing (tag + length varint) and
            // encoded Response bytes are identical; decode once to authenticate
            // against raw plan, SHA-256 digests, and manifest.
            let resp = Response::decode_from_slice(&py_rec.payload)
                .map_err(|e| format!("{rctx}: decode compiled response: {e}"))?;
            if resp.id != plan_resp.id {
                return Err(format!(
                    "{rctx}: compiled response id {:?} != raw plan id {:?}",
                    resp.id, plan_resp.id
                ));
            }
            match (&plan_resp.outcome, &resp.outcome) {
                (
                    Some(response::Outcome::Done(p_state)),
                    Some(response::Outcome::Done(c_state)),
                ) => {
                    check_state_equal(&rctx, "Done", Some(p_state), Some(c_state))?;
                    stats.done_responses += 1;
                    ComparedOutcome::Done(c_state.encode_to_vec())
                }
                (Some(response::Outcome::Error(p_err)), Some(response::Outcome::Error(c_err))) => {
                    if c_err != p_err {
                        return Err(format!(
                            "{rctx}: passthrough error mutated: plan={p_err:?}, compiled={c_err:?}"
                        ));
                    }
                    stats.passthrough_errors += 1;
                    ComparedOutcome::PassthroughError
                }
                (Some(response::Outcome::Planned(_)), Some(response::Outcome::Error(err))) => {
                    if err.is_empty() {
                        return Err(format!("{rctx}: empty compile refusal error"));
                    }
                    stats.compile_refusals += 1;
                    ComparedOutcome::CompileRefusal
                }
                (
                    Some(response::Outcome::Planned(p_stage)),
                    Some(response::Outcome::Planned(c_stage)),
                ) => {
                    let sims = verify_identical_planned(&rctx, p_stage, c_stage, &mut stats)?;
                    ComparedOutcome::Planned(sims)
                }
                (p_out, c_out) => {
                    return Err(format!(
                        "{rctx}: unexpected outcome pair: plan={}, compiled={}",
                        outcome_label(p_out),
                        outcome_label(c_out)
                    ));
                }
            }
        } else {
            // Slow path: raw wire record (framing or payload) differs.
            // Decode both, compare every field strictly, require canonical raw
            // wire encoding on both sides (so reordered fields, repeated fields,
            // explicit proto3 defaults, and overlong inner varints cannot hide),
            // and allow wire differences ONLY under the two explicit rules:
            //   1. Decided 4 dealt Monte Carlo values (via shared `dealt_mc`);
            //   2. Per-call compile refusal `Response.error` text.
            let py_resp = Response::decode_from_slice(&py_rec.payload)
                .map_err(|e| format!("{rctx}: decode python response: {e}"))?;
            let rs_resp = Response::decode_from_slice(&rs_rec.payload)
                .map_err(|e| format!("{rctx}: decode rust response: {e}"))?;
            if py_resp.id != plan_resp.id || rs_resp.id != plan_resp.id {
                return Err(format!(
                    "{rctx}: response id mismatch: plan={:?}, python={:?}, rust={:?}",
                    plan_resp.id, py_resp.id, rs_resp.id
                ));
            }
            match (&plan_resp.outcome, &py_resp.outcome, &rs_resp.outcome) {
                (
                    Some(response::Outcome::Done(p_state)),
                    Some(response::Outcome::Done(py_state)),
                    Some(response::Outcome::Done(rs_state)),
                ) => {
                    check_state_equal(&rctx, "Done(python)", Some(p_state), Some(py_state))?;
                    check_state_equal(&rctx, "Done(rust)", Some(p_state), Some(rs_state))?;
                    if py_resp.encode_to_vec() != rs_resp.encode_to_vec() {
                        return Err(format!(
                            "{rctx}: Done Response canonical bytes differ (extra or unknown \
                             protobuf fields are forbidden)"
                        ));
                    }
                    // No exception allows a wire difference on a `Done` response.
                    return Err(format!(
                        "{rctx}: Done Response raw wire bytes differ (non-canonical wire \
                         encoding or framing mismatch)"
                    ));
                }
                (
                    Some(response::Outcome::Error(p_err)),
                    Some(response::Outcome::Error(py_err)),
                    Some(response::Outcome::Error(rs_err)),
                ) => {
                    if py_err != p_err || rs_err != p_err {
                        return Err(format!(
                            "{rctx}: passthrough error mismatch: plan={p_err:?}, \
                             python={py_err:?}, rust={rs_err:?}"
                        ));
                    }
                    if py_resp.encode_to_vec() != rs_resp.encode_to_vec() {
                        return Err(format!(
                            "{rctx}: passthrough Error Response canonical bytes differ (extra or \
                             unknown protobuf fields are forbidden)"
                        ));
                    }
                    // No exception allows a wire difference on a passthrough `Error`.
                    return Err(format!(
                        "{rctx}: passthrough Error Response raw wire bytes differ (non-canonical \
                         wire encoding or framing mismatch)"
                    ));
                }
                (
                    Some(response::Outcome::Planned(_)),
                    Some(response::Outcome::Error(py_err)),
                    Some(response::Outcome::Error(rs_err)),
                ) => {
                    if py_err.is_empty() || rs_err.is_empty() {
                        return Err(format!(
                            "{rctx}: compile refusal has empty error message \
                             (python_empty={}, rust_empty={})",
                            py_err.is_empty(),
                            rs_err.is_empty()
                        ));
                    }
                    if py_rec.payload != py_resp.encode_to_vec() {
                        return Err(format!(
                            "{rctx}: python compile refusal raw wire bytes are non-canonical"
                        ));
                    }
                    if rs_rec.payload != rs_resp.encode_to_vec() {
                        return Err(format!(
                            "{rctx}: rust compile refusal raw wire bytes are non-canonical"
                        ));
                    }
                    // Compare the entire refusal record apart from `error` text
                    // (preserving `id` and any unknown fields).
                    let mut py_without_err = py_resp.clone();
                    py_without_err.outcome = None;
                    let mut rs_without_err = rs_resp.clone();
                    rs_without_err.outcome = None;
                    if py_without_err.encode_to_vec() != rs_without_err.encode_to_vec() {
                        return Err(format!(
                            "{rctx}: compile refusal Response differs outside error text \
                             (extra or unknown protobuf fields are forbidden)"
                        ));
                    }
                    stats.compile_refusals += 1;
                    ComparedOutcome::CompileRefusal
                }
                (
                    Some(response::Outcome::Planned(p_stage)),
                    Some(response::Outcome::Planned(py_stage)),
                    Some(response::Outcome::Planned(rs_stage)),
                ) => {
                    if !py_stage.plans.is_empty() || !rs_stage.plans.is_empty() {
                        return Err(format!(
                            "{rctx}: compiled Planned still holds raw plans \
                             (python={}, rust={})",
                            py_stage.plans.len(),
                            rs_stage.plans.len()
                        ));
                    }
                    check_state_equal(
                        &rctx,
                        "Planned.state(python)",
                        p_stage.state.as_option(),
                        py_stage.state.as_option(),
                    )?;
                    check_state_equal(
                        &rctx,
                        "Planned.state(rust)",
                        p_stage.state.as_option(),
                        rs_stage.state.as_option(),
                    )?;
                    if py_stage.simulations.is_empty() || rs_stage.simulations.is_empty() {
                        return Err(format!(
                            "{rctx}: compiled Planned has zero simulations \
                             (python={}, rust={})",
                            py_stage.simulations.len(),
                            rs_stage.simulations.len()
                        ));
                    }
                    if py_stage.simulations.len() != rs_stage.simulations.len()
                        || py_stage.simulations.len() != p_stage.plans.len()
                    {
                        return Err(format!(
                            "{rctx}: simulation count mismatch: plan={}, python={}, rust={}",
                            p_stage.plans.len(),
                            py_stage.simulations.len(),
                            rs_stage.simulations.len()
                        ));
                    }
                    let mut sims = Vec::with_capacity(py_stage.simulations.len());
                    let mut differing_mc_in_resp = 0usize;
                    for (s_idx, (py_sim, rs_sim)) in py_stage
                        .simulations
                        .iter()
                        .zip(rs_stage.simulations.iter())
                        .enumerate()
                    {
                        let sctx = format!("{rctx}/sim[{s_idx}]");
                        let compared =
                            compare_planned_simulation_pair(&sctx, py_sim, rs_sim, &mut stats)?;
                        if compared.differing_mc {
                            differing_mc_in_resp += 1;
                        }
                        sims.push(compared);
                    }
                    // Verify Response/Planned envelope (catching any extra or
                    // unknown fields on Response or Planned outside simulations).
                    let mut py_shell = py_resp.clone();
                    if let Some(response::Outcome::Planned(ref mut p)) = py_shell.outcome {
                        p.simulations.clear();
                    }
                    let mut rs_shell = rs_resp.clone();
                    if let Some(response::Outcome::Planned(ref mut p)) = rs_shell.outcome {
                        p.simulations.clear();
                    }
                    if py_shell.encode_to_vec() != rs_shell.encode_to_vec() {
                        return Err(format!(
                            "{rctx}: Planned Response envelope canonical bytes differ (extra or \
                             unknown protobuf fields are forbidden)"
                        ));
                    }
                    // Require canonical raw wire encoding on both sides so
                    // wire-level differences (reordered/repeated fields,
                    // explicit proto3 defaults like `Output.text = false`, or
                    // overlong inner varints) fail even inside a Decided 4 MC
                    // response, and reject any non-MC wire difference outright.
                    if py_rec.payload != py_resp.encode_to_vec() {
                        return Err(format!(
                            "{rctx}: python Planned Response raw wire bytes are non-canonical \
                             (reordered/repeated fields, explicit proto3 defaults, or overlong \
                             varints)"
                        ));
                    }
                    if rs_rec.payload != rs_resp.encode_to_vec() {
                        return Err(format!(
                            "{rctx}: rust Planned Response raw wire bytes are non-canonical \
                             (reordered/repeated fields, explicit proto3 defaults, or overlong \
                             varints)"
                        ));
                    }
                    if differing_mc_in_resp == 0 {
                        return Err(format!(
                            "{rctx}: Planned Response raw wire bytes differ without any Decided 4 \
                             dealt-MC simulation"
                        ));
                    }
                    ComparedOutcome::Planned(sims)
                }
                (p_out, py_out, rs_out) => {
                    return Err(format!(
                        "{rctx}: outcome mismatch: plan={}, python={}, rust={}",
                        outcome_label(p_out),
                        outcome_label(py_out),
                        outcome_label(rs_out)
                    ));
                }
            }
        };

        stats.responses += 1;
        outcomes.insert(plan_resp.id, outcome);
        idx += 1;
    }

    // Enforce Decided 4's one-to-one Python <-> Rust digest bijection within
    // this round (catching a split shared MC session even in standalone `pair`
    // mode).
    enforce_digest_bijection(
        context,
        outcomes.iter().flat_map(|(call_id, out)| {
            let sims: &[ComparedSim] = match out {
                ComparedOutcome::Planned(s) => s.as_slice(),
                _ => &[],
            };
            sims.iter()
                .enumerate()
                .map(move |(s_idx, sim)| (format!("{call_id}[{s_idx}]"), sim))
        }),
    )?;

    Ok(RoundComparison { stats, outcomes })
}

fn enforce_digest_bijection<'a>(
    context: &str,
    entries: impl IntoIterator<Item = (String, &'a ComparedSim)>,
) -> Result<(), String> {
    let mut py_to_rs: BTreeMap<&str, (&str, String)> = BTreeMap::new();
    let mut rs_to_py: BTreeMap<&str, (&str, String)> = BTreeMap::new();
    for (label, sim) in entries {
        let py_d = sim.py_session.digest.as_str();
        let rs_d = sim.rust_digest.as_str();
        if (!sim.py_session.mismatch_models || sim.py_session.seed == 0) && rs_d != py_d {
            return Err(format!(
                "{context}: non-MC-mismatch simulation {label} has distinct Rust digest \
                 {rs_d:?} != Python {py_d:?}"
            ));
        }
        if let Some((prev_rs, prev_label)) = py_to_rs.get(py_d) {
            if *prev_rs != rs_d {
                return Err(format!(
                    "{context}: Decided 4 digest bijection split: Python digest {py_d:?} \
                     mapped to both Rust {prev_rs:?} (at {prev_label}) and {rs_d:?} (at {label})"
                ));
            }
        } else {
            py_to_rs.insert(py_d, (rs_d, label.clone()));
        }
        if let Some((prev_py, prev_label)) = rs_to_py.get(rs_d) {
            if *prev_py != py_d {
                return Err(format!(
                    "{context}: Decided 4 digest bijection collision: Rust digest {rs_d:?} \
                     mapped from both Python {prev_py:?} (at {prev_label}) and {py_d:?} (at {label})"
                ));
            }
        } else {
            rs_to_py.insert(rs_d, (py_d, label));
        }
    }
    Ok(())
}

fn outcome_label(outcome: &Option<response::Outcome>) -> &'static str {
    match outcome {
        Some(response::Outcome::Planned(_)) => "planned",
        Some(response::Outcome::Done(_)) => "done",
        Some(response::Outcome::Result(_)) => "result",
        Some(response::Outcome::Error(_)) => "error",
        Some(response::Outcome::Figure(_)) => "figure",
        None => "none",
    }
}

fn compare_response_files(
    plans_path: &Path,
    py_path: &Path,
    rs_path: &Path,
    context: &str,
) -> Result<(RoundComparison, u64, String), String> {
    let mut plans_stream = ResponseStream::open(plans_path, "plans")?;
    let mut py_stream = ResponseStream::open(py_path, "python")?;
    let mut rs_stream = ResponseStream::open_hashing(rs_path, "rust")?;
    let round =
        compare_response_streams(&mut plans_stream, &mut py_stream, &mut rs_stream, context)?;
    let (rs_len, rs_sha256) = rs_stream.finish_hash();
    Ok((round, rs_len, rs_sha256))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum RawExpectedOutcome {
    Planned(usize),
    Done(Vec<u8>),
    Error,
}

#[derive(Debug)]
struct PoolRequiredInventory {
    /// Required round-0 `CompileInputs` call IDs across all types.
    input_call_ids: BTreeSet<String>,
    /// Required `(call_id, stage)` -> expected raw outcome from raw round files (`0..=stages`).
    responses: BTreeMap<(String, usize), RawExpectedOutcome>,
    /// Required `(call_id, stage, plan_idx)` across all rounds `0..=stages`.
    plans: BTreeSet<(String, usize, usize)>,
}

fn load_manifest(
    manifest_path: &Path,
    stages: usize,
    empty_pool: bool,
) -> Result<BTreeMap<String, PreparedInvocation>, String> {
    let bytes = fs::read(manifest_path)
        .map_err(|e| format!("read manifest {}: {e}", manifest_path.display()))?;
    let manifest = Preparation::decode_from_slice(&bytes)
        .map_err(|e| format!("decode manifest {}: {e}", manifest_path.display()))?;
    if manifest.identity.is_empty() {
        return Err(format!(
            "pool manifest {} has empty identity",
            manifest_path.display()
        ));
    }
    let mut invocations: BTreeMap<String, PreparedInvocation> = BTreeMap::new();
    for inv in manifest.invocations {
        if inv.id.is_empty() {
            return Err(format!(
                "pool manifest {} has an invocation without id",
                manifest_path.display()
            ));
        }
        if invocations.contains_key(&inv.id) {
            return Err(format!(
                "pool manifest {} lists duplicate invocation {:?}",
                manifest_path.display(),
                inv.id
            ));
        }
        if !inv.complete {
            return Err(format!(
                "pool manifest {} has incomplete invocation {:?}",
                manifest_path.display(),
                inv.id
            ));
        }
        let inv_stages = inv.stages as usize;
        if inv_stages < 1 || inv_stages > stages {
            return Err(format!(
                "pool manifest {} invocation {:?} has stages={inv_stages}, expected 1..={stages}",
                manifest_path.display(),
                inv.id
            ));
        }
        invocations.insert(inv.id.clone(), inv);
    }
    if (!manifest.seen_requests.is_empty() || !manifest.seen_mismatch_requests.is_empty())
        && invocations.is_empty()
    {
        return Err(format!(
            "pool manifest {} records simulated requests but zero invocations",
            manifest_path.display()
        ));
    }
    if empty_pool
        && (!invocations.is_empty()
            || !manifest.seen_requests.is_empty()
            || !manifest.seen_mismatch_requests.is_empty())
    {
        return Err(format!(
            "--empty-pool given for non-empty pool manifest {}",
            manifest_path.display()
        ));
    }
    Ok(invocations)
}

/// Independently derives all required call IDs, round responses (`0..=stages`),
/// and planned simulation keys from the raw `CompileInputs` and
/// `round_<n>/*_plans.binpb` files before running either compiler.
fn derive_required_inventory(
    ordered_types: &[String],
    stages: usize,
    inputs_by_type: &BTreeMap<String, PathBuf>,
    plans_by_stage: &BTreeMap<(usize, String), PathBuf>,
    final_plans_by_type: &BTreeMap<String, PathBuf>,
) -> Result<PoolRequiredInventory, String> {
    let mut input_call_ids: BTreeSet<String> = BTreeSet::new();
    let mut responses: BTreeMap<(String, usize), RawExpectedOutcome> = BTreeMap::new();
    let mut plans: BTreeSet<(String, usize, usize)> = BTreeSet::new();

    for type_name in ordered_types {
        let in_path = &inputs_by_type[type_name];
        let bytes = fs::read(in_path)
            .map_err(|e| format!("read inputs for {type_name:?} {}: {e}", in_path.display()))?;
        let ci = CompileInputs::decode_from_slice(&bytes)
            .map_err(|e| format!("decode inputs for {type_name:?} {}: {e}", in_path.display()))?;
        for call in &ci.calls {
            if !input_call_ids.insert(call.id.clone()) {
                return Err(format!(
                    "duplicate CompileInputs call id {:?} across pool types",
                    call.id
                ));
            }
        }
        drop(ci);
        drop(bytes);

        for stage in 0..=stages {
            let plan_path = if stage < stages {
                &plans_by_stage[&(stage, type_name.clone())]
            } else {
                &final_plans_by_type[type_name]
            };
            let mut stream = ResponseStream::open(plan_path, "raw plans")?;
            while let Some(rec) = stream.next_record()? {
                let resp = Response::decode_from_slice(&rec.payload).map_err(|e| {
                    format!(
                        "decode raw plan in {type_name} round {stage} ({}): {e}",
                        plan_path.display()
                    )
                })?;
                let key = (resp.id.clone(), stage);
                let expected = match &resp.outcome {
                    Some(response::Outcome::Planned(p)) => {
                        for plan_idx in 0..p.plans.len() {
                            plans.insert((resp.id.clone(), stage, plan_idx));
                        }
                        RawExpectedOutcome::Planned(p.plans.len())
                    }
                    Some(response::Outcome::Done(state)) => {
                        RawExpectedOutcome::Done(state.encode_to_vec())
                    }
                    Some(response::Outcome::Error(_)) => RawExpectedOutcome::Error,
                    other => {
                        return Err(format!(
                            "raw plan {type_name} round {stage} id {:?} has unexpected outcome {}",
                            resp.id,
                            outcome_label(other)
                        ));
                    }
                };
                if responses.insert(key, expected).is_some() {
                    return Err(format!(
                        "duplicate response id {:?} in round {stage}",
                        resp.id
                    ));
                }
            }
        }
    }

    Ok(PoolRequiredInventory {
        input_call_ids,
        responses,
        plans,
    })
}

fn verify_pool_coverage(
    invocations: &BTreeMap<String, PreparedInvocation>,
    required: &PoolRequiredInventory,
    compared: &BTreeMap<(String, usize), ComparedOutcome>,
    stages: usize,
) -> Result<(), String> {
    // 1. Every raw round response (0..=stages, incl. terminal done/error) was compared 1:1.
    let req_resp_keys: BTreeSet<&(String, usize)> = required.responses.keys().collect();
    let got_resp_keys: BTreeSet<&(String, usize)> = compared.keys().collect();
    if req_resp_keys != got_resp_keys {
        let missing: Vec<_> = req_resp_keys.difference(&got_resp_keys).take(5).collect();
        let extra: Vec<_> = got_resp_keys.difference(&req_resp_keys).take(5).collect();
        return Err(format!(
            "round response coverage mismatch: missing={missing:?}, extra={extra:?}"
        ));
    }

    // 2. Every planned simulation (0..=stages) was compared 1:1.
    let mut got_plans: BTreeSet<(String, usize, usize)> = BTreeSet::new();
    for ((call_id, stage), outcome) in compared {
        if let ComparedOutcome::Planned(sims) = outcome {
            for idx in 0..sims.len() {
                got_plans.insert((call_id.clone(), *stage, idx));
            }
        }
    }
    if required.plans != got_plans {
        let missing: Vec<_> = required.plans.difference(&got_plans).take(5).collect();
        let extra: Vec<_> = got_plans.difference(&required.plans).take(5).collect();
        return Err(format!(
            "planned simulation coverage mismatch: missing={missing:?}, extra={extra:?}"
        ));
    }

    // 3. CompileInputs call IDs match manifest invocations 1:1.
    let manifest_ids: BTreeSet<String> = invocations.keys().cloned().collect();
    if required.input_call_ids != manifest_ids {
        let missing: Vec<_> = manifest_ids
            .difference(&required.input_call_ids)
            .take(5)
            .collect();
        let extra: Vec<_> = required
            .input_call_ids
            .difference(&manifest_ids)
            .take(5)
            .collect();
        return Err(format!(
            "manifest invocation coverage mismatch: missing={missing:?}, extra={extra:?}"
        ));
    }

    // 3b. Enforce Decided 4's one-to-one Python <-> Rust digest bijection
    //     across ALL rounds and ALL invocations in the pool (both unchanged and
    //     differing_mc pairs).
    enforce_digest_bijection(
        "pool",
        compared.iter().flat_map(|((call_id, stage), out)| {
            let sims: &[ComparedSim] = match out {
                ComparedOutcome::Planned(s) => s.as_slice(),
                _ => &[],
            };
            sims.iter()
                .enumerate()
                .map(move |(s_idx, sim)| (format!("{call_id}/r{stage}/p{s_idx}"), sim))
        }),
    )?;

    // 4. Every manifest invocation matches its compared stages, sessions, done state, and stressed records.
    let mut by_inv: BTreeMap<&str, BTreeMap<usize, &ComparedOutcome>> = BTreeMap::new();
    for ((call_id, stage), outcome) in compared {
        by_inv
            .entry(call_id.as_str())
            .or_default()
            .insert(*stage, outcome);
    }

    for (inv_id, inv) in invocations {
        let inv_stages = inv.stages as usize;
        let Some(stage_map) = by_inv.get(inv_id.as_str()) else {
            return Err(format!(
                "manifest invocation {inv_id:?} has no compared responses"
            ));
        };
        for stage in 0..inv_stages {
            match stage_map.get(&stage) {
                Some(ComparedOutcome::Planned(sims)) if !sims.is_empty() => {}
                other => {
                    return Err(format!(
                        "manifest invocation {inv_id:?} stage {stage} expected non-empty \
                         Planned outcome, got {other:?}"
                    ));
                }
            }
        }

        let max_round = if let Some(exp_state) = inv.state.as_option() {
            match stage_map.get(&inv_stages) {
                Some(ComparedOutcome::Done(got_state)) => {
                    if got_state != &exp_state.encode_to_vec() {
                        return Err(format!(
                            "search invocation {inv_id:?} round {inv_stages} done state \
                             differs from pool manifest"
                        ));
                    }
                }
                other => {
                    return Err(format!(
                        "search invocation {inv_id:?} missing `done` response in round \
                         {inv_stages} (stages={stages}, got {other:?})"
                    ));
                }
            }
            inv_stages
        } else {
            if inv_stages != 1 {
                return Err(format!(
                    "non-search invocation {inv_id:?} has stages={inv_stages}, expected 1"
                ));
            }
            0
        };
        let unexpected: Vec<usize> = stage_map
            .keys()
            .copied()
            .filter(|&r| r > max_round)
            .collect();
        if !unexpected.is_empty() {
            return Err(format!(
                "invocation {inv_id:?} has unexpected responses after round {max_round}: \
                 {unexpected:?}"
            ));
        }

        // Last-stage PreparedSession parity (every field).
        let last_stage = inv_stages - 1;
        let ComparedOutcome::Planned(last_sims) = stage_map[&last_stage] else {
            unreachable!("checked above");
        };
        if last_sims.len() != inv.sessions.len() {
            return Err(format!(
                "invocation {inv_id:?} session count mismatch: compared={}, manifest={}",
                last_sims.len(),
                inv.sessions.len()
            ));
        }
        for (idx, (got, man)) in last_sims.iter().zip(inv.sessions.iter()).enumerate() {
            let py = &got.py_session;
            if py.digest != man.digest
                || (!got.differing_mc && got.rust_digest != man.digest)
                || py.seed != man.seed
                || py.commands != man.commands
                || py.plot_prefixes != man.plot_prefixes
                || py.mismatch_models != man.mismatch_models
                || py.shared != man.shared
                || py.seams != man.seams
                || py.estimates != man.estimates
                || py.added != man.added
                || py.read_back != man.read_back
                || py.mosfets != man.mosfets
                || py.fingers != man.fingers
            {
                return Err(format!(
                    "invocation {inv_id:?} PreparedSession[{idx}] mismatch against manifest"
                ));
            }
        }

        // All-stage StressedSession sequence parity.
        let mut expected_stressed: Vec<&StressedSession> = Vec::new();
        for stage in 0..inv_stages {
            let ComparedOutcome::Planned(sims) = stage_map[&stage] else {
                unreachable!("checked above");
            };
            for sim in sims {
                if let Some(st) = &sim.stressed {
                    expected_stressed.push(st);
                }
            }
        }
        if expected_stressed.len() != inv.stressed.len() {
            return Err(format!(
                "invocation {inv_id:?} StressedSession count mismatch: compared={}, manifest={}",
                expected_stressed.len(),
                inv.stressed.len()
            ));
        }
        for (idx, (exp_st, man_st)) in expected_stressed
            .iter()
            .zip(inv.stressed.iter())
            .enumerate()
        {
            if exp_st.digest != man_st.digest
                || exp_st.mismatch_models != man_st.mismatch_models
                || exp_st.read_back != man_st.read_back
                || exp_st.mosfets != man_st.mosfets
                || exp_st.fingers != man_st.fingers
            {
                return Err(format!(
                    "invocation {inv_id:?} StressedSession[{idx}] metadata mismatch against manifest"
                ));
            }
            check_stressed_modules_equal(
                &format!("manifest/{inv_id}/stressed[{idx}]"),
                &exp_st.modules,
                &man_st.modules,
            )?;
        }
    }

    Ok(())
}

fn run_compiler(
    binary: &Path,
    label: &str,
    inputs: &Path,
    plans: &Path,
    responses: &Path,
    cell_devices: &Path,
    subset: bool,
) -> Result<(), String> {
    let mut cmd = Command::new(binary);
    cmd.arg(format!("--inputs={}", inputs.display()))
        .arg(format!("--plans={}", plans.display()))
        .arg(format!("--responses={}", responses.display()))
        .arg("--read-back=show")
        .arg(format!("--cell-devices={}", cell_devices.display()));
    if subset {
        cmd.arg("--subset");
    }
    let output = cmd
        .output()
        .map_err(|e| format!("spawn {label} ({}): {e}", binary.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "{label} exited with {:?} on {}:\nstderr: {stderr}\nstdout: {stdout}",
            output.status.code(),
            plans.display()
        ));
    }
    Ok(())
}

#[derive(Debug)]
enum Action {
    Pair {
        plans: PathBuf,
        python: PathBuf,
        rust: PathBuf,
    },
    Pool {
        compile_python: PathBuf,
        compile_rust: PathBuf,
        cell_devices: PathBuf,
        manifest: PathBuf,
        stages: usize,
        print_rust_digests: bool,
        empty_pool: bool,
        expected_types: Vec<String>,
        inputs_by_type: BTreeMap<String, PathBuf>,
        plans_by_stage: BTreeMap<(usize, String), PathBuf>,
        final_plans_by_type: BTreeMap<String, PathBuf>,
    },
}

fn parse_kv(raw: OsString, flag: &str) -> Result<(String, PathBuf), String> {
    let s = raw
        .into_string()
        .map_err(|r| format!("{flag} value is not UTF-8: {:?}", r.to_string_lossy()))?;
    let Some((key, value)) = s.split_once('=') else {
        return Err(format!("{flag}: expected <type>=<path>, got {s:?}"));
    };
    if key.is_empty() || value.is_empty() {
        return Err(format!("{flag}: expected <type>=<path>, got {s:?}"));
    }
    Ok((key.to_string(), PathBuf::from(value)))
}

fn parse_stage_kv(raw: OsString) -> Result<(usize, String, PathBuf), String> {
    let s = raw
        .into_string()
        .map_err(|r| format!("--plans value is not UTF-8: {:?}", r.to_string_lossy()))?;
    let Some((stage_s, rest)) = s.split_once('=') else {
        return Err(format!(
            "--plans: expected <stage>=<type>=<path>, got {s:?}"
        ));
    };
    let Some((type_name, path)) = rest.split_once('=') else {
        return Err(format!(
            "--plans: expected <stage>=<type>=<path>, got {s:?}"
        ));
    };
    if stage_s.is_empty() || type_name.is_empty() || path.is_empty() {
        return Err(format!(
            "--plans: expected <stage>=<type>=<path>, got {s:?}"
        ));
    }
    let stage = stage_s
        .parse::<usize>()
        .map_err(|_| format!("--plans: invalid stage {stage_s:?}"))?;
    Ok((stage, type_name.to_string(), PathBuf::from(path)))
}

fn parse_pair_args(rest: &[OsString]) -> Result<Action, String> {
    let mut parser = lexopt::Parser::from_args(rest);
    let mut plans: Option<PathBuf> = None;
    let mut python: Option<PathBuf> = None;
    let mut rust: Option<PathBuf> = None;
    loop {
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Long(name))) => match name {
                "plans" => {
                    if plans.is_some() {
                        return Err("duplicate --plans".to_string());
                    }
                    plans = Some(PathBuf::from(parser.value().map_err(|e| e.to_string())?));
                }
                "python" => {
                    if python.is_some() {
                        return Err("duplicate --python".to_string());
                    }
                    python = Some(PathBuf::from(parser.value().map_err(|e| e.to_string())?));
                }
                "rust" => {
                    if rust.is_some() {
                        return Err("duplicate --rust".to_string());
                    }
                    rust = Some(PathBuf::from(parser.value().map_err(|e| e.to_string())?));
                }
                other => return Err(format!("unexpected option --{other}\n{USAGE}")),
            },
            Ok(Some(Arg::Short(ch))) => return Err(format!("unexpected option -{ch}\n{USAGE}")),
            Ok(Some(Arg::Value(v))) => {
                return Err(format!(
                    "unexpected argument {:?}\n{USAGE}",
                    v.to_string_lossy()
                ));
            }
            Err(e) => return Err(format!("{e}\n{USAGE}")),
        }
    }
    Ok(Action::Pair {
        plans: plans.ok_or_else(|| format!("missing --plans\n{USAGE}"))?,
        python: python.ok_or_else(|| format!("missing --python\n{USAGE}"))?,
        rust: rust.ok_or_else(|| format!("missing --rust\n{USAGE}"))?,
    })
}

fn parse_pool_args(rest: &[OsString]) -> Result<Action, String> {
    let mut parser = lexopt::Parser::from_args(rest);
    let mut compile_python: Option<PathBuf> = None;
    let mut compile_rust: Option<PathBuf> = None;
    let mut cell_devices: Option<PathBuf> = None;
    let mut manifest: Option<PathBuf> = None;
    let mut stages: Option<usize> = None;
    let mut print_rust_digests = false;
    let mut empty_pool = false;
    let mut expected_types: Vec<String> = Vec::new();
    let mut seen_types: HashSet<String> = HashSet::new();
    let mut inputs_by_type: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut plans_by_stage: BTreeMap<(usize, String), PathBuf> = BTreeMap::new();
    let mut final_plans_by_type: BTreeMap<String, PathBuf> = BTreeMap::new();

    loop {
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Long(name))) => match name {
                "compile-python" => {
                    if compile_python.is_some() {
                        return Err("duplicate --compile-python".to_string());
                    }
                    compile_python =
                        Some(PathBuf::from(parser.value().map_err(|e| e.to_string())?));
                }
                "compile-rust" => {
                    if compile_rust.is_some() {
                        return Err("duplicate --compile-rust".to_string());
                    }
                    compile_rust = Some(PathBuf::from(parser.value().map_err(|e| e.to_string())?));
                }
                "cell-devices" => {
                    if cell_devices.is_some() {
                        return Err("duplicate --cell-devices".to_string());
                    }
                    cell_devices = Some(PathBuf::from(parser.value().map_err(|e| e.to_string())?));
                }
                "manifest" => {
                    if manifest.is_some() {
                        return Err("duplicate --manifest".to_string());
                    }
                    manifest = Some(PathBuf::from(parser.value().map_err(|e| e.to_string())?));
                }
                "stages" => {
                    if stages.is_some() {
                        return Err("duplicate --stages".to_string());
                    }
                    let val = parser
                        .value()
                        .map_err(|e| e.to_string())?
                        .into_string()
                        .map_err(|_| "--stages must be UTF-8".to_string())?;
                    stages = Some(
                        val.parse::<usize>()
                            .map_err(|_| format!("invalid --stages {val:?}"))?,
                    );
                }
                "print-rust-digests" => {
                    if parser.optional_value().is_some() {
                        return Err("--print-rust-digests takes no value".to_string());
                    }
                    print_rust_digests = true;
                }
                "empty-pool" => {
                    if parser.optional_value().is_some() {
                        return Err("--empty-pool takes no value".to_string());
                    }
                    empty_pool = true;
                }
                "expected-type" => {
                    let val = parser
                        .value()
                        .map_err(|e| e.to_string())?
                        .into_string()
                        .map_err(|_| "--expected-type must be UTF-8".to_string())?;
                    if val.is_empty() || val.chars().any(char::is_whitespace) {
                        return Err(format!(
                            "--expected-type must be non-empty without whitespace, got {val:?}"
                        ));
                    }
                    if !seen_types.insert(val.clone()) {
                        return Err(format!("duplicate --expected-type {val:?}"));
                    }
                    expected_types.push(val);
                }
                "inputs" => {
                    let (t, p) = parse_kv(parser.value().map_err(|e| e.to_string())?, "--inputs")?;
                    if inputs_by_type.insert(t.clone(), p).is_some() {
                        return Err(format!("duplicate --inputs for type {t:?}"));
                    }
                }
                "plans" => {
                    let (st, t, p) = parse_stage_kv(parser.value().map_err(|e| e.to_string())?)?;
                    if plans_by_stage.insert((st, t.clone()), p).is_some() {
                        return Err(format!("duplicate --plans for stage {st}, type {t:?}"));
                    }
                }
                "final-plans" => {
                    let (t, p) =
                        parse_kv(parser.value().map_err(|e| e.to_string())?, "--final-plans")?;
                    if final_plans_by_type.insert(t.clone(), p).is_some() {
                        return Err(format!("duplicate --final-plans for type {t:?}"));
                    }
                }
                other => return Err(format!("unexpected option --{other}\n{USAGE}")),
            },
            Ok(Some(Arg::Short(ch))) => return Err(format!("unexpected option -{ch}\n{USAGE}")),
            Ok(Some(Arg::Value(v))) => {
                return Err(format!(
                    "unexpected argument {:?}\n{USAGE}",
                    v.to_string_lossy()
                ));
            }
            Err(e) => return Err(format!("{e}\n{USAGE}")),
        }
    }

    let stages = stages.ok_or_else(|| format!("missing --stages\n{USAGE}"))?;
    if stages < 1 {
        return Err(format!("--stages must be >= 1, got {stages}"));
    }
    if empty_pool {
        if !expected_types.is_empty()
            || !inputs_by_type.is_empty()
            || !plans_by_stage.is_empty()
            || !final_plans_by_type.is_empty()
        {
            return Err(
                "--empty-pool cannot be combined with --expected-type, --inputs, --plans, or --final-plans"
                    .to_string(),
            );
        }
    } else {
        if expected_types.is_empty() {
            return Err("expected at least one --expected-type, or --empty-pool".to_string());
        }
        let exp_set: BTreeSet<&String> = expected_types.iter().collect();
        let in_set: BTreeSet<&String> = inputs_by_type.keys().collect();
        if exp_set != in_set {
            return Err(format!(
                "--inputs types mismatch: expected={exp_set:?}, got={in_set:?}"
            ));
        }
        let final_set: BTreeSet<&String> = final_plans_by_type.keys().collect();
        if exp_set != final_set {
            return Err(format!(
                "--final-plans types mismatch: expected={exp_set:?}, got={final_set:?}"
            ));
        }
        let exp_stage_keys: BTreeSet<(usize, String)> = (0..stages)
            .flat_map(|s| expected_types.iter().map(move |t| (s, t.clone())))
            .collect();
        let got_stage_keys: BTreeSet<(usize, String)> = plans_by_stage.keys().cloned().collect();
        if exp_stage_keys != got_stage_keys {
            return Err(format!(
                "--plans keys mismatch: expected={exp_stage_keys:?}, got={got_stage_keys:?}"
            ));
        }
    }

    Ok(Action::Pool {
        compile_python: compile_python
            .ok_or_else(|| format!("missing --compile-python\n{USAGE}"))?,
        compile_rust: compile_rust.ok_or_else(|| format!("missing --compile-rust\n{USAGE}"))?,
        cell_devices: cell_devices.ok_or_else(|| format!("missing --cell-devices\n{USAGE}"))?,
        manifest: manifest.ok_or_else(|| format!("missing --manifest\n{USAGE}"))?,
        stages,
        print_rust_digests,
        empty_pool,
        expected_types,
        inputs_by_type,
        plans_by_stage,
        final_plans_by_type,
    })
}

fn parse_args(argv: &[OsString]) -> Result<Action, String> {
    let Some((first, rest)) = argv.split_first() else {
        return Err(format!("missing subcommand\n{USAGE}"));
    };
    let Some(cmd) = first.to_str() else {
        return Err("subcommand must be valid UTF-8".to_string());
    };
    match cmd {
        "pair" => parse_pair_args(rest),
        "pool" => parse_pool_args(rest),
        other => Err(format!(
            "unknown subcommand {other:?} (expected 'pair' or 'pool')\n{USAGE}"
        )),
    }
}

fn run(argv: &[OsString]) -> Result<(), String> {
    match parse_args(argv)? {
        Action::Pair {
            plans,
            python,
            rust,
        } => {
            let (round, _, _) = compare_response_files(&plans, &python, &rust, "pair")?;
            let s = &round.stats;
            println!(
                "PAIR_SUMMARY: responses={} planned_simulations={} byte_identical={} \
                 mc_mismatch={} differing_mc_sims={} done_responses={} passthrough_errors={} \
                 compile_refusals={} compared_request_bytes={}",
                s.responses,
                s.planned_simulations,
                s.byte_identical,
                s.mc_mismatch,
                s.differing_mc_sims,
                s.done_responses,
                s.passthrough_errors,
                s.compile_refusals,
                s.compared_request_bytes,
            );
            Ok(())
        }
        Action::Pool {
            compile_python,
            compile_rust,
            cell_devices,
            manifest,
            stages,
            print_rust_digests,
            empty_pool,
            expected_types,
            inputs_by_type,
            plans_by_stage,
            final_plans_by_type,
        } => {
            let invocations = load_manifest(&manifest, stages, empty_pool)?;
            let required = derive_required_inventory(
                &expected_types,
                stages,
                &inputs_by_type,
                &plans_by_stage,
                &final_plans_by_type,
            )?;

            let mut total_stats = ComparisonStats::default();
            let mut compared: BTreeMap<(String, usize), ComparedOutcome> = BTreeMap::new();
            let mut rust_digests: Vec<(usize, String, u64, String)> = Vec::new();

            for type_name in &expected_types {
                let inputs_path = &inputs_by_type[type_name];
                for stage in 0..=stages {
                    let plans_path = if stage < stages {
                        &plans_by_stage[&(stage, type_name.clone())]
                    } else {
                        &final_plans_by_type[type_name]
                    };
                    let subset = stage > 0;
                    let tmp = TempDirGuard::new("compile_cmp")?;
                    let py_out = tmp.path().join("py_responses.binpb");
                    let rs_out = tmp.path().join("rs_responses.binpb");

                    // Sequential execution: Python :compile first, then Rust :compile_rust.
                    run_compiler(
                        &compile_python,
                        "compile(python)",
                        inputs_path,
                        plans_path,
                        &py_out,
                        &cell_devices,
                        subset,
                    )?;
                    run_compiler(
                        &compile_rust,
                        "compile_rust",
                        inputs_path,
                        plans_path,
                        &rs_out,
                        &cell_devices,
                        subset,
                    )?;

                    let (round, rs_len, rs_sha256) = compare_response_files(
                        plans_path,
                        &py_out,
                        &rs_out,
                        &format!("{type_name}/r{stage}"),
                    )?;
                    rust_digests.push((stage, type_name.clone(), rs_len, rs_sha256));
                    total_stats.add_assign(&round.stats);
                    for (call_id, outcome) in round.outcomes {
                        if compared.insert((call_id.clone(), stage), outcome).is_some() {
                            return Err(format!(
                                "duplicate compared call id {call_id:?} in round {stage}"
                            ));
                        }
                    }
                    // `tmp` drops here, immediately freeing py_out and rs_out disk space.
                }
            }

            verify_pool_coverage(&invocations, &required, &compared, stages)?;
            if print_rust_digests {
                for (stage, type_name, rs_len, rs_sha256) in &rust_digests {
                    println!("RUST_DIGEST: {stage} {type_name} {rs_len} {rs_sha256}");
                }
            }
            println!(
                "E2E_SUMMARY: rounds={} responses={} planned_simulations={} byte_identical={} \
                 mc_mismatch={} differing_mc_sims={} done_responses={} passthrough_errors={} \
                 compile_refusals={} compared_request_bytes={}",
                total_stats.rounds,
                total_stats.responses,
                total_stats.planned_simulations,
                total_stats.byte_identical,
                total_stats.mc_mismatch,
                total_stats.differing_mc_sims,
                total_stats.done_responses,
                total_stats.passthrough_errors,
                total_stats.compile_refusals,
                total_stats.compared_request_bytes,
            );
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("compare_responses: {err}");
            ExitCode::from(1)
        }
    }
}
