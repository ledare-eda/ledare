// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A session's deck by hand, for finding a cause: list the solver sessions
//! on disk, write a session's deck into a directory with its PDK's models,
//! and run Ledare's bundled ngspice on that deck, edited however one likes,
//! reading its raw files as Arrow files with ngspice's vector names
//! (docs/simulations.md, "Running a session's deck by hand").
//!
//! ```text
//! session_deck list [DIRECTORY]
//! session_deck deck [--in DIRECTORY] [--models DIRECTORY] [--force] <DIGEST PREFIX | REQUEST> <DIRECTORY>
//! session_deck run [--timeout-s SECONDS] <DIRECTORY>
//! ```
//!
//! Each PDK of the ngspice simulator has its own program,
//! `<simulator>_session_deck` (ledare/toolbox/ngspice/defs.bzl), whose
//! runfiles hold ngspice and the PDK's sets of models, which it was built
//! with ([`Bundle`]). Nothing that it writes is read by a build, and nothing
//! of it is in a solver action's key: it is not the kernel, and runs no
//! check of the kernel's on what it runs
//! (decisions/netlists_and_simulation.md, "A session's deck is run by hand
//! by a tool of its own, ...").

pub mod find;
pub mod raw;
pub mod run;

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use deck_words::{MODELS, OUTPUT as SESSION_DIRECTORY};
use request_rust_proto::ledare::toolbox::ngspice::SessionRequest;
use request_rust_proto::ledare::toolbox::ngspice::output::Kind;

use crate::find::{PoolIndexes, Request, StageIndex};
use crate::run::{DECK, LOG, Ngspice, OUTPUT};

/// What a PDK's program was built with: the runfiles paths of ngspice's
/// launcher and of each set of models of the PDK's simulator, and the
/// simulator's label, which its messages name.
#[derive(Clone, Copy, Debug)]
pub struct Bundle {
    pub ngspice: &'static str,
    /// `<set>=<runfiles path>`, separated by `;`.
    pub model_sets: &'static str,
    pub simulator: &'static str,
}

impl Bundle {
    /// Each set's name and its runfiles path.
    fn sets(&self) -> Vec<(&'static str, &'static str)> {
        self.model_sets
            .split(';')
            .filter_map(|pair| pair.split_once('='))
            .collect()
    }
}

/// The spec of what `deck` and `list` print where no request is on disk: a
/// disk or remote cache that answered a pool's compile action leaves its
/// requests in the cache, as Bazel downloads only what a build asked for.
/// The pattern names a pool's requests, its indexes and its simulations, and
/// each session's result's protobuf, not its plots.
pub const DOWNLOAD_PATTERN: &str = r".*/([a-z][a-z0-9]*_requests_[0-9]+/[0-9a-f]{64}\.binpb|(compiled|simulations)_[0-9]+\.binpb|solve/[a-z][a-z0-9]*_results/[0-9a-f]{64}/session\.binpb)$";

/// Says how a pool's files come to disk when a cache left some of them off disk.
fn download_advice_for(opening: &str) -> String {
    format!(
        "{opening} Build the pool's target again with them downloaded:\n\
         \n  bazel build --remote_download_regex='{DOWNLOAD_PATTERN}' //<package>:<pool>\n\n\
         where <pool> is the pool's directory under bazel-bin/<package>/: a block's spec pool \
         `<block>_<pdk>_simulations` or `<block>_<pdk>_postlayout_simulations`, a sign-off \
         pool such as `<block>_<pdk>_electromigration_simulations`, or a look's own pool \
         `<look>_simulations`. Building the test or the look that reads it works too."
    )
}

/// Says how a pool's requests come to disk.
pub fn download_advice() -> String {
    download_advice_for(
        "A pool whose compile action a disk or remote cache answered has its requests in the \
         cache alone.",
    )
}

/// Says how a pool's indexes and simulations come to disk when its requests
/// are already on disk.
fn index_download_advice() -> String {
    download_advice_for(
        "A pool whose compile or planning action a disk or remote cache answered can leave its \
         indexes and simulations in the cache even when its requests are on disk.",
    )
}

/// A command's failure: a usage's (exit 2), what it found (exit 1), or a
/// run that went on past a failure, what it printed and the failure
/// (exit 1).
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Usage(String),
    Failed(String),
    Reported { printed: String, failure: String },
}

impl Failure {
    fn code(&self) -> u8 {
        match self {
            Failure::Usage(_) => 2,
            Failure::Failed(_) | Failure::Reported { .. } => 1,
        }
    }
}

fn failed(message: impl Into<String>) -> Failure {
    Failure::Failed(message.into())
}

const USAGE: &str = "usage:
  session_deck list [DIRECTORY]
  session_deck deck [--in DIRECTORY] [--models DIRECTORY] [--force] <DIGEST PREFIX | REQUEST> <DIRECTORY>
  session_deck run [--timeout-s SECONDS] <DIRECTORY>";

/// Where the command was started: `bazel run`'s working directory, or the
/// process's.
fn started() -> PathBuf {
    std::env::var_os("BUILD_WORKING_DIRECTORY")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// `path`, relative to where the command was started.
fn given(path: &OsString) -> PathBuf {
    started().join(path)
}

/// The workspace's `bazel-bin`, in where the command was started or above.
fn bazel_bin() -> Result<PathBuf, Failure> {
    let here = started();
    here.ancestors()
        .map(|directory| directory.join("bazel-bin"))
        .find(|bin| bin.is_dir())
        .ok_or_else(|| {
            failed(format!(
                "no bazel-bin in {} or above it: run this in a Bazel workspace, or name a \
                 directory",
                here.display()
            ))
        })
}

/// The directory of the program's runfiles, absolute, as the kernel finds
/// its own (solver/main.rs, `bundled`): ngspice's launcher finds its files
/// in a directory of runfiles, which a manifest isn't.
fn runfiles_directory() -> Result<PathBuf, Failure> {
    let built = "build it with --build_runfile_links and run it from bazel-bin, or with \
                 `bazel run`, or from a script that `bazel run --script_path` wrote";
    if std::env::var_os("RUNFILES_MANIFEST_FILE").is_some_and(|value| !value.is_empty()) {
        return Err(failed(format!(
            "RUNFILES_MANIFEST_FILE names a manifest, and ngspice's launcher needs a \
             directory of runfiles: {built}"
        )));
    }
    let found = runfiles::find_runfiles_dir()
        .map_err(|cause| failed(format!("no runfiles ({cause}): {built}")))?;
    let directory = std::env::current_dir()
        .map_err(|cause| failed(format!("no working directory: {cause}")))?
        .join(found);
    Ok(directory)
}

/// A file or a directory of the program's runfiles, by its runfiles path.
fn runfile(path: &str) -> Result<PathBuf, Failure> {
    let found = runfiles_directory()?.join(path);
    if !found.exists() {
        return Err(failed(format!(
            "{path} is not in the runfiles: build the program with --build_runfile_links, \
             or with `bazel run`"
        )));
    }
    Ok(found)
}

/// Runs the command line `arguments` with what `bundle` holds.
pub fn main(bundle: &Bundle, arguments: impl Iterator<Item = OsString>) -> ExitCode {
    match command(bundle, arguments.collect()) {
        Ok(printed) => {
            print!("{printed}");
            ExitCode::SUCCESS
        }
        Err(failure) => {
            let code = failure.code();
            match failure {
                Failure::Usage(message) => eprintln!("{message}\n{USAGE}"),
                Failure::Failed(message) => eprintln!("{message}"),
                Failure::Reported { printed, failure } => {
                    print!("{printed}");
                    eprintln!("{failure}");
                }
            }
            ExitCode::from(code)
        }
    }
}

/// What the command `arguments` prints, or why it fails.
fn command(bundle: &Bundle, arguments: Vec<OsString>) -> Result<String, Failure> {
    let mut parser = lexopt::Parser::from_args(arguments);
    let usage = |error: lexopt::Error| Failure::Usage(error.to_string());
    let Some(lexopt::Arg::Value(name)) = parser.next().map_err(usage)? else {
        return Err(Failure::Usage("no command".to_string()));
    };
    match name.to_str() {
        Some("list") => {
            let mut directory = None;
            while let Some(argument) = parser.next().map_err(usage)? {
                match argument {
                    lexopt::Arg::Value(value) if directory.is_none() => directory = Some(value),
                    other => return Err(Failure::Usage(other.unexpected().to_string())),
                }
            }
            let root = match directory {
                Some(directory) => given(&directory),
                None => bazel_bin()?,
            };
            list(&root)
        }
        Some("deck") => {
            let (mut within, mut models, mut force) = (None, None, false);
            let mut values = Vec::new();
            while let Some(argument) = parser.next().map_err(usage)? {
                match argument {
                    lexopt::Arg::Long("in") => within = Some(parser.value().map_err(usage)?),
                    lexopt::Arg::Long("models") => models = Some(parser.value().map_err(usage)?),
                    lexopt::Arg::Long("force") => force = true,
                    lexopt::Arg::Value(value) if values.len() < 2 => values.push(value),
                    other => return Err(Failure::Usage(other.unexpected().to_string())),
                }
            }
            let [session, directory] = values.as_slice() else {
                return Err(Failure::Usage(
                    "deck takes a session and a directory".to_string(),
                ));
            };
            let request = request_of(session, within.as_ref(), models.is_some())?;
            let models = match models {
                Some(models) => given(&models),
                None => set_models(bundle, &request.set)?,
            };
            deck(&request, &models, &given(directory), force)
        }
        Some("run") => {
            let mut timeout = None;
            let mut directory = None;
            while let Some(argument) = parser.next().map_err(usage)? {
                match argument {
                    lexopt::Arg::Long("timeout-s") => {
                        let value = parser.value().map_err(usage)?;
                        let seconds = value
                            .to_str()
                            .and_then(|text| text.parse::<f64>().ok())
                            .filter(|seconds| *seconds > 0.0)
                            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
                            .ok_or_else(|| {
                                Failure::Usage(format!(
                                    "--timeout-s takes a positive number of seconds, not {value:?}"
                                ))
                            })?;
                        timeout = Some(seconds);
                    }
                    lexopt::Arg::Value(value) if directory.is_none() => directory = Some(value),
                    other => return Err(Failure::Usage(other.unexpected().to_string())),
                }
            }
            let directory =
                directory.ok_or_else(|| Failure::Usage("run takes a directory".to_string()))?;
            let ngspice = Ngspice {
                program: runfile(bundle.ngspice)?,
                environment: vec![("RUNFILES_DIR".into(), runfiles_directory()?.into())],
            };
            run_deck(&ngspice, &given(&directory), timeout)
        }
        Some("-h" | "--help" | "help") => Ok(format!("{USAGE}\n")),
        _ => Err(Failure::Usage(format!("no command {name:?}"))),
    }
}

/// The pool's path, resolved, as its package and name read: below the
/// repository's directory of the last runfiles of its path, or else below
/// the last `bin`, where it has either.
fn pool_name(pool: &Path) -> String {
    let pool = fs::canonicalize(pool).unwrap_or_else(|_| pool.to_path_buf());
    let components: Vec<_> = pool.components().collect();
    let runfiles = components.iter().rposition(|component| {
        component
            .as_os_str()
            .to_string_lossy()
            .ends_with(".runfiles")
    });
    let below = runfiles.map(|at| at + 1).or_else(|| {
        components
            .iter()
            .rposition(|component| component.as_os_str() == "bin")
    });
    match below {
        Some(at) if at + 1 < components.len() => components[at + 1..]
            .iter()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        _ => pool.display().to_string(),
    }
}

/// Lists the sessions under `root`.
pub fn list(root: &Path) -> Result<String, Failure> {
    let found = find::find(root)
        .map_err(|error| failed(format!("can't read {}: {error}", root.display())))?;
    if found.requests.is_empty() {
        return Err(failed(format!(
            "no session's request is on disk under {}.\n{}",
            root.display(),
            download_advice()
        )));
    }
    let mut printed = String::new();
    let mut pool: Option<&Path> = None;
    let mut indexes = PoolIndexes::default();
    let mut missing_indexes = false;
    for request in &found.requests {
        if pool != Some(request.pool.as_path()) {
            pool = Some(request.pool.as_path());
            indexes = find::simulations(&request.pool);
            missing_indexes |= indexes.missing_on_disk;
            let _ = writeln!(printed, "pool {}", pool_name(&request.pool));
            for problem in &indexes.problems {
                let _ = writeln!(printed, "  index: {problem}");
            }
        }
        let outcome = match found.results.get(&request.digest) {
            Some(sessions) => find::outcome(&sessions[0]),
            None => "no result on disk".to_string(),
        };
        let _ = writeln!(
            printed,
            "  {}  {} stage {}  {} bytes  {}",
            request.digest, request.set, request.stage, request.size, outcome
        );
        match indexes.named.get(&request.digest) {
            Some(simulations) => {
                for simulation in simulations {
                    let _ = writeln!(printed, "      {simulation}");
                }
            }
            None => {
                let note = match indexes.stages.get(&request.stage) {
                    Some(StageIndex::Read) => {
                        format!("not named by stage {}'s index", request.stage)
                    }
                    Some(StageIndex::Unread) => {
                        format!("stage {}'s index didn't read", request.stage)
                    }
                    Some(StageIndex::Missing) | None => {
                        format!("stage {}'s index is not on disk", request.stage)
                    }
                };
                let _ = writeln!(printed, "      {note}");
            }
        }
    }
    if missing_indexes {
        let _ = writeln!(printed, "\n{}", index_download_advice());
    }
    Ok(printed)
}

/// The request that `session` names: a request's path, or a digest's
/// prefix, of a session found under `within`, or bazel-bin; a look's
/// `abort`, `<session>/<file>`, names its session's. A request's file
/// outside a pool's directory of requests, as one copied out of bazel-bin,
/// names no set of models, which is empty: it takes the models `given`.
fn request_of(
    session: &OsString,
    within: Option<&OsString>,
    given_models: bool,
) -> Result<Request, Failure> {
    let path = given(session);
    if path.is_file() {
        let directory = path.parent().unwrap_or(Path::new("."));
        let name = directory
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let digest = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_string();
        let (set, stage) = match find::requests_directory(name) {
            Some(found) => found,
            None if given_models => (String::new(), 0),
            None => {
                return Err(failed(format!(
                    "{} isn't in a pool's directory of requests, <set>_requests_<stage>, \
                     whose name would say its set of models: give the set's directory with \
                     --models",
                    path.display()
                )));
            }
        };
        let size = fs::metadata(&path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        return Ok(Request {
            digest,
            pool: directory.parent().unwrap_or(Path::new(".")).to_path_buf(),
            path,
            set,
            stage,
            size,
        });
    }
    let text = session.to_string_lossy();
    let prefix = text.split('/').next().unwrap_or_default();
    if prefix.is_empty()
        || prefix.len() > 64
        || !prefix
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return Err(Failure::Usage(format!(
            "{text:?} is neither a request's file nor the beginning of a session's digest, \
             lower-case hexadecimal digits"
        )));
    }
    let root = match within {
        Some(within) => given(within),
        None => bazel_bin()?,
    };
    let found = find::find(&root)
        .map_err(|error| failed(format!("can't read {}: {error}", root.display())))?;
    lookup(&found.requests, prefix)
        .cloned()
        .map_err(|error| match error {
            Lookup::Unknown => failed(format!(
                "no request under {} has a digest that begins with {prefix}.\n{}",
                root.display(),
                download_advice()
            )),
            Lookup::Ambiguous(candidates) => {
                let mut message = format!(
                    "{prefix} begins the digests of {} sessions; give more of it:\n",
                    candidates.len()
                );
                for candidate in candidates {
                    let _ = writeln!(
                        message,
                        "  {}  {} stage {}  {}",
                        candidate.digest,
                        candidate.set,
                        candidate.stage,
                        pool_name(&candidate.pool)
                    );
                }
                failed(message.trim_end().to_string())
            }
        })
}

/// Why a digest's prefix names no session.
#[derive(Debug, PartialEq, Eq)]
pub enum Lookup<'a> {
    Unknown,
    /// Each session whose digest begins with it, once of each digest and set.
    Ambiguous(Vec<&'a Request>),
}

/// The request whose digest begins with `prefix`: one session, though its
/// request be in several pools, which hold the same bytes of a digest; or
/// none, or several, each once of each digest and set.
pub fn lookup<'a>(requests: &'a [Request], prefix: &str) -> Result<&'a Request, Lookup<'a>> {
    let mut candidates: Vec<&Request> = Vec::new();
    for request in requests
        .iter()
        .filter(|request| request.digest.starts_with(prefix))
    {
        if !candidates
            .iter()
            .any(|other| other.digest == request.digest && other.set == request.set)
        {
            candidates.push(request);
        }
    }
    match candidates.as_slice() {
        [] => Err(Lookup::Unknown),
        [one] => Ok(one),
        _ => Err(Lookup::Ambiguous(candidates)),
    }
}

/// The directory of the set of models `set` of the program's PDK, resolved.
fn set_models(bundle: &Bundle, set: &str) -> Result<PathBuf, Failure> {
    let sets = bundle.sets();
    let Some((_, path)) = sets.iter().find(|(name, _)| *name == set) else {
        return Err(failed(format!(
            "the session simulates with the set of models {set:?}, which {} hasn't ({}): give \
             --models",
            bundle.simulator,
            sets.iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    };
    let found = runfile(path)?;
    Ok(fs::canonicalize(&found).unwrap_or(found))
}

/// Each model file that `deck` includes, by its path under the models'
/// directory, as the deck compiler writes it: the models' placeholder, `/`,
/// and the path, to its closing quote.
pub fn model_files(deck: &str) -> Vec<String> {
    let mut files: Vec<String> = deck
        .match_indices(MODELS)
        .filter_map(|(at, _)| {
            let rest = deck[at + MODELS.len()..].strip_prefix('/')?;
            let end = rest.find(['"', '\'', '\n', ' ']).unwrap_or(rest.len());
            Some(rest[..end].to_string())
        })
        .collect();
    files.sort();
    files.dedup();
    files
}

/// `deck` with its placeholders filled as the kernel fills them: the
/// models' with `models`, and the session's directory's with `.`, where
/// ngspice runs.
pub fn filled(deck: &str, models: &Path) -> String {
    deck.replace(MODELS, &models.to_string_lossy())
        .replace(SESSION_DIRECTORY, ".")
}

/// The `.spiceinit` of a request's lines.
pub fn spiceinit(lines: &[String]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// Writes `request`'s deck and `.spiceinit` into `directory`, its models
/// those of `models`, and says what it wrote.
fn deck(
    request: &Request,
    models: &Path,
    directory: &Path,
    force: bool,
) -> Result<String, Failure> {
    let bytes = fs::read(&request.path)
        .map_err(|error| failed(format!("{}: {error}", request.path.display())))?;
    let read = build_decode::decode::<SessionRequest>(&bytes).map_err(|error| {
        failed(format!(
            "{} isn't the ngspice simulator's request: {error}",
            request.path.display()
        ))
    })?;
    let missing: Vec<String> = model_files(&read.deck)
        .into_iter()
        .filter(|file| !models.join(file).is_file())
        .collect();
    if !models.is_dir() || !missing.is_empty() {
        return Err(failed(format!(
            "the deck includes models that {} doesn't hold: {}. Its session is another \
             PDK's; use that PDK's <simulator>_session_deck, or give --models",
            models.display(),
            if missing.is_empty() {
                "it isn't a directory".to_string()
            } else {
                missing.join(", ")
            }
        )));
    }
    fs::create_dir_all(directory)
        .map_err(|error| failed(format!("can't create {}: {error}", directory.display())))?;
    let occupied = fs::read_dir(directory)
        .map_err(|error| failed(format!("can't read {}: {error}", directory.display())))?
        .next()
        .is_some();
    if occupied && !force {
        return Err(failed(format!(
            "{} isn't empty: name another directory, or give --force to write {DECK} and \
             .spiceinit over what is there",
            directory.display()
        )));
    }
    fs::write(directory.join(DECK), filled(&read.deck, models))
        .map_err(|error| failed(format!("can't write {DECK}: {error}")))?;
    fs::write(directory.join(".spiceinit"), spiceinit(&read.spiceinit))
        .map_err(|error| failed(format!("can't write .spiceinit: {error}")))?;
    let of = if request.set.is_empty() {
        format!("the request {}", request.path.display())
    } else {
        format!(
            "session {} of pool {}, set {}, stage {}",
            request.digest,
            pool_name(&request.pool),
            request.set,
            request.stage
        )
    };
    let mut printed = format!(
        "{of}\nwrote {DECK} and .spiceinit into {}, with the models from {}\n",
        directory.display(),
        models.display()
    );
    let plots: Vec<String> = read
        .outputs
        .iter()
        .filter(|output| output.kind.as_known() == Some(Kind::PLOT))
        .map(|output| format!("{} ({})", output.name, output.role))
        .collect();
    if !plots.is_empty() {
        let _ = writeln!(printed, "its plots: {}", plots.join(", "));
    }
    Ok(printed)
}

/// Runs `directory`'s deck and says how it went.
fn run_deck(
    ngspice: &Ngspice,
    directory: &Path,
    timeout: Option<Duration>,
) -> Result<String, Failure> {
    let ran = run::run(ngspice, directory, timeout).map_err(|error| {
        failed(format!(
            "can't run ngspice in {}: {error}",
            directory.display()
        ))
    })?;
    let log = format!("{OUTPUT}/{LOG}");
    let mut printed = String::new();
    for line in ran.statements.iter() {
        let _ = writeln!(printed, "{line}");
    }
    for line in ran.errors.iter() {
        let _ = writeln!(printed, "ngspice: {line}");
    }
    match (ran.status, timeout) {
        (Some(status), _) => match status.code() {
            Some(code) => {
                let _ = writeln!(printed, "ngspice exited with status {code}; its log: {log}");
            }
            None => {
                let _ = writeln!(
                    printed,
                    "ngspice ended by a signal ({status}); its log: {log}"
                );
            }
        },
        (None, timeout) => {
            let _ = writeln!(
                printed,
                "ngspice ran past its deadline of {} s and was killed with every process \
                 that it started; its log: {log}",
                timeout.map_or(0.0, |timeout| timeout.as_secs_f64())
            );
        }
    }
    for file in &ran.converted {
        let cut = if file.points < file.declared {
            format!(" of the {} that its header declares", file.declared)
        } else {
            String::new()
        };
        let _ = writeln!(
            printed,
            "wrote {OUTPUT}/{} of {}: {:?}, {}{} vectors, {} points{cut}",
            file.arrow,
            file.raw,
            file.plot,
            if file.complex { "complex, " } else { "" },
            file.vectors,
            file.points
        );
    }
    for (raw, plots) in &ran.appended {
        let earlier = if *plots == 1 {
            "plot 0 is".to_string()
        } else {
            format!("plots 0 to {} are", plots - 1)
        };
        let _ = writeln!(
            printed,
            "{raw}: this run appended its plots; {earlier} an earlier run's, not converted"
        );
    }
    if !ran.untouched.is_empty() {
        let _ = writeln!(
            printed,
            "not converted, as this run didn't write them: {}",
            ran.untouched.join(", ")
        );
    }
    if ran.converted.is_empty() && ran.unconverted.is_empty() {
        let _ = writeln!(printed, "the run wrote no raw file");
    }
    if ran.unconverted.is_empty() {
        Ok(printed)
    } else {
        Err(Failure::Reported {
            printed,
            failure: ran
                .unconverted
                .iter()
                .map(|error| format!("not converted: {error}"))
                .collect::<Vec<_>>()
                .join("\n"),
        })
    }
}

#[cfg(test)]
mod tests;
