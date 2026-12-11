// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sessions on disk: each request that a pool's compile action wrote,
//! `<pool>/<set>_requests_<stage>/<digest>.binpb`, of every kind of pool
//! alike, and each session's result that the solver target wrote,
//! `.../ledare/sim/sessions/solve/<set>_results/<digest>/session.binpb`,
//! in the configuration that names the pool's round
//! (ledare/spec/simulation.bzl, `_compiled_stage` and `_solve`).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use buffa::Message;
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
        Ok(bytes) => match SessionResult::decode_from_slice(&bytes) {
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

/// The simulations of each session that a pool's indexes name, by its
/// digest: of each stage's index, `compiled_<stage>.binpb`, and its
/// simulations, `simulations_<stage>.binpb`, each simulation by its name,
/// where its type named it, its invocation and its position among the
/// invocation's simulations of the stage, and its Monte Carlo sample; and
/// what of them doesn't read.
pub fn simulations(pool: &Path) -> (BTreeMap<String, Vec<String>>, Vec<String>) {
    let mut named: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut problems = Vec::new();
    for path in entries(pool) {
        let Some(stage) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("compiled_"))
            .and_then(|name| name.strip_suffix(".binpb"))
            .and_then(|stage| stage.parse::<u32>().ok())
        else {
            continue;
        };
        let compiled = match fs::read(&path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| Compiled::decode_from_slice(&bytes).map_err(|e| e.to_string()))
        {
            Ok(compiled) => compiled,
            Err(error) => {
                problems.push(format!("{}: {error}", path.display()));
                continue;
            }
        };
        let file = pool.join(format!("simulations_{stage}.binpb"));
        let given = fs::read(&file)
            .ok()
            .and_then(|bytes| StageSimulations::decode_from_slice(&bytes).ok());
        if given.is_none() {
            problems.push(format!("{}: not on disk or doesn't read", file.display()));
        }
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
            named.entry(member.session.clone()).or_default().push(said);
        }
    }
    (named, problems)
}
