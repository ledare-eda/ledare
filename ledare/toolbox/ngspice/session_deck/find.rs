// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sessions on disk: each request that a pool's compile action wrote,
//! `<pool>/<set>_requests_<stage>/<digest>.binpb`, of every kind of pool
//! alike, and each session's result that the solver target wrote,
//! `.../ledare/sim/sessions/solve/<set>_results/<digest>/session.binpb`,
//! in the configuration that names the pool's round
//! (ledare/spec/simulation.bzl, `_compiled_stage` and `_solve`).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use index_rust_proto::ledare::sim::Compiled;
use session_buffa_proto::ledare::sim::SessionResult;
use session_buffa_proto::ledare::sim::failed_analysis::Fate;
use simulations_rust_proto::ledare::sim::StageSimulations;

/// A request on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub digest: String,
    pub path: PathBuf,
    /// The pool's directory, `<pool>`.
    pub pool: PathBuf,
    pub set: String,
    pub stage: u32,
    pub size: u64,
}

/// What a walk found: the requests, sorted by pool, stage, set and digest,
/// and each session's results' directories by its digest.
#[derive(Debug, Default)]
pub struct Found {
    pub requests: Vec<Request>,
    pub results: BTreeMap<String, Vec<PathBuf>>,
}

/// The set and the stage of a directory of requests, `<set>_requests_<stage>`,
/// a set named by lower-case letters and digits beginning with a letter.
pub fn requests_directory(name: &str) -> Option<(String, u32)> {
    let (set, stage) = name.rsplit_once("_requests_")?;
    let first = set.chars().next()?;
    let named = first.is_ascii_lowercase()
        && set
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let staged = !stage.is_empty() && stage.chars().all(|c| c.is_ascii_digit());
    (named && staged)
        .then(|| stage.parse().ok().map(|stage| (set.to_string(), stage)))
        .flatten()
}

/// Whether `digest` is a request's, 64 lower-case hexadecimal digits.
pub fn is_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// The digest of a request's file name, `<digest>.binpb`.
fn request_digest(name: &str) -> Option<&str> {
    name.strip_suffix(".binpb")
        .filter(|digest| is_digest(digest))
}

/// Whether `directory` is a solver target's directory of results,
/// `solve/<set>_results`.
fn is_results(directory: &Path) -> bool {
    let named = directory
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with("_results"));
    let solved = directory
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == "solve");
    named && solved
}

/// The requests and the sessions' results under `root`, and the results
/// under every configuration's output of the `bazel-out` that `root` is in,
/// where it is in one: Bazel writes a pool's results in the configuration
/// that names its round, not the pool's.
pub fn find(root: &Path) -> std::io::Result<Found> {
    let mut found = Found::default();
    let mut visited = HashSet::new();
    walk(root, true, &mut visited, &mut found)?;
    if let Some(out) = bazel_out(root) {
        for configuration in entries(&out) {
            let bin = configuration.join("bin");
            let mut solves = vec![bin.join("ledare/sim/sessions/solve")];
            solves.extend(
                entries(&bin.join("external"))
                    .into_iter()
                    .map(|repository| repository.join("ledare/sim/sessions/solve")),
            );
            for solve in solves {
                for results in entries(&solve) {
                    if is_results(&results) && visited.insert(canonical(&results)) {
                        results_of(&results, &mut found);
                    }
                }
            }
        }
    }
    found.requests.sort_by(|a, b| {
        (&a.pool, a.stage, &a.set, &a.digest).cmp(&(&b.pool, b.stage, &b.set, &b.digest))
    });
    Ok(found)
}

/// The directory `bazel-out` that `path`, resolved, is in.
fn bazel_out(path: &Path) -> Option<PathBuf> {
    canonical(path)
        .ancestors()
        .find(|ancestor| ancestor.file_name().is_some_and(|name| name == "bazel-out"))
        .map(Path::to_path_buf)
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The entries of `directory`, sorted; none where it doesn't read.
fn entries(directory: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// Walks `directory`, following links to directories once each, as Bazel's
/// runfiles and its links to tree artifacts are links, but into no
/// program's runfiles below the root.
fn walk(
    directory: &Path,
    root: bool,
    visited: &mut HashSet<PathBuf>,
    found: &mut Found,
) -> std::io::Result<()> {
    if !visited.insert(canonical(directory)) {
        return Ok(());
    }
    let read = match fs::read_dir(directory) {
        Ok(read) => read,
        Err(error) if root => return Err(error),
        Err(_) => return Ok(()),
    };
    let mut children: Vec<PathBuf> = read.flatten().map(|entry| entry.path()).collect();
    children.sort();
    for child in children {
        if !child.is_dir() {
            continue;
        }
        let Some(name) = child.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if let Some((set, stage)) = requests_directory(name) {
            if visited.insert(canonical(&child)) {
                requests_of(&child, directory, set, stage, found);
            }
        } else if is_results(&child) {
            if visited.insert(canonical(&child)) {
                results_of(&child, found);
            }
        } else if !name.ends_with(".runfiles") {
            walk(&child, false, visited, found)?;
        }
    }
    Ok(())
}

fn requests_of(directory: &Path, pool: &Path, set: String, stage: u32, found: &mut Found) {
    for path in entries(directory) {
        let Some(digest) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(request_digest)
        else {
            continue;
        };
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        found.requests.push(Request {
            digest: digest.to_string(),
            path: path.clone(),
            pool: pool.to_path_buf(),
            set: set.clone(),
            stage,
            size: metadata.len(),
        });
    }
}

fn results_of(directory: &Path, found: &mut Found) {
    for session in entries(directory) {
        let Some(digest) = session.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if is_digest(digest) && session.join("session.binpb").is_file() {
            found
                .results
                .entry(digest.to_string())
                .or_default()
                .push(session.clone());
        }
    }
}

/// What a session's result says: written whole, or with the analyses that
/// ngspice aborted and those that followed one; or why it doesn't read.
pub fn outcome(session: &Path) -> String {
    let path = session.join("session.binpb");
    let result = match fs::read(&path) {
        Ok(bytes) => match build_decode::decode::<SessionResult>(&bytes) {
            Ok(result) => result,
            Err(error) => return format!("a result that doesn't read ({error})"),
        },
        Err(error) => return format!("a result that doesn't read ({error})"),
    };
    if result.failed.is_empty() {
        return "result".to_string();
    }
    let plots = |fate: Fate| -> Vec<String> {
        result
            .failed
            .iter()
            .filter(|failed| failed.fate.as_known() == Some(fate))
            .flat_map(|failed| failed.plots.iter().cloned())
            .collect()
    };
    let mut said = vec![format!("aborted: {}", plots(Fate::ABORTED).join(", "))];
    let after = plots(Fate::AFTER);
    if !after.is_empty() {
        said.push(format!("failed after: {}", after.join(", ")));
    }
    format!("result, {}", said.join("; "))
}

/// How a stage's index (`compiled_<stage>.binpb`) fared on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageIndex {
    /// Decoded cleanly.
    Read,
    /// Absent from disk (`ErrorKind::NotFound`).
    Missing,
    /// Present, or failed with an I/O error other than `NotFound`, or failed to decode.
    Unread,
}

/// What a pool's indexes and simulations on disk say of its sessions.
#[derive(Debug, Default)]
pub struct PoolIndexes {
    /// The simulations of each session that the readable indexes name, by its digest.
    pub named: BTreeMap<String, Vec<String>>,
    /// Each stage discovered in the pool and how its `compiled_<stage>.binpb` fared.
    pub stages: BTreeMap<u32, StageIndex>,
    /// What of the pool's indexes or simulations was missing or didn't read.
    pub problems: Vec<String>,
    /// Whether any `compiled_<stage>.binpb` or `simulations_<stage>.binpb` wasn't on disk.
    pub missing_on_disk: bool,
}

/// The stage of a compiled index's file name, `compiled_<stage>.binpb`.
fn compiled_stage(name: &str) -> Option<u32> {
    let stage = name.strip_prefix("compiled_")?.strip_suffix(".binpb")?;
    let parsed = stage.parse::<u32>().ok()?;
    (parsed.to_string() == stage).then_some(parsed)
}

/// Records `file` (`simulations_<stage>.binpb`) as missing on disk without
/// reading or decoding it when its stage's `compiled_<stage>.binpb` didn't
/// read.
fn note_missing_simulations(file: &Path, indexes: &mut PoolIndexes) {
    if matches!(fs::metadata(file), Err(error) if error.kind() == ErrorKind::NotFound) {
        indexes.missing_on_disk = true;
        indexes
            .problems
            .push(format!("{}: not on disk", file.display()));
    }
}

/// The simulations of each session that a pool's indexes name, by its
/// digest: of each stage discovered from `<set>_requests_<stage>`
/// directories or `compiled_<stage>.binpb` files, its index
/// (`compiled_<stage>.binpb`) and its simulations
/// (`simulations_<stage>.binpb`), each simulation by its name where its type
/// named it, its invocation and its position among the invocation's
/// simulations of the stage, and its Monte Carlo sample; and what of them
/// was missing or didn't read.
///
/// Stages are not inferred from `simulations_<stage>.binpb`, because a
/// pool's final planning round writes `simulations_<stages>.binpb` without
/// running a compile action or writing `compiled_<stages>.binpb`.
pub fn simulations(pool: &Path) -> PoolIndexes {
    let mut stages = BTreeSet::new();
    for path in entries(pool) {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if let Some(stage) = compiled_stage(name) {
            stages.insert(stage);
        } else if path.is_dir()
            && let Some((_, stage)) = requests_directory(name)
        {
            stages.insert(stage);
        }
    }
    let mut indexes = PoolIndexes::default();
    for stage in stages {
        let path = pool.join(format!("compiled_{stage}.binpb"));
        let file = pool.join(format!("simulations_{stage}.binpb"));
        let compiled = match fs::read(&path) {
            Ok(bytes) => match build_decode::decode::<Compiled>(&bytes) {
                Ok(compiled) => compiled,
                Err(error) => {
                    indexes.stages.insert(stage, StageIndex::Unread);
                    indexes
                        .problems
                        .push(format!("{}: {error}", path.display()));
                    note_missing_simulations(&file, &mut indexes);
                    continue;
                }
            },
            Err(error) => {
                if error.kind() == ErrorKind::NotFound {
                    indexes.stages.insert(stage, StageIndex::Missing);
                    indexes.missing_on_disk = true;
                    indexes
                        .problems
                        .push(format!("{}: not on disk", path.display()));
                } else {
                    indexes.stages.insert(stage, StageIndex::Unread);
                    indexes
                        .problems
                        .push(format!("{}: {error}", path.display()));
                }
                note_missing_simulations(&file, &mut indexes);
                continue;
            }
        };
        indexes.stages.insert(stage, StageIndex::Read);
        let given = match fs::read(&file) {
            Ok(bytes) => match build_decode::decode::<StageSimulations>(&bytes) {
                Ok(given) => Some(given),
                Err(error) => {
                    indexes
                        .problems
                        .push(format!("{}: {error}", file.display()));
                    None
                }
            },
            Err(error) => {
                if error.kind() == ErrorKind::NotFound {
                    indexes.missing_on_disk = true;
                    indexes
                        .problems
                        .push(format!("{}: not on disk", file.display()));
                } else {
                    indexes
                        .problems
                        .push(format!("{}: {error}", file.display()));
                }
                None
            }
        };
        for (position, located) in compiled.simulations.iter().enumerate() {
            let Some(member) = compiled.members.get(located.member as usize) else {
                continue;
            };
            let mut said = match given
                .as_ref()
                .and_then(|given| given.simulations.get(position))
            {
                Some(simulation) if simulation.name.is_empty() => {
                    format!("{} #{}", simulation.invocation, simulation.position)
                }
                Some(simulation) => format!(
                    "{:?} ({} #{})",
                    simulation.name, simulation.invocation, simulation.position
                ),
                None => format!("stage {stage}'s simulation {position}"),
            };
            if located.seed != 0 {
                said.push_str(&format!(", sample {}", located.seed));
            }
            if member.stage != stage {
                said.push_str(&format!(", of stage {stage}"));
            }
            indexes
                .named
                .entry(member.session.clone())
                .or_default()
                .push(said);
        }
    }
    indexes
}
