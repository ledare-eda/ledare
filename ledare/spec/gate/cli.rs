// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Command-line interface for `pool_gate`:
//!
//!     pool_gate list [--pairing] --output=<path> [--workspace=<dir>] [--timeout=<seconds>] [<patterns>...] [-- <bazel-options>...]
//!     pool_gate compare [--allow-identity-changes=<scope>]... [--allow-dealt-mismatch=<scope>]... <before> <after>
//!     pool_gate held --output=<path> [--workspace=<dir>] [--timeout=<seconds>] [<patterns>...] [-- <bazel-options>...]
//!     pool_gate compare-held [--pair-sessions-by-place] <before> <after>
//!
//! Parsed with `lexopt`. Relative paths resolve against `BUILD_WORKING_DIRECTORY`
//! (set by `bazel run`) or the current working directory. `list` runs `$BAZEL`
//! (default `bazel`) in `--workspace` or `BUILD_WORKSPACE_DIRECTORY`, bounded by
//! a finite deadline (`--timeout`, default 3600 s) that stops its Bazel child
//! with SIGINT (escalating to SIGKILL after 60 s).

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command as ProcessCommand, ExitCode, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use buffa::{Message, MessageField};
use gate_rust_proto::ledare::spec::gate::PoolListing;
use lexopt::Arg;

use crate::compare_held::{HeldOptions, compare_held};
use crate::held::{
    HELD_DOWNLOAD_REGEX, HELD_FORMAT, HeldReader, HeldWriter, PDK_FACTS, SessionDirectories,
    held_pool, load_facts, parse_held_build_events,
};
use crate::{
    AllowDealtMismatch, AllowIdentityChanges, DOWNLOAD_REGEX, UNLISTED_ASPECT,
    UNLISTED_OUTPUT_GROUP, compare_listings, format_listing, inspect_pool, inspect_pool_pairing,
    load_listing, parse_build_events, parse_build_events_pairing, parse_execution_log,
    parse_query_label_kind, query_expression, stage_results_query_expression, stage_results_stage,
    validate_listing,
};

/// Default finite deadline for `pool_gate list` (in seconds), matching
/// CLAUDE.md's standard Bazel timeout.
pub const DEFAULT_TIMEOUT_SECS: u64 = 3600;

/// The longest `--timeout`, a week: longer than any pool's build, and far
/// within what a deadline of `Instant` holds.
pub const MAX_TIMEOUT_SECS: u64 = 7 * 24 * 3600;

/// Grace period after sending SIGINT to a timed-out Bazel child before
/// escalating to SIGKILL, matching `timeout -k 60 -s INT`.
pub const DEFAULT_KILL_GRACE: Duration = Duration::from_secs(60);

const POLL_INTERVAL: Duration = Duration::from_millis(25);

const USAGE: &str = "\
Usage:
  pool_gate list [--pairing] --output=<path> [--workspace=<dir>] [--timeout=<seconds>] [<patterns>...] [-- <bazel-options>...]
  pool_gate compare [--allow-identity-changes=<scope>]... [--allow-dealt-mismatch=<scope>]... <before> <after>
  pool_gate held --output=<path> [--workspace=<dir>] [--timeout=<seconds>] [<patterns>...] [-- <bazel-options>...]
  pool_gate compare-held [--pair-sessions-by-place] <before> <after>

Commands:
  list     Query and build simulation pools, then write a deterministic listing
           of each stage's decoded plan (identity apart) and request digests.
           With --pairing, writes a binary PoolListing (.binpb) with full
           decoded plans, authenticated mismatch member records, and a bound
           execution log captured directly from the build (refusing any
           caller-supplied --execution_log_* flag after '--').
           Defaults to //blocks/... + //ledare/... + //framework_tests/...,
           excluding negative fails_to_build_test fixtures and wiring-only
           fixtures under //ledare/tests/ tagged 'no-pool-gate' (refused
           elsewhere); exclusions start with -//... .
           Unlisted layout pools (SimulationsInfo.listed == False, signalled
           via //ledare/spec/gate:unlisted.bzl%unlisted_pool) are skipped and
           reported on stdout; active pools that emit no stage plan, and a
           scope with no active pool, are refused. Pass Bazel build flags
           after '--'.
           --timeout defaults to 3600 s and stops Bazel with SIGINT.
  compare  Compare two non-empty listings (.txtpb or .binpb). Refuses empty
           listings, pools with no stages, or pools whose stages disagree on
           identity.
           --allow-identity-changes=<scope> permits pool-wide identity changes
           only for the named pool kinds: 'spec' (spec_simulations, step 3),
           'signoff' (symmetry/electromigration/channel_simulations, step 7),
           or a comma-separated list of rule kinds.
           --allow-dealt-mismatch=<scope> permits Decided 4 dealt-Monte Carlo
           pairing only for 'spec' (spec_simulations) or 'symmetry'
           (symmetry_simulations), requiring pairing (.binpb) listings and
           verifying the after listing's bound execution log against expected
           changed request paths and per-spawn execute-once counts.
           Exits 0 on pass, 1 on diff.
  held     Query and build the pools as list does, downloading every
           session's result too, and write a binary HeldListing (.binpb) of
           what step 6 holds equal: each stage's simulations by their places,
           its sessions by their members' keys, and every file of every
           session, each plot's columns by their identities, which the
           gate's own resolver gives them, with the SHA-256 of their values.
  compare-held
           Compare two held listings of one format, pool by pool, each pool
           validated whole first: the simulations by their places and what
           each reads, and the sessions by their sets and members' keys and
           every file and record of each.
           --pair-sessions-by-place pairs sessions instead by the places of
           the simulations that name each of their ranks, for a change that
           renames members' keys (PR 6.3): keys, ranks, decks and files'
           names may differ, the keys that change reported apart; every file
           and record of every paired session is compared by its place.
           Exits 0 when they are equal, 1 on a difference or a refusal.
";

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Help,
    List {
        output: PathBuf,
        pairing: bool,
        workspace: Option<PathBuf>,
        timeout_secs: u64,
        patterns: Vec<String>,
        bazel_args: Vec<OsString>,
    },
    Compare {
        before: PathBuf,
        after: PathBuf,
        allow_identity_changes: AllowIdentityChanges,
        allow_dealt_mismatch: AllowDealtMismatch,
    },
    Held {
        output: PathBuf,
        workspace: Option<PathBuf>,
        timeout_secs: u64,
        patterns: Vec<String>,
        bazel_args: Vec<OsString>,
    },
    CompareHeld {
        before: PathBuf,
        after: PathBuf,
        pair_sessions_by_place: bool,
    },
}

/// Parses `argv` (excluding the program name) into an `Action`.
pub fn parse_args(argv: &[OsString]) -> Result<Action, String> {
    let Some((first, rest)) = argv.split_first() else {
        return Err(format!("missing subcommand\n\n{USAGE}"));
    };
    let Some(cmd) = first.to_str() else {
        return Err("subcommand must be valid UTF-8".to_string());
    };
    match cmd {
        "-h" | "--help" | "help" => Ok(Action::Help),
        "list" => parse_list_args(rest),
        "compare" => parse_compare_args(rest),
        "held" => parse_held_args(rest),
        "compare-held" => parse_compare_held_args(rest),
        other => Err(format!(
            "unknown subcommand {other:?} (expected 'list', 'compare', 'held' or 'compare-held')\n\n{USAGE}"
        )),
    }
}

/// `held`'s arguments, `list`'s without `--pairing`.
fn parse_held_args(args: &[OsString]) -> Result<Action, String> {
    match parse_list_args(args)? {
        Action::List { pairing: true, .. } => Err("held takes no --pairing".to_string()),
        Action::List {
            output,
            workspace,
            timeout_secs,
            patterns,
            bazel_args,
            ..
        } => Ok(Action::Held {
            output,
            workspace,
            timeout_secs,
            patterns,
            bazel_args,
        }),
        other => Ok(other),
    }
}

/// `compare-held`'s arguments: two listings' paths.
fn parse_compare_held_args(args: &[OsString]) -> Result<Action, String> {
    let mut parser = lexopt::Parser::from_args(args);
    let mut positional: Vec<PathBuf> = Vec::new();
    let mut pair_sessions_by_place = false;
    while let Some(arg) = parser
        .next()
        .map_err(|err| format_lexopt_error(err, false))?
    {
        match arg {
            Arg::Long("help") | Arg::Short('h') => return Ok(Action::Help),
            Arg::Long("pair-sessions-by-place") => {
                if pair_sessions_by_place {
                    return Err("--pair-sessions-by-place given twice".to_string());
                }
                pair_sessions_by_place = true;
            }
            Arg::Value(val) => positional.push(PathBuf::from(val)),
            Arg::Long(other) => return Err(format!("unknown option '--{other}'")),
            Arg::Short(ch) => return Err(format!("unknown option '-{ch}'")),
        }
    }
    let [before, after]: [PathBuf; 2] = positional.try_into().map_err(|given: Vec<PathBuf>| {
        format!(
            "compare-held expects exactly two listing paths (<before> <after>), got {}",
            given.len()
        )
    })?;
    Ok(Action::CompareHeld {
        before,
        after,
        pair_sessions_by_place,
    })
}

/// Checks whether a Bazel flag in `-- <bazel-options>` is an
/// `--execution_log_*` (or `--noexecution_log_*`) flag, which `list --pairing`
/// refuses because it captures its own bound execution log.
fn is_execution_log_flag(arg: &OsStr) -> bool {
    let Some(s) = arg.to_str() else {
        return false;
    };
    s.starts_with("--execution_log_") || s.starts_with("--noexecution_log_")
}

fn parse_list_args(args: &[OsString]) -> Result<Action, String> {
    let (gate_args, bazel_args) = match args.iter().position(|a| a == "--") {
        Some(idx) => (&args[..idx], args[idx + 1..].to_vec()),
        None => (args, Vec::new()),
    };

    let mut parser = lexopt::Parser::from_args(gate_args);
    let mut output: Option<PathBuf> = None;
    let mut pairing = false;
    let mut workspace: Option<PathBuf> = None;
    let mut timeout_secs: Option<u64> = None;
    let mut patterns: Vec<String> = Vec::new();

    loop {
        // Peek for negative Bazel target patterns (`-//...`) before lexopt
        // interprets the leading `-` as a short flag.
        if let Some(mut raw) = parser.try_raw_args()
            && let Some(next) = raw.peek()
            && let Some(s) = next.to_str()
            && s.starts_with("-//")
        {
            patterns.push(s.to_string());
            raw.next();
            continue;
        }
        let Some(arg) = parser
            .next()
            .map_err(|err| format_lexopt_error(err, true))?
        else {
            break;
        };
        match arg {
            Arg::Long("help") | Arg::Short('h') => return Ok(Action::Help),
            Arg::Long("pairing") => {
                if pairing {
                    return Err("--pairing given twice".to_string());
                }
                pairing = true;
            }
            Arg::Long("output") => {
                let val = parser.value().map_err(|err| err.to_string())?;
                if output.replace(PathBuf::from(val)).is_some() {
                    return Err("--output given twice".to_string());
                }
            }
            Arg::Long("workspace") => {
                let val = parser.value().map_err(|err| err.to_string())?;
                if workspace.replace(PathBuf::from(val)).is_some() {
                    return Err("--workspace given twice".to_string());
                }
            }
            Arg::Long("timeout") => {
                let val = parser
                    .value()
                    .map_err(|err| err.to_string())?
                    .into_string()
                    .map_err(|_| "--timeout must be valid UTF-8".to_string())?;
                let secs: u64 =
                    val.parse().ok().filter(|&n| n > 0).ok_or_else(|| {
                        format!("--timeout must be a positive integer, got {val:?}")
                    })?;
                // A deadline that `Instant` can hold, so that `run_list`'s
                // `Instant::now() + timeout` can't overflow.
                if secs > MAX_TIMEOUT_SECS {
                    return Err(format!(
                        "--timeout must be at most {MAX_TIMEOUT_SECS} s, got {val:?}"
                    ));
                }
                if timeout_secs.replace(secs).is_some() {
                    return Err("--timeout given twice".to_string());
                }
            }
            Arg::Value(val) => {
                let s = val
                    .into_string()
                    .map_err(|_| "target pattern must be valid UTF-8".to_string())?;
                patterns.push(s);
            }
            Arg::Long(other) => {
                return Err(format!(
                    "unknown option '--{other}' (pass Bazel build options after '--')"
                ));
            }
            Arg::Short(ch) => {
                return Err(format!(
                    "unknown option '-{ch}' (pass Bazel build options after '--')"
                ));
            }
        }
    }

    if pairing && let Some(bad) = bazel_args.iter().find(|arg| is_execution_log_flag(arg)) {
        return Err(format!(
            "list --pairing refuses caller-supplied execution log flag {:?} \
             (it captures a fresh bound --execution_log_json_file directly from its own build)",
            bad.to_string_lossy()
        ));
    }

    let output = output.ok_or_else(|| "--output=<path> is required".to_string())?;
    Ok(Action::List {
        output,
        pairing,
        workspace,
        timeout_secs: timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS),
        patterns,
        bazel_args,
    })
}

fn parse_compare_args(args: &[OsString]) -> Result<Action, String> {
    let mut parser = lexopt::Parser::from_args(args);
    let mut allow_identity_changes = AllowIdentityChanges::none();
    let mut allow_dealt_mismatch = AllowDealtMismatch::none();
    let mut positional: Vec<PathBuf> = Vec::new();

    while let Some(arg) = parser
        .next()
        .map_err(|err| format_lexopt_error(err, false))?
    {
        match arg {
            Arg::Long("help") | Arg::Short('h') => return Ok(Action::Help),
            Arg::Long("allow-identity-changes") => {
                let val = parser
                    .value()
                    .map_err(|_| {
                        "--allow-identity-changes requires a scope ('spec', 'signoff', or a pool rule kind)"
                            .to_string()
                    })?
                    .into_string()
                    .map_err(|_| "--allow-identity-changes scope must be valid UTF-8".to_string())?;
                allow_identity_changes.add_scopes(&val)?;
            }
            Arg::Long("allow-dealt-mismatch") => {
                let val = parser
                    .value()
                    .map_err(|_| {
                        "--allow-dealt-mismatch requires a scope ('spec' or 'symmetry')".to_string()
                    })?
                    .into_string()
                    .map_err(|_| "--allow-dealt-mismatch scope must be valid UTF-8".to_string())?;
                allow_dealt_mismatch.add_scopes(&val)?;
            }
            Arg::Value(val) => positional.push(PathBuf::from(val)),
            Arg::Long(other) => return Err(format!("unknown option '--{other}'")),
            Arg::Short(ch) => return Err(format!("unknown option '-{ch}'")),
        }
    }

    if positional.len() != 2 {
        return Err(format!(
            "compare expects exactly two listing paths (<before> <after>), got {}",
            positional.len()
        ));
    }
    let mut iter = positional.into_iter();
    Ok(Action::Compare {
        before: iter.next().expect("checked len == 2"),
        after: iter.next().expect("checked len == 2"),
        allow_identity_changes,
        allow_dealt_mismatch,
    })
}

fn format_lexopt_error(err: lexopt::Error, hint_bazel: bool) -> String {
    if hint_bazel {
        format!("{err} (pass Bazel build options after '--')")
    } else {
        err.to_string()
    }
}

/// Runtime context supplied by `main_entry` or overridden by unit tests.
pub struct Context<'a> {
    pub workspace: Option<PathBuf>,
    pub working_dir: PathBuf,
    pub bazel: OsString,
    pub extra_env: &'a [(OsString, OsString)],
    pub kill_grace: Duration,
}

/// Resolves `path` against `working_dir` when relative.
fn resolve_path(working_dir: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        working_dir.join(path)
    }
}

/// Temporary directory removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Result<Self, String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        let pid = std::process::id();
        for _ in 0..100 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("{prefix}-{pid}-{n}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => {
                    return Err(format!(
                        "can't create temporary directory {}: {err}",
                        dir.display()
                    ));
                }
            }
        }
        Err("can't allocate a unique temporary directory".to_string())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Sends SIGINT to a live (not yet reaped) child process so Bazel stops
/// cleanly without crashing its server.
#[cfg(unix)]
fn send_sigint(child: &Child) {
    if let Ok(pid) = libc::pid_t::try_from(child.id()) {
        // SAFETY: `child` has not been waited/reaped yet, so `pid` still
        // refers to our child process and cannot have been recycled.
        unsafe {
            libc::kill(pid, libc::SIGINT);
        }
    }
}

#[cfg(not(unix))]
fn send_sigint(child: &Child) {
    let _ = child;
}

/// Runs `cmd` until completion or `deadline`. Past `deadline`, sends SIGINT
/// and waits up to `kill_grace` before escalating to SIGKILL, always reaping
/// the child before returning.
fn run_with_timeout(
    mut cmd: ProcessCommand,
    description: &str,
    capture_stdout: bool,
    deadline: Instant,
    total_timeout_secs: u64,
    kill_grace: Duration,
) -> Result<(ExitStatus, Vec<u8>), String> {
    if Instant::now() >= deadline {
        return Err(format!(
            "{description} timed out after {total_timeout_secs}s before starting"
        ));
    }
    if capture_stdout {
        cmd.stdout(Stdio::piped());
    }
    cmd.stderr(Stdio::inherit());

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("failed to start {description}: {err}"))?;

    // Drain piped stdout on a helper thread so a large query result cannot
    // block the child while we monitor the deadline. The thread hands its
    // result over a channel, so that waiting for it is bounded too: a process
    // that the child started can hold the pipe open after the child is gone,
    // and the thread is then left behind, detached, rather than joined.
    let reader = if capture_stdout {
        let mut pipe = child.stdout.take().expect("piped stdout");
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut buf = Vec::new();
            let res = pipe.read_to_end(&mut buf).map(|_| buf);
            let _ = sender.send(res);
        });
        Some(receiver)
    } else {
        None
    };

    // The captured stdout, waited for until `until` at the latest.
    let finish_reader = |receiver: Option<mpsc::Receiver<std::io::Result<Vec<u8>>>>,
                         until: Instant|
     -> Result<Vec<u8>, String> {
        let Some(receiver) = receiver else {
            return Ok(Vec::new());
        };
        match receiver.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(res) => res.map_err(|err| format!("failed to read stdout of {description}: {err}")),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(format!(
                "{description} timed out after {total_timeout_secs}s (its stdout stayed open, \
                 held by a process that it started)"
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(format!("stdout reader thread panicked for {description}"))
            }
        }
    };

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = finish_reader(reader, deadline.max(Instant::now() + kill_grace))?;
                return Ok((status, stdout));
            }
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    send_sigint(&child);
                    let kill_at = Instant::now() + kill_grace;
                    let escalated = loop {
                        match child.try_wait() {
                            Ok(Some(_)) => break false,
                            Ok(None) => {
                                let rem = kill_at.saturating_duration_since(Instant::now());
                                if rem.is_zero() {
                                    let _ = child.kill();
                                    let _ = child.wait();
                                    break true;
                                }
                                thread::sleep(rem.min(POLL_INTERVAL));
                            }
                            Err(_) => {
                                let _ = child.kill();
                                let _ = child.wait();
                                break true;
                            }
                        }
                    };
                    let _ = finish_reader(reader, Instant::now() + kill_grace);
                    let how = if escalated {
                        "sent SIGINT, then SIGKILL"
                    } else {
                        "sent SIGINT"
                    };
                    return Err(format!(
                        "{description} timed out after {total_timeout_secs}s ({how})"
                    ));
                }
                let rem = deadline.saturating_duration_since(now);
                thread::sleep(rem.min(POLL_INTERVAL));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = finish_reader(reader, Instant::now() + kill_grace);
                return Err(format!("failed while waiting for {description}: {err}"));
            }
        }
    }
}

/// Executes `action`, returning the exit status code (0 = ok, 1 = diff/failure,
/// 2 = usage error).
pub fn execute(
    argv: &[OsString],
    ctx: &Context<'_>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let action = match parse_args(argv) {
        Ok(action) => action,
        Err(msg) => {
            let _ = writeln!(stderr, "{msg}");
            return 2;
        }
    };
    match action {
        Action::Help => {
            let _ = write!(stdout, "{USAGE}");
            0
        }
        Action::List {
            output,
            pairing,
            workspace,
            timeout_secs,
            patterns,
            bazel_args,
        } => {
            let workspace_dir = match workspace.or_else(|| ctx.workspace.clone()) {
                Some(dir) => dir,
                None => {
                    let _ = writeln!(
                        stderr,
                        "Run with bazel run (BUILD_WORKSPACE_DIRECTORY is not set) or pass --workspace=<dir>."
                    );
                    return 2;
                }
            };
            let output_path = resolve_path(&ctx.working_dir, &output);
            match run_list(
                &workspace_dir,
                &ctx.bazel,
                ctx.extra_env,
                &output_path,
                pairing,
                timeout_secs,
                ctx.kill_grace,
                &patterns,
                &bazel_args,
                stdout,
            ) {
                Ok(()) => 0,
                Err(msg) => {
                    let _ = writeln!(stderr, "{msg}");
                    1
                }
            }
        }
        Action::Compare {
            before,
            after,
            allow_identity_changes,
            allow_dealt_mismatch,
        } => {
            let before_path = resolve_path(&ctx.working_dir, &before);
            let after_path = resolve_path(&ctx.working_dir, &after);
            match run_compare(
                &before_path,
                &after_path,
                &allow_identity_changes,
                &allow_dealt_mismatch,
                stdout,
            ) {
                Ok(true) => 0,
                Ok(false) => 1,
                Err(msg) => {
                    let _ = writeln!(stderr, "{msg}");
                    1
                }
            }
        }
        Action::Held {
            output,
            workspace,
            timeout_secs,
            patterns,
            bazel_args,
        } => {
            let Some(workspace_dir) = workspace.or_else(|| ctx.workspace.clone()) else {
                let _ = writeln!(
                    stderr,
                    "Run with bazel run (BUILD_WORKSPACE_DIRECTORY is not set) or pass --workspace=<dir>."
                );
                return 2;
            };
            let output_path = resolve_path(&ctx.working_dir, &output);
            match run_held(
                &workspace_dir,
                ctx,
                &output_path,
                timeout_secs,
                &patterns,
                &bazel_args,
                stdout,
            ) {
                Ok(()) => 0,
                Err(msg) => {
                    let _ = writeln!(stderr, "{msg}");
                    1
                }
            }
        }
        Action::CompareHeld {
            before,
            after,
            pair_sessions_by_place,
        } => {
            let before_path = resolve_path(&ctx.working_dir, &before);
            let after_path = resolve_path(&ctx.working_dir, &after);
            let options = HeldOptions {
                pair_sessions_by_place,
            };
            match run_compare_held(&before_path, &after_path, options, stdout) {
                Ok(true) => 0,
                Ok(false) => 1,
                Err(msg) => {
                    let _ = writeln!(stderr, "{msg}");
                    1
                }
            }
        }
    }
}

/// Lists what step 6 holds equal of the pools of `patterns`: queries them as
/// `list` does, builds them with every session's result downloaded and the
/// PDKs' facts, and writes each pool's listing as soon as it is made.
fn run_held(
    workspace: &Path,
    ctx: &Context<'_>,
    output_path: &Path,
    timeout_secs: u64,
    patterns: &[String],
    bazel_args: &[OsString],
    stdout: &mut dyn Write,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let expr = query_expression(patterns);
    let mut query_cmd = ProcessCommand::new(&ctx.bazel);
    query_cmd
        .arg("query")
        .arg("--output=label_kind")
        .arg(&expr)
        .current_dir(workspace)
        .envs(ctx.extra_env.iter().map(|(k, v)| (k, v)));
    let (status, bytes) = run_with_timeout(
        query_cmd,
        "bazel query",
        true,
        deadline,
        timeout_secs,
        ctx.kill_grace,
    )?;
    if !status.success() {
        return Err(format!("bazel query failed (exit {:?})", status.code()));
    }
    let text = String::from_utf8(bytes)
        .map_err(|err| format!("bazel query output is not valid UTF-8: {err}"))?;
    let pool_kinds = parse_query_label_kind(&text)?;
    if pool_kinds.is_empty() {
        return Err(format!("No simulation pools found for: {expr}"));
    }
    let targets: Vec<String> = pool_kinds.keys().cloned().collect();
    let mut built = targets.clone();
    built.push(PDK_FACTS.to_string());

    let tmp = TempDir::new("ledare-pool-gate-held")?;
    let targets_file = tmp.path().join("targets.txt");
    let events_file = tmp.path().join("events.json");
    fs::write(&targets_file, format!("{}\n", built.join("\n")))
        .map_err(|err| format!("can't write {}: {err}", targets_file.display()))?;
    let mut build = ProcessCommand::new(&ctx.bazel);
    build
        .arg("build")
        .arg("--remote_download_outputs=minimal")
        .args(bazel_args)
        .arg(format!("--remote_download_regex={HELD_DOWNLOAD_REGEX}"))
        .arg(format!("--aspects={UNLISTED_ASPECT}"))
        .arg(format!("--output_groups=+{UNLISTED_OUTPUT_GROUP}"))
        .arg(format!("--build_event_json_file={}", events_file.display()))
        .arg(format!("--target_pattern_file={}", targets_file.display()))
        .current_dir(workspace)
        .envs(ctx.extra_env.iter().map(|(k, v)| (k, v)));
    let (status, _) = run_with_timeout(
        build,
        "bazel build",
        false,
        deadline,
        timeout_secs,
        ctx.kill_grace,
    )?;
    if !status.success() {
        return Err(format!("bazel build failed (exit {:?})", status.code()));
    }

    let bep = parse_build_events(&events_file, &targets)?;
    for skipped in &bep.skipped_unlisted {
        let _ = writeln!(stdout, "Skipped unlisted pool: {skipped}");
    }
    no_active_pools(bep.pools.is_empty(), bep.skipped_unlisted.len(), &expr)?;
    let listed: Vec<String> = bep.pools.keys().cloned().collect();
    let held_bep = parse_held_build_events(&events_file, &listed)?;
    let facts = load_facts(&held_bep.facts)?;

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|err| format!("can't create {}: {err}", parent.display()))?;
    }
    let started = Instant::now();
    let mut writer = HeldWriter::create(output_path, HELD_FORMAT)?;
    let empty = SessionDirectories::new();
    let (mut stages, mut simulations, mut sessions, mut files) = (0usize, 0usize, 0usize, 0usize);
    for (target, location) in &bep.pools {
        if Instant::now() >= deadline {
            return Err(format!(
                "held timed out after {timeout_secs}s while listing"
            ));
        }
        let &kind = pool_kinds
            .get(target)
            .ok_or_else(|| format!("{target}: missing rule kind from bazel query"))?;
        let pool = held_pool(
            target,
            kind,
            &location.dir,
            location.final_stage,
            held_bep.sessions.get(target).unwrap_or(&empty),
            &facts,
        )?;
        stages += pool.stages.len();
        for stage in &pool.stages {
            simulations += stage.simulations.len();
            sessions += stage.sessions.len();
            files += stage.sessions.iter().map(|s| s.files.len()).sum::<usize>();
        }
        writer.pool(&pool)?;
    }
    let size = writer.finish()?;
    let skipped = bep.skipped_unlisted.len();
    let _ = writeln!(
        stdout,
        "Listed {} pool(s){} ({stages} stages, {simulations} simulations, {sessions} sessions, {files} files) in {:.1} s to {} ({size} bytes).",
        bep.pools.len(),
        if skipped > 0 {
            format!(", skipped {skipped} unlisted")
        } else {
            String::new()
        },
        started.elapsed().as_secs_f64(),
        output_path.display()
    );
    Ok(())
}

/// Compares two held listings, one pool of each at a time.
fn run_compare_held(
    before_path: &Path,
    after_path: &Path,
    options: HeldOptions,
    stdout: &mut dyn Write,
) -> Result<bool, String> {
    let mut before = HeldReader::open(before_path)?;
    let mut after = HeldReader::open(after_path)?;
    let comparison = compare_held(&mut before, &mut after, options)?;
    let _ = write!(stdout, "{}", comparison.format_report());
    Ok(comparison.passed())
}

/// Refuses a scope whose pools are all unlisted, before `list` writes a
/// listing that `compare` would refuse as empty.
fn no_active_pools(empty: bool, skipped: usize, expr: &str) -> Result<(), String> {
    if empty {
        return Err(format!(
            "No active simulation pools found ({skipped} unlisted skipped) for: {expr}"
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_list(
    workspace: &Path,
    bazel: &OsStr,
    extra_env: &[(OsString, OsString)],
    output_path: &Path,
    pairing: bool,
    timeout_secs: u64,
    kill_grace: Duration,
    patterns: &[String],
    bazel_args: &[OsString],
    stdout: &mut dyn Write,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let query = |expr: &str, output: &str| -> Result<String, String> {
        let mut query_cmd = ProcessCommand::new(bazel);
        query_cmd
            .arg("query")
            .arg(output)
            .arg(expr)
            .current_dir(workspace)
            .envs(extra_env.iter().map(|(k, v)| (k, v)));
        let (query_status, query_bytes) = run_with_timeout(
            query_cmd,
            "bazel query",
            true,
            deadline,
            timeout_secs,
            kill_grace,
        )?;
        if !query_status.success() {
            return Err(format!(
                "bazel query failed (exit {:?})",
                query_status.code()
            ));
        }
        String::from_utf8(query_bytes)
            .map_err(|err| format!("bazel query output is not valid UTF-8: {err}"))
    };
    let expr = query_expression(patterns);
    let pool_kinds = parse_query_label_kind(&query(&expr, "--output=label_kind")?)?;
    if pool_kinds.is_empty() {
        return Err(format!("No simulation pools found for: {expr}"));
    }
    let targets: Vec<String> = pool_kinds.keys().cloned().collect();

    // Of a pairing listing, each pool's stages' results' targets too,
    // `<pool>_results_<stage>`, whose outputs are the solver target's
    // results of the stage, in the configuration of the stage's round.
    // Discovered from the selected pools' dependencies, then kept only
    // where owned by a pool in `pool_kinds`.
    let mut built = targets.clone();
    if pairing {
        let found = query(&stage_results_query_expression(patterns), "--output=label")?;
        built.extend(found.lines().map(str::trim).filter_map(|line| {
            let label = crate::normalize_label(line);
            let (pool, _) = label.rsplit_once("_results_")?;
            (pool_kinds.contains_key(pool) && stage_results_stage(label, pool).is_some())
                .then(|| label.to_string())
        }));
    }

    let tmp = TempDir::new("ledare-pool-gate")?;
    let targets_file = tmp.path().join("targets.txt");
    let events_file = tmp.path().join("events.json");
    let exec_log_file = tmp.path().join("execution_log.json");
    fs::write(&targets_file, format!("{}\n", built.join("\n")))
        .map_err(|err| format!("can't write {}: {err}", targets_file.display()))?;

    let mut build = ProcessCommand::new(bazel);
    build
        .arg("build")
        .arg("--remote_download_outputs=minimal")
        .args(bazel_args)
        .arg(format!("--remote_download_regex={DOWNLOAD_REGEX}"))
        .arg(format!("--aspects={UNLISTED_ASPECT}"))
        .arg(format!("--output_groups=+{UNLISTED_OUTPUT_GROUP}"));
    if pairing {
        build.arg("--output_groups=+gate_artifacts").arg(format!(
            "--execution_log_json_file={}",
            exec_log_file.display()
        ));
    }
    build
        .arg(format!("--build_event_json_file={}", events_file.display()))
        .arg(format!("--target_pattern_file={}", targets_file.display()))
        .current_dir(workspace)
        .envs(extra_env.iter().map(|(k, v)| (k, v)));
    let (build_status, _) = run_with_timeout(
        build,
        "bazel build",
        false,
        deadline,
        timeout_secs,
        kill_grace,
    )?;
    if !build_status.success() {
        return Err(format!(
            "bazel build failed (exit {:?})",
            build_status.code()
        ));
    }

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|err| format!("can't create {}: {err}", parent.display()))?;
    }

    if pairing {
        let bep = parse_build_events_pairing(&events_file, &targets)?;
        for skipped in &bep.skipped_unlisted {
            let _ = writeln!(stdout, "Skipped unlisted pool: {skipped}");
        }
        no_active_pools(bep.pools.is_empty(), bep.skipped_unlisted.len(), &expr)?;
        let listed_targets: Vec<String> = bep.pools.keys().cloned().collect();
        let exec_log = parse_execution_log(&exec_log_file, &bep.invocation_id, &listed_targets)?;
        let mut pools = Vec::with_capacity(bep.pools.len());
        let mut total_stages = 0usize;
        let mut total_requests = 0usize;
        for (target, artifacts) in &bep.pools {
            let &kind = pool_kinds
                .get(target)
                .ok_or_else(|| format!("{target}: missing rule kind from bazel query"))?;
            let pool = inspect_pool_pairing(target, kind, artifacts)?;
            total_stages += pool.stages.len();
            total_requests += pool
                .stages
                .iter()
                .map(|s| s.requests.len() + s.mismatch_requests.len())
                .sum::<usize>();
            pools.push(pool);
        }
        let logged_simulates = exec_log.simulate_actions.len();
        let logged_cache_hits = exec_log
            .simulate_actions
            .iter()
            .filter(|a| a.cache_hit)
            .count();
        let logged_executed = logged_simulates - logged_cache_hits;
        let invocation_id = bep.invocation_id.clone();
        let listed_count = pools.len();
        let skipped_count = bep.skipped_unlisted.len();

        let listing = PoolListing {
            pools,
            invocation_id: bep.invocation_id,
            execution_log: MessageField::some(exec_log),
            ..Default::default()
        };
        fs::write(output_path, listing.encode_to_vec())
            .map_err(|err| format!("can't write {}: {err}", output_path.display()))?;
        let skipped_suffix = if skipped_count > 0 {
            format!(", skipped {skipped_count} unlisted")
        } else {
            String::new()
        };
        let _ = writeln!(
            stdout,
            "Listed {listed_count} pool(s){skipped_suffix} ({total_stages} stages, {total_requests} requests, \
             invocation {invocation_id}, {logged_simulates} LedareSimulate: \
             {logged_cache_hits} cache_hit, {logged_executed} executed) to {}.",
            output_path.display()
        );
        return Ok(());
    }

    let bep = parse_build_events(&events_file, &targets)?;
    for skipped in &bep.skipped_unlisted {
        let _ = writeln!(stdout, "Skipped unlisted pool: {skipped}");
    }
    no_active_pools(bep.pools.is_empty(), bep.skipped_unlisted.len(), &expr)?;
    let mut pools = Vec::with_capacity(bep.pools.len());
    let mut total_stages = 0usize;
    let mut total_requests = 0usize;
    for (target, loc) in &bep.pools {
        let &kind = pool_kinds
            .get(target)
            .ok_or_else(|| format!("{target}: missing rule kind from bazel query"))?;
        let pool = inspect_pool(target, kind, &loc.dir, loc.final_stage)?;
        total_stages += pool.stages.len();
        total_requests += pool
            .stages
            .iter()
            .map(|s| s.requests.len() + s.mismatch_requests.len())
            .sum::<usize>();
        pools.push(pool);
    }
    let listed_count = pools.len();
    let skipped_count = bep.skipped_unlisted.len();

    let listing = PoolListing {
        pools,
        ..Default::default()
    };
    let text = format_listing(&listing);
    fs::write(output_path, text)
        .map_err(|err| format!("can't write {}: {err}", output_path.display()))?;
    let skipped_suffix = if skipped_count > 0 {
        format!(", skipped {skipped_count} unlisted")
    } else {
        String::new()
    };
    let _ = writeln!(
        stdout,
        "Listed {listed_count} pool(s){skipped_suffix} ({total_stages} stages, {total_requests} requests) to {}.",
        output_path.display()
    );
    Ok(())
}

fn run_compare(
    before_path: &Path,
    after_path: &Path,
    allow_identity_changes: &AllowIdentityChanges,
    allow_dealt_mismatch: &AllowDealtMismatch,
    stdout: &mut dyn Write,
) -> Result<bool, String> {
    let before =
        load_listing(before_path).map_err(|err| format!("{}: {err}", before_path.display()))?;
    let after =
        load_listing(after_path).map_err(|err| format!("{}: {err}", after_path.display()))?;
    validate_listing(&before).map_err(|err| format!("{}: {err}", before_path.display()))?;
    validate_listing(&after).map_err(|err| format!("{}: {err}", after_path.display()))?;

    let comparison = compare_listings(
        &before,
        &after,
        allow_identity_changes,
        allow_dealt_mismatch,
    )?;
    let report = comparison.format_report();
    let _ = write!(stdout, "{report}");
    Ok(comparison.passed())
}

/// Entry point called by `main.rs`.
pub fn main_entry() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let workspace = std::env::var_os("BUILD_WORKSPACE_DIRECTORY")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let working_dir = std::env::var_os("BUILD_WORKING_DIRECTORY")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let bazel = std::env::var_os("BAZEL")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| OsString::from("bazel"));

    let ctx = Context {
        workspace,
        working_dir,
        bazel,
        extra_env: &[],
        kill_grace: DEFAULT_KILL_GRACE,
    };
    let mut stdout = std::io::stdout().lock();
    let mut stderr = std::io::stderr().lock();
    let code = execute(&argv, &ctx, &mut stdout, &mut stderr);
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
