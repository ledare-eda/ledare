// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Searches a block's diagram for a better order of its tracks in every
//! declared variant at once (proposals/done/stick_blocks.md, step 6b;
//! docs/internal/layout.md, "Searching for a better track order"):
//!
//! 1. draws the diagram strictly in each variant;
//! 2. frees, in each variant, each channel of two tracks or more that stand
//!    there, then every track, at the build's limits or at `--limits`;
//! 3. writes each freed solve back as track edits, and proposes single
//!    edits of each list's neighbours besides (`--singles=none` leaves them
//!    out);
//! 4. draws each candidate, a text that `stick_frontend::edit` accepts in
//!    every variant, strictly in every variant, as one text serves them
//!    all, and judges it: better everywhere, a trade-off, no gain, or
//!    failing (`stick_search::choose`);
//! 5. combines the admitted candidates, confirms the combination in every
//!    variant, and prunes each edit whose removal makes no counted variant
//!    worse.
//!
//! `--limits=WORK,CONFLICTS,BUDGET` gives the freed draws alone the
//! lowering's limits (`stick_draw_report --limits`): a freed lowering may
//! need more than a strict one, but every strict draw, of the diagram, of a
//! candidate, of a combination and of the proposal, runs at the build's,
//! as a build draws the text, so that no proposal stands that only lowers
//! at raised limits. `--workers=N` sets the CP-SAT worker count for the
//! freed draws' branching solves (`stick_draw_report --workers`); when
//! omitted, every-track (`*`) frees use up to 4 workers within `--jobs`,
//! per-channel frees 1, and every strict draw always runs on 1 worker.
//!
//! The variants counted toward "better" are every variant, the compromise,
//! or those of `--for=<pdk>`, where every other must still pass. Without
//! `--for`, it is a heuristic over the candidates that it tries, not an
//! optimum across the variants. `--allow-loss=<percent>` admits a candidate
//! worse in a counted variant by at most that, where it gains in total.
//!
//! It writes into `--output` the proposal's text (`proposal.stk`), its
//! unified diff against the diagram (`proposal.diff`), its report in binary
//! (`report.binpb`, search_report.proto) and its table (`table.md`), and
//! keeps nothing else. `--output` is its own: it refuses one that holds the
//! diagram, or anything but an earlier search's outputs, which it replaces
//! whole. Every draw of the diagram is of the text that it read at the
//! start, in a file of its own. With `--apply`, it writes the proposal into
//! the diagram, the only way that it edits one, where every variant's
//! confirmation passed and the diagram is still the text that it read.
//!
//! ```text
//! stick_search --block=<block> --diagram=<block>.stk --draw=<stick_draw_report>
//!     --descriptors=<descriptor set> --message=<parameters message>
//!     --pdks=gf180mcuD,sky130A --pdk-descriptors=<pdk.proto's set>
//!     --variant=<name>:<pdk>:<parameters>:<circuit>:<images>:<pdk descriptor> ...
//!     --output=<directory> [--for=<pdk>] [--allow-loss=<percent>]
//!     [--singles=neighbours|none] [--apply] [--jobs=<count>]
//!     [--limits=<work>,<conflicts>,<budget>] [--workers=<count>]
//! ```
//!
//! The draws are subprocesses of the draw program, keeping total active
//! worker slots within `--jobs` (the machine's CPUs by default); no
//! decision reads time or their order of
//! completion. Exits 0 where it wrote its outputs, 1 where it wrote them but
//! a strict draw of the diagram fails or `--apply` is refused, and 2 where
//! its inputs don't read or anything fails before it wrote them all: only 0
//! and 1 say that `--output`'s report is this run's, as its runner reads
//! them. Nothing that it writes under `--output` follows a link: each
//! file in the work directory, the snapshot, the texts and the staged
//! outputs, is created exclusively (`write_new`), and each output is
//! written whole there and then renamed onto its name, which replaces a
//! link there rather than write through it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::{Arc, Condvar, Mutex};

use buffa::{EnumValue, Message, MessageField};
use stick_frontend::{
    DescriptorPool, Document, DynamicMessage, Edit, Facts, Pdk, PdkLayers, Schema, VariantFacts,
    edit, evaluate, read, resolve, switches,
};
use stick_search::channels::channels;
use stick_search::choose::{self, Counting, Results, Verdict};
use stick_search::diff::unified;
use stick_search::outcome::{lowering_cpu, passed_area, said};
use stick_search::report::{DrawReport, Limits};
use stick_search::search_report::{
    self as sr, Candidate as CandidateReport, FreedRun, Inexpressible, Proposal, SearchReport,
    VariantResult,
};
use stick_search::singles::images;
use stick_search::singles::singles;
use stick_search::writeback::{Inexpressible as InexpressiblePart, inexpressible, write_back};

/// What the report and the table say the search is.
const SEARCH_MODE: &str = "a heuristic over the candidates tried, each variant's freed solves \
                           written back and single edits, each judged in every variant, those \
                           admitted combined and pruned; not an optimum across the variants";

/// The default CP-SAT worker cap for every-track (`*`) freed draws when
/// `--workers` is left out, bounded further by `--jobs`.
const DEFAULT_WIDE_WORKERS: usize = 4;

/// A variant: its name, its PDK, and its files as `stick_check` takes them.
struct Variant {
    name: String,
    pdk: String,
    files: [String; 4],
}

impl Variant {
    fn label(&self) -> String {
        format!("{} on {}", self.name, self.pdk)
    }
}

struct Args {
    block: String,
    diagram: PathBuf,
    draw: PathBuf,
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: String,
    variants: Vec<Variant>,
    output: PathBuf,
    jobs: usize,
    counted_pdk: Option<String>,
    allow_loss: Option<f64>,
    singles: bool,
    apply: bool,
    /// The freed draws' limits (`--limits`), the build's where `None`.
    limits: Option<Limits>,
    /// The freed draws' explicit CP-SAT worker count (`--workers`), or
    /// `None` to use up to `DEFAULT_WIDE_WORKERS` (within `jobs`) on
    /// every-track frees and 1 on per-channel frees.
    workers: Option<i32>,
}

/// The limits that `--limits` gives, `WORK,CONFLICTS,BUDGET`, each read as
/// the lowering's program reads its flag (lower.rs's `units` and
/// `conflicts`), so that the search refuses no value that `lower` takes and
/// takes none that it refuses: a work limit and a budget each a positive,
/// finite double as Rust reads a decimal (`1e2`, `+0.5`), and a conflict
/// limit a whole number from 1 to 2^63 - 1 as Rust reads an `i64` (`+5`);
/// else why not.
fn limits(given: &str) -> Result<Limits, String> {
    let refused = |why: String| format!("--limits={given}: {why}");
    let parts: Vec<&str> = given.split(',').collect();
    let [work, conflicts, budget] = parts[..] else {
        return Err(refused("not WORK,CONFLICTS,BUDGET, three numbers".into()));
    };
    let positive = |name: &str, value: &str| {
        value
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)
            .ok_or_else(|| {
                refused(format!(
                    "its {name}, {value}, is not a positive, finite number"
                ))
            })
    };
    let work = positive("work", work)?;
    let budget = positive("budget", budget)?;
    let conflicts = conflicts
        .parse::<i64>()
        .ok()
        .filter(|c| *c > 0)
        .ok_or_else(|| {
            refused(format!(
                "its conflicts, {conflicts}, are not a whole number from 1 to {}",
                i64::MAX
            ))
        })?;
    Ok(Limits {
        work,
        conflicts,
        budget,
        ..Default::default()
    })
}

/// `limits` as `stick_draw_report --limits` takes them, each number the
/// shortest decimal that reads back as it.
fn limits_flag(limits: &Limits) -> String {
    format!(
        "--limits={},{},{}",
        limits.work, limits.conflicts, limits.budget
    )
}

/// The CP-SAT worker count that `--workers` gives: a whole number from 1 to
/// 2^31 - 1, matching `lower`'s `--workers`.
fn workers(given: &str) -> Result<i32, String> {
    given.parse::<i32>().ok().filter(|w| *w > 0).ok_or_else(|| {
        format!(
            "--workers={given}: not a whole number from 1 to {}",
            i32::MAX
        )
    })
}

/// The CP-SAT workers to give a freed draw of `free`.
fn freed_workers(args: &Args, free: &str) -> i32 {
    if let Some(w) = args.workers {
        return w;
    }
    if free == "*" {
        return args.jobs.clamp(1, DEFAULT_WIDE_WORKERS) as i32;
    }
    1
}

/// `limits` in words, or the build's where `None`, with the freed workers
/// setting where more than 1 worker is used.
fn limits_said(limits: Option<&Limits>, workers: Option<i32>, default_wide: i32) -> String {
    let base = match limits {
        Some(l) => format!(
            "`--limits`, a work limit of {} of CP-SAT's units and a conflict limit of {} a \
             solve, and a budget of {} units a metric",
            l.work, l.conflicts, l.budget
        ),
        None => "the build's limits".to_string(),
    };
    match workers {
        Some(w) if w > 1 => format!("{base}, with `--workers={w}`"),
        None if default_wide > 1 => {
            format!("{base}, with {default_wide} workers on every-track solves")
        }
        _ => base,
    }
}

fn args() -> Result<Args, String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut variants = Vec::new();
    let mut apply = false;
    for arg in std::env::args().skip(1) {
        if arg == "--apply" {
            apply = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == "--variant" {
            let parts: Vec<String> = value.split(':').map(String::from).collect();
            let Ok([name, pdk, a, b, c, d]) = <[String; 6]>::try_from(parts) else {
                return Err(format!(
                    "{arg}: not --variant=name:pdk:parameters:circuit:images:pdk_descriptor"
                ));
            };
            variants.push(Variant {
                name,
                pdk,
                files: [a, b, c, d],
            });
        } else {
            flags.insert(flag.to_string(), value.to_string());
        }
    }
    let mut take = |flag: &str| {
        flags
            .remove(flag)
            .ok_or_else(|| format!("{flag} is required"))
    };
    let found = Args {
        block: take("--block")?,
        diagram: take("--diagram")?.into(),
        draw: take("--draw")?.into(),
        descriptors: take("--descriptors")?,
        message: take("--message")?,
        pdks: take("--pdks")?.split(',').map(Pdk::new).collect(),
        pdk_descriptors: take("--pdk-descriptors")?,
        output: take("--output")?.into(),
        variants,
        jobs: match flags.remove("--jobs") {
            Some(jobs) => jobs
                .parse::<usize>()
                .ok()
                .filter(|j| *j > 0)
                .ok_or_else(|| format!("--jobs={jobs}: not a positive count"))?,
            None => std::thread::available_parallelism().map_or(1, |n| n.get()),
        },
        counted_pdk: flags.remove("--for"),
        allow_loss: match flags.remove("--allow-loss") {
            Some(p) => Some(
                p.parse::<f64>()
                    .ok()
                    .filter(|p| p.is_finite() && *p >= 0.0)
                    .ok_or_else(|| format!("--allow-loss={p}: not a percentage"))?,
            ),
            None => None,
        },
        singles: match flags.remove("--singles").as_deref() {
            None | Some("neighbours") => true,
            Some("none") => false,
            Some(other) => return Err(format!("--singles={other}: neighbours or none")),
        },
        apply,
        limits: flags.remove("--limits").map(|l| limits(&l)).transpose()?,
        workers: flags.remove("--workers").map(|w| workers(&w)).transpose()?,
    };
    if let Some(flag) = flags.keys().next() {
        return Err(format!("{flag}: no flag that it takes"));
    }
    if found.variants.is_empty() {
        return Err("--variant is required".into());
    }
    if let Some(pdk) = &found.counted_pdk
        && !found.variants.iter().any(|v| v.pdk == *pdk)
    {
        return Err(format!("--for={pdk}: no variant given is on it"));
    }
    if let Some(w) = found.workers
        && w as usize > found.jobs
    {
        return Err(format!(
            "--workers={w} exceeds --jobs={}: raise --jobs or lower --workers",
            found.jobs
        ));
    }
    Ok(found)
}

fn read_file(path: impl AsRef<Path>) -> Result<Vec<u8>, String> {
    std::fs::read(path.as_ref()).map_err(|e| format!("{}: {e}", path.as_ref().display()))
}

/// The output `name` of the search's, one of `OUTPUTS`, written whole in the
/// work directory `work` and then renamed onto its name in `output`: a
/// rename replaces whatever stands under the name, a link among them,
/// never writing through it, as a write would.
fn publish(
    work: &Path,
    output: &Path,
    name: &str,
    contents: impl AsRef<[u8]>,
) -> Result<(), String> {
    let place = OUTPUTS
        .iter()
        .position(|o| *o == name)
        .expect("one of the search's outputs");
    let staged = work.join(WorkFile::Staged(place).name());
    write_new(&staged, contents)?;
    let target = output.join(name);
    std::fs::rename(&staged, &target).map_err(|e| format!("{}: {e}", target.display()))
}

/// `contents` written as a new file at `path`, a name of the search's own
/// under `--output`, which follows no link: the file is created exclusively
/// (`create_new`, which fails on any name that exists, a dangling link's
/// among them), and a name that exists, which no search writes twice, is
/// removed first, a link itself and never its target, so that nothing that
/// another made there is written through.
fn write_new(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), String> {
    use std::io::Write as _;
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    let create = || {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
    };
    let mut file = match create() {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            std::fs::remove_file(path).map_err(failed)?;
            create().map_err(failed)?
        }
        found => found.map_err(failed)?,
    };
    file.write_all(contents.as_ref()).map_err(failed)
}

/// `contents` written at `path`, through whatever stands there: only the
/// diagram, which `--apply` writes, and nothing under `--output`.
fn write_file(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> Result<(), String> {
    std::fs::write(path.as_ref(), contents).map_err(|e| format!("{}: {e}", path.as_ref().display()))
}

/// The files that a search writes into its output, the runner's text of
/// the report (`report.txtpb`) among them, as it writes the search's report
/// as text there; and its work directory, `.work`, which it removes when it
/// ends, but where it stops short.
const OUTPUTS: &[&str] = &[
    "proposal.stk",
    "proposal.diff",
    "report.binpb",
    "report.txtpb",
    "table.md",
];
const WORK: &str = ".work";

/// A batch of strict draws of edited texts, each text in every variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Batch {
    /// The candidates.
    Candidate,
    /// A round of the combination or the pruning, by its count.
    Round(usize),
    /// The proposal.
    Proposal,
}

/// A file that the search writes in its work directory, which names it
/// for the writer and recognizes it for the cleanup alike, so that the two
/// can't drift apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkFile {
    /// The diagram's copy, `diagram.stk`.
    Diagram,
    /// A variant's strict draw's report, `strict_<v>.binpb`.
    Strict(usize),
    /// A freed draw's report, `freed_<k>.binpb`.
    Freed(usize),
    /// A batch's text, `<batch>_<k>.stk`.
    Text(Batch, usize),
    /// Its draw's report in a variant, `<batch>_<k>_<v>.binpb`.
    Drawn(Batch, usize, usize),
    /// An output, by its place in `OUTPUTS`, written whole before it is
    /// renamed onto its name, `output_<i>.staged`.
    Staged(usize),
}

impl WorkFile {
    fn batch(batch: Batch) -> String {
        match batch {
            Batch::Candidate => "candidate".to_string(),
            Batch::Round(n) => format!("round{n}"),
            Batch::Proposal => "proposal".to_string(),
        }
    }

    /// Its file's name.
    fn name(self) -> String {
        match self {
            WorkFile::Diagram => "diagram.stk".to_string(),
            WorkFile::Strict(v) => format!("strict_{v}.binpb"),
            WorkFile::Freed(k) => format!("freed_{k}.binpb"),
            WorkFile::Text(batch, k) => format!("{}_{k}.stk", Self::batch(batch)),
            WorkFile::Drawn(batch, k, v) => format!("{}_{k}_{v}.binpb", Self::batch(batch)),
            WorkFile::Staged(i) => format!("output_{i}.staged"),
        }
    }

    /// The file that `name` names, where it is one that [`WorkFile::name`]
    /// gives, exactly: read back and named again, it is the same name.
    fn of(name: &str) -> Option<WorkFile> {
        let (stem, kind) = name.rsplit_once('.')?;
        let parts: Vec<&str> = stem.split('_').collect();
        let number = |s: &str| s.parse::<usize>().ok();
        let batch = |s: &str| match s {
            "candidate" => Some(Batch::Candidate),
            "proposal" => Some(Batch::Proposal),
            _ => s.strip_prefix("round").and_then(number).map(Batch::Round),
        };
        let found = match (kind, &parts[..]) {
            ("stk", ["diagram"]) => WorkFile::Diagram,
            ("binpb", ["strict", v]) => WorkFile::Strict(number(v)?),
            ("binpb", ["freed", k]) => WorkFile::Freed(number(k)?),
            ("stk", [b, k]) => WorkFile::Text(batch(b)?, number(k)?),
            ("binpb", [b, k, v]) => WorkFile::Drawn(batch(b)?, number(k)?, number(v)?),
            ("staged", ["output", i]) => WorkFile::Staged(number(i)?),
            _ => return None,
        };
        (found.name() == name).then_some(found)
    }
}

/// Makes `output` the search's own, before anything is written there: it
/// refuses a `diagram` within it, which its outputs or its work could
/// overwrite, and an `output` that holds anything that the search can't be
/// shown to have written, leaving all of it in place; else it removes an
/// earlier search's outputs, so that no stale proposal stays beside a new
/// report. Its own are regular files of the names that it writes, and a
/// work directory of regular files of the names that it writes there
/// (`WorkFile`); a
/// directory or a symlink under such a name is no file of its. Every entry
/// is judged before any is removed, by its own metadata, never a link's
/// target. Paths are compared canonicalized.
fn prepare_output(output: &Path, diagram: &Path) -> Result<(), String> {
    let canonical = |path: &Path| {
        path.canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))
    };
    let diagram = canonical(diagram)?;
    if !output.exists() {
        return std::fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()));
    }
    let within = canonical(output)?;
    if diagram.starts_with(&within) {
        return Err(format!(
            "--diagram={} is within --output={}, whose files the search replaces: give it an \
             --output elsewhere",
            diagram.display(),
            within.display()
        ));
    }
    let refuse = |what: String| {
        Err(format!(
            "--output={} holds {what}, which no search writes: give an empty directory, or an \
             earlier search's",
            output.display()
        ))
    };
    let entries = |directory: &Path| -> Result<Vec<(String, PathBuf, std::fs::FileType)>, String> {
        let mut found = Vec::new();
        for entry in
            std::fs::read_dir(directory).map_err(|e| format!("{}: {e}", directory.display()))?
        {
            let entry = entry.map_err(|e| format!("{}: {e}", directory.display()))?;
            let path = entry.path();
            let kind = std::fs::symlink_metadata(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .file_type();
            found.push((entry.file_name().to_string_lossy().into_owned(), path, kind));
        }
        Ok(found)
    };
    let mut files: Vec<PathBuf> = Vec::new();
    let mut work: Option<PathBuf> = None;
    for (name, path, kind) in entries(output)? {
        if OUTPUTS.contains(&name.as_str()) && kind.is_file() {
            files.push(path);
        } else if name == WORK && kind.is_dir() {
            for (inner, inner_path, inner_kind) in entries(&path)? {
                if !(WorkFile::of(&inner).is_some() && inner_kind.is_file()) {
                    return refuse(format!("{WORK}/{inner}"));
                }
                files.push(inner_path);
            }
            work = Some(path);
        } else {
            let what = if kind.is_symlink() {
                format!("{name}, a symbolic link")
            } else if kind.is_dir() {
                format!("{name}, a directory")
            } else {
                name
            };
            return refuse(what);
        }
    }
    for path in files {
        std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if let Some(work) = work {
        std::fs::remove_dir(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    }
    Ok(())
}

/// A draw that the search asks for: of the variant at `variant`, of the
/// diagram at `diagram`, its report written to `output`, the tracks that
/// `free` names freed, and `workers` CP-SAT workers for branching solves.
/// A freed draw alone is given `--limits` or `--workers`; a strict one,
/// `free` `None`, runs at the build's limits on 1 worker.
struct Draw {
    variant: usize,
    diagram: PathBuf,
    output: PathBuf,
    free: Option<String>,
    workers: i32,
}

/// Each of `draws` drawn by the draw program, keeping total active worker
/// slots within `args.jobs` and starting wider draws first: each one's
/// report, or why it gave none, in the order of `draws`.
fn draw_all(args: &Args, draws: Vec<Draw>) -> Vec<Result<DrawReport, String>> {
    let count = draws.len();
    if count == 0 {
        return Vec::new();
    }
    let budget = args.jobs;
    assert!(budget >= 1, "--jobs must be positive");
    let mut indexed: Vec<(usize, usize, Draw)> = draws
        .into_iter()
        .enumerate()
        .map(|(i, draw)| {
            let slots = usize::try_from(draw.workers).expect("positive worker count");
            assert!(
                (1..=budget).contains(&slots),
                "draw workers ({slots}) must fit within --jobs ({budget})"
            );
            (i, slots, draw)
        })
        .collect();
    indexed.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    struct Pool {
        free: usize,
        aborted: bool,
        pending: VecDeque<(usize, usize, Draw)>,
    }

    struct SlotGuard<'a> {
        pool: &'a (Mutex<Pool>, Condvar),
        slots: usize,
    }

    impl Drop for SlotGuard<'_> {
        fn drop(&mut self) {
            let (lock, cvar) = self.pool;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.free += self.slots;
            if std::thread::panicking() {
                state.aborted = true;
            }
            cvar.notify_all();
        }
    }

    let pool = Arc::new((
        Mutex::new(Pool {
            free: budget,
            aborted: false,
            pending: indexed.into(),
        }),
        Condvar::new(),
    ));
    let found = Arc::new(Mutex::new(BTreeMap::new()));
    std::thread::scope(|scope| {
        for _ in 0..budget.min(count) {
            let (pool, found) = (Arc::clone(&pool), Arc::clone(&found));
            scope.spawn(move || {
                loop {
                    let (i, slots, draw) = {
                        let (lock, cvar) = &*pool;
                        let mut state = lock.lock().expect("the pool");
                        loop {
                            if state.aborted || state.pending.is_empty() {
                                return;
                            }
                            if let Some(pos) = state
                                .pending
                                .iter()
                                .position(|(_, need, _)| *need <= state.free)
                            {
                                let item = state.pending.remove(pos).expect("a pending draw");
                                state.free -= item.1;
                                if state.pending.is_empty() {
                                    cvar.notify_all();
                                }
                                break item;
                            }
                            state = cvar.wait(state).expect("the pool");
                        }
                    };
                    let _guard = SlotGuard { pool: &pool, slots };
                    let one = draw_one(args, &draw);
                    found.lock().expect("the results").insert(i, one);
                }
            });
        }
    });
    let mut found = std::mem::take(&mut *found.lock().expect("the results"));
    (0..count)
        .map(|i| found.remove(&i).expect("a result of each draw"))
        .collect()
}

fn draw_one(args: &Args, draw: &Draw) -> Result<DrawReport, String> {
    let variant = &args.variants[draw.variant];
    let mut command = Command::new(&args.draw);
    command
        .arg(format!("--block={}", args.block))
        .arg(format!("--variant={}", variant.name))
        .arg(format!("--pdk={}", variant.pdk))
        .arg(format!("--diagram={}", draw.diagram.display()))
        .arg(format!("--output={}", draw.output.display()));
    if let Some(free) = &draw.free {
        command.arg(format!("--free={free}"));
        if let Some(limits) = &args.limits {
            command.arg(limits_flag(limits));
        }
        if draw.workers > 1 {
            command.arg(format!("--workers={}", draw.workers));
        }
    }
    let ran = command
        .output()
        .map_err(|e| format!("{}: {e}", args.draw.display()))?;
    if !ran.status.success() {
        return Err(format!(
            "the draw program failed: {}",
            String::from_utf8_lossy(&ran.stderr)
        ));
    }
    build_decode::decode::<DrawReport>(&read_file(&draw.output)?)
        .map_err(|e| format!("{}: {e}", draw.output.display()))
}

/// A variant's result of a draw, against its strict area `base`; `raised`
/// where it was a freed draw given `--limits`.
fn result_of(
    label: &str,
    drawn: &Result<DrawReport, String>,
    base: Option<i64>,
    raised: bool,
) -> VariantResult {
    let mut found = VariantResult {
        variant: label.to_string(),
        ..Default::default()
    };
    match drawn {
        Ok(report) => {
            found.said = said(report, raised);
            found.lowering_cpu = lowering_cpu(report);
            found.limits = report.limits.clone();
            if let Some(area) = passed_area(report) {
                found.passed = true;
                found.area = area;
                if let Some(cell) = report.cell.as_option() {
                    found.width = cell.width;
                    found.height = cell.height;
                }
                if let Some(base) = base {
                    found.change = Some((area - base) as f64 / base as f64 * 100.0);
                }
            }
        }
        Err(error) => found.said = error.clone(),
    }
    found
}

/// A candidate as the search gathers it: its sources, its edits, and the
/// parts of its freed solves that they can't express, each with its
/// variant.
struct Gathered {
    sources: Vec<String>,
    edits: Vec<Edit>,
    inexpressible: Vec<(usize, InexpressiblePart)>,
}

/// The search's context: its arguments, its diagram, each variant's facts,
/// and where it draws.
struct Search<'a> {
    args: &'a Args,
    text: String,
    /// The text that it read, in a file of its own, which every draw of
    /// the diagram reads.
    snapshot: PathBuf,
    document: Document,
    variants: Vec<VariantFacts<'a>>,
    work: PathBuf,
    labels: Vec<String>,
}

impl Search<'_> {
    /// The text of `edits` made on the diagram, checked in every variant;
    /// or why `edit` refuses them.
    fn edited(&self, edits: &[Edit]) -> Result<String, String> {
        edit(&self.text, &self.document, edits, &self.variants)
            .map(|(text, _)| text)
            .map_err(|refusal| {
                refusal.diagnostics.first().map_or_else(String::new, |d| {
                    if d.variants.is_empty() {
                        d.message.clone()
                    } else {
                        format!("{} (in {})", d.message, d.variants.join(", "))
                    }
                })
            })
    }

    /// Each of `texts` drawn strictly in every variant, its reports by
    /// variant, `batch` naming their files.
    fn confirm(
        &self,
        batch: Batch,
        texts: &[String],
    ) -> Result<Vec<Vec<Result<DrawReport, String>>>, String> {
        let mut draws = Vec::new();
        for (k, text) in texts.iter().enumerate() {
            let path = self.work.join(WorkFile::Text(batch, k).name());
            write_new(&path, text)?;
            for v in 0..self.variants.len() {
                draws.push(Draw {
                    variant: v,
                    diagram: path.clone(),
                    output: self.work.join(WorkFile::Drawn(batch, k, v).name()),
                    free: None,
                    workers: 1,
                });
            }
        }
        let mut drawn = draw_all(self.args, draws).into_iter();
        Ok(texts
            .iter()
            .map(|_| {
                (0..self.variants.len())
                    .map(|_| drawn.next().expect("a draw"))
                    .collect()
            })
            .collect())
    }

    /// The results, by variant, of draws in every variant.
    fn results(&self, drawn: &[Result<DrawReport, String>]) -> Results {
        self.labels
            .iter()
            .zip(drawn)
            .map(|(label, d)| (label.clone(), d.as_ref().ok().and_then(passed_area)))
            .collect()
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("stick_search: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args = args()?;
    // Before anything is written: the output is the search's alone.
    prepare_output(&args.output, &args.diagram)?;
    let pool = Arc::new(
        DescriptorPool::decode_with_options(
            &read_file(&args.descriptors)?,
            &build_decode::options(),
        )
        .map_err(|e| format!("{}: {e}", args.descriptors))?,
    );
    let pdk_pool = Arc::new(
        DescriptorPool::decode_with_options(
            &read_file(&args.pdk_descriptors)?,
            &build_decode::options(),
        )
        .map_err(|e| format!("{}: {e}", args.pdk_descriptors))?,
    );
    let text = String::from_utf8(read_file(&args.diagram)?)
        .map_err(|e| format!("{}: {e}", args.diagram.display()))?;
    let schema = Schema::new(&pool, &args.message, &args.pdks).map_err(|d| {
        d.iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let name = format!("{}.stk", args.block);
    let document = read(&text, &schema).map_err(|diagnostics| {
        diagnostics
            .iter()
            .map(|d| d.render(&name, &text))
            .collect::<String>()
    })?;
    let mut loaded = Vec::new();
    for variant in &args.variants {
        let [parameters, circuit, images, descriptor] = &variant.files;
        let mut values = DynamicMessage::new_by_name(pool.clone(), &args.message)
            .ok_or_else(|| format!("the descriptor set has no {}", args.message))?;
        values
            .merge_with_options(&read_file(parameters)?, &build_decode::options())
            .map_err(|e| format!("{parameters}: {e}"))?;
        let layers = PdkLayers::decode(&pdk_pool, &read_file(descriptor)?)
            .map_err(|e| format!("{descriptor}: {e}"))?;
        let facts = Facts::decode(&read_file(circuit)?, &read_file(images)?, layers)
            .map_err(|e| format!("{circuit}: {e}"))?;
        loaded.push((values, facts));
    }
    let labels: Vec<String> = args.variants.iter().map(Variant::label).collect();
    let variants: Vec<VariantFacts> = args
        .variants
        .iter()
        .zip(&loaded)
        .map(|(v, (values, facts))| VariantFacts {
            name: v.label(),
            parameters: values,
            pdk: Pdk::new(&v.pdk),
            facts,
        })
        .collect();
    let work = args.output.join(WORK);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    // Every draw of the diagram is of the text read now, whatever becomes of
    // its file meanwhile.
    let snapshot = work.join(WorkFile::Diagram.name());
    write_new(&snapshot, &text)?;
    let search = Search {
        args: &args,
        text,
        snapshot,
        document,
        variants,
        work: work.clone(),
        labels,
    };
    let found = search_all(&search);
    // Nothing but the outputs is kept.
    let _ = std::fs::remove_dir_all(&work);
    found
}

fn search_all(s: &Search) -> Result<bool, String> {
    let args = s.args;
    let counting = Counting {
        counted: args
            .variants
            .iter()
            .filter(|v| args.counted_pdk.as_ref().is_none_or(|p| *p == v.pdk))
            .map(Variant::label)
            .collect(),
        allow_loss: args.allow_loss,
    };
    let mut report = SearchReport {
        block: args.block.clone(),
        variants: s.labels.clone(),
        counted_pdk: args.counted_pdk.clone().unwrap_or_default(),
        allow_loss: args.allow_loss,
        freed_limits: args
            .limits
            .clone()
            .map_or_else(MessageField::none, MessageField::some),
        freed_workers: args.workers,
        heuristic: match &args.counted_pdk {
            Some(pdk) => format!(
                "for {pdk}: only its variants count toward better, and every other must pass; \
                 {SEARCH_MODE}"
            ),
            None => format!("the compromise over every variant: {SEARCH_MODE}"),
        },
        ..Default::default()
    };

    // 1. The diagram, strictly.
    let strict = draw_all(
        args,
        (0..args.variants.len())
            .map(|v| Draw {
                variant: v,
                diagram: s.snapshot.clone(),
                output: s.work.join(WorkFile::Strict(v).name()),
                free: None,
                workers: 1,
            })
            .collect(),
    );
    report.strict = s
        .labels
        .iter()
        .zip(&strict)
        .map(|(label, d)| result_of(label, d, None, false))
        .collect();
    if let Some(Ok(first)) = strict.first() {
        report.diagram_sha256 = first.diagram_sha256.clone();
    }
    let base = s.results(&strict);
    if base.values().any(Option::is_none) {
        // No candidate is judged against a draw that fails: the search stops.
        write_outputs(s, &report, &counting, None)?;
        return Ok(false);
    }
    let strict: Vec<DrawReport> = strict.into_iter().map(|d| d.expect("passed")).collect();

    // 2. Each variant's frees: each channel of two tracks or more that stand
    // there, then every track.
    let mut frees: Vec<(usize, String, String, Vec<String>)> = Vec::new();
    for (v, drawn) in strict.iter().enumerate() {
        let standing: BTreeSet<String> = drawn
            .frames
            .iter()
            .flat_map(|f| &f.tracks)
            .map(|t| t.label.clone())
            .collect();
        for channel in channels(&s.document) {
            let tracks: Vec<&String> = channel.tracks().filter(|t| standing.contains(*t)).collect();
            if tracks.len() > 1 {
                let joined: Vec<&str> = tracks.iter().map(|t| t.as_str()).collect();
                frees.push((
                    v,
                    format!("the channel {}", channel.name),
                    joined.join(","),
                    channel.tracks().cloned().collect(),
                ));
            }
        }
        if standing.len() > 1 {
            frees.push((v, "every track".into(), "*".into(), Vec::new()));
        }
    }
    let freed = draw_all(
        args,
        frees
            .iter()
            .enumerate()
            .map(|(k, (v, _, free, _))| Draw {
                variant: *v,
                diagram: s.snapshot.clone(),
                output: s.work.join(WorkFile::Freed(k).name()),
                free: Some(free.clone()),
                workers: freed_workers(args, free),
            })
            .collect(),
    );

    // 3. The candidates: the freed solves written back, then the singles.
    let mut gathered: Vec<Gathered> = Vec::new();
    let mut by_words: BTreeMap<Vec<String>, usize> = BTreeMap::new();
    let mut freed_area: BTreeMap<(usize, usize), i64> = BTreeMap::new();
    // Of each freed run whose solve edits can't wholly express: its place in
    // `report.freed`, its candidate's where it wrote back as one, its
    // variant and its area.
    let mut left_behind: Vec<(usize, Option<usize>, usize, i64)> = Vec::new();
    for ((v, what, free, scope), drawn) in frees.iter().zip(&freed) {
        let label = &s.labels[*v];
        report.freed.push(FreedRun {
            variant: label.clone(),
            what: what.clone(),
            result: MessageField::some(result_of(label, drawn, base[label], args.limits.is_some())),
            ..Default::default()
        });
        let Ok(drawn) = drawn else { continue };
        let Some(area) = passed_area(drawn) else {
            continue;
        };
        let frees_it = |t: &str| free == "*" || scope.iter().any(|x| x == t);
        // What edits can't express, whether or not the solve writes back.
        let parts = inexpressible(&s.document, drawn, frees_it);
        let run = report.freed.len() - 1;
        for part in &parts {
            report.freed[run].inexpressible.push(Inexpressible {
                variant: label.clone(),
                channel: part.channel.clone(),
                track: part.track.clone(),
                list: part.list.clone(),
                beyond: part.beyond.clone(),
                ..Default::default()
            });
        }
        let edits = write_back(&s.document, drawn, frees_it);
        if edits.is_empty() {
            if !parts.is_empty() {
                left_behind.push((run, None, *v, area));
            }
            continue;
        }
        let words: Vec<String> = edits.iter().map(ToString::to_string).collect();
        let index = *by_words.entry(words).or_insert_with(|| {
            gathered.push(Gathered {
                sources: Vec::new(),
                edits,
                inexpressible: Vec::new(),
            });
            gathered.len() - 1
        });
        gathered[index]
            .sources
            .push(format!("{what} freed in {label}"));
        freed_area.insert((index, *v), area);
        if !parts.is_empty() {
            left_behind.push((run, Some(index), *v, area));
        }
        for part in parts {
            gathered[index].inexpressible.push((*v, part));
        }
    }
    // The write-backs checked in every variant now: a single edit repeats
    // none that one that `edit` accepts proposes, but a refused one proposes
    // nothing, so its edits are still tried alone, as where its solve met a
    // limit and wrote nothing back.
    let mut checked: Vec<Result<String, String>> =
        gathered.iter().map(|g| s.edited(&g.edits)).collect();
    let proposed: BTreeSet<String> = gathered
        .iter()
        .zip(&checked)
        .filter(|(_, check)| check.is_ok())
        .flat_map(|(g, _)| g.edits.iter().map(ToString::to_string))
        .collect();
    if args.singles {
        // Each track's image under the statements that turn a frame top to
        // bottom, in the variants as `resolve` judges them, which a single
        // edit is made with.
        let resolved: Vec<_> = s
            .variants
            .iter()
            .filter_map(|v| {
                let values = evaluate(&s.document, v.parameters, v.pdk.clone()).ok()?;
                let switches = switches(&s.document, v.parameters, v.pdk.clone());
                resolve(&s.document, &switches, &values, v.facts).ok()
            })
            .collect();
        let images = images(&resolved);
        for (v, drawn) in strict.iter().enumerate() {
            if !counting.counted.contains(&s.labels[v]) {
                continue;
            }
            for sequence in singles(&s.document, drawn, &images) {
                let words: Vec<String> = sequence.iter().map(ToString::to_string).collect();
                if proposed.contains(&words[0]) || by_words.contains_key(&words) {
                    continue;
                }
                by_words.insert(words, gathered.len());
                gathered.push(Gathered {
                    sources: vec!["a single edit".into()],
                    edits: sequence,
                    inexpressible: Vec::new(),
                });
            }
        }
    }

    // 4. Each candidate checked in every variant, and drawn strictly there.
    let singles_checked: Vec<Result<String, String>> = gathered[checked.len()..]
        .iter()
        .map(|g| s.edited(&g.edits))
        .collect();
    checked.extend(singles_checked);
    let texts: Vec<String> = checked
        .iter()
        .filter_map(|c| c.as_ref().ok().cloned())
        .collect();
    let mut confirmed = s.confirm(Batch::Candidate, &texts)?.into_iter();
    let mut admitted: Vec<(Vec<Edit>, Results)> = Vec::new();
    let mut admitted_from: Vec<usize> = Vec::new();
    let mut confirmed_results: BTreeMap<usize, Results> = BTreeMap::new();
    for (i, (g, check)) in gathered.iter().zip(&checked).enumerate() {
        let mut candidate = CandidateReport {
            sources: g.sources.clone(),
            edits: g.edits.iter().map(ToString::to_string).collect(),
            ..Default::default()
        };
        match check {
            Err(why) => {
                candidate.verdict = EnumValue::from(sr::Verdict::EDITS_REFUSED);
                candidate.why = why.clone();
            }
            Ok(_) => {
                let drawn = confirmed.next().expect("a confirmation of each candidate");
                candidate.results = s
                    .labels
                    .iter()
                    .zip(&drawn)
                    .map(|(label, d)| result_of(label, d, base[label], false))
                    .collect();
                let results = s.results(&drawn);
                confirmed_results.insert(i, results.clone());
                let verdict = choose::judge(&base, &results, &counting);
                candidate.verdict = EnumValue::from(match &verdict {
                    Verdict::Better => sr::Verdict::BETTER_EVERYWHERE,
                    Verdict::TradeOff => sr::Verdict::TRADE_OFF,
                    Verdict::AdmittedLoss => sr::Verdict::ADMITTED_LOSS,
                    Verdict::NoGain => sr::Verdict::NO_GAIN,
                    Verdict::Fails(variant) => {
                        candidate.why = format!("it fails in {variant}");
                        sr::Verdict::FAILS
                    }
                });
                for (v, part) in &g.inexpressible {
                    let label = &s.labels[*v];
                    let left = match (
                        results.get(label).copied().flatten(),
                        freed_area.get(&(i, *v)),
                    ) {
                        (Some(strict), Some(freed)) => Some(strict - freed),
                        _ => None,
                    };
                    candidate.inexpressible.push(Inexpressible {
                        variant: label.clone(),
                        channel: part.channel.clone(),
                        track: part.track.clone(),
                        list: part.list.clone(),
                        beyond: part.beyond.clone(),
                        area_left: left,
                        ..Default::default()
                    });
                }
                if verdict.admitted() {
                    admitted.push((g.edits.clone(), results));
                    admitted_from.push(i);
                }
            }
        }
        report.candidates.push(candidate);
    }
    // What each freed solve leaves behind that edits can't express: the
    // strict draw's area of what it wrote back, or the diagram's where it
    // wrote back nothing, less its own.
    for (run, candidate, v, area) in left_behind {
        let label = &s.labels[v];
        let strict = match candidate {
            Some(i) => confirmed_results
                .get(&i)
                .and_then(|r| r.get(label).copied().flatten()),
            None => base[label],
        };
        for part in &mut report.freed[run].inexpressible {
            part.area_left = strict.map(|strict| strict - area);
        }
    }

    // 5. The admitted candidates combined, confirmed and pruned.
    let mut round = 0;
    let mut confirm = |sequences: &[Vec<Edit>]| -> Vec<Option<Results>> {
        round += 1;
        let checked: Vec<Option<String>> = sequences.iter().map(|e| s.edited(e).ok()).collect();
        let texts: Vec<String> = checked.iter().flatten().cloned().collect();
        let Ok(drawn) = s.confirm(Batch::Round(round), &texts) else {
            return sequences.iter().map(|_| None).collect();
        };
        let mut drawn = drawn.into_iter();
        checked
            .iter()
            .map(|c| {
                c.as_ref()
                    .map(|_| s.results(&drawn.next().expect("a draw")))
            })
            .collect()
    };
    let mut proposal = None;
    if let Some(combined) = choose::combine(&base, &counting, &admitted, &mut confirm) {
        let (kept, pruned, _) = choose::prune(&counting, &combined, &mut confirm);
        let text = s.edited(&kept)?;
        let drawn = s
            .confirm(Batch::Proposal, std::slice::from_ref(&text))?
            .remove(0);
        let results: Vec<VariantResult> = s
            .labels
            .iter()
            .zip(&drawn)
            .map(|(label, d)| result_of(label, d, base[label], false))
            .collect();
        let confirmed = results.iter().all(|r| r.passed);
        report.proposal = MessageField::some(Proposal {
            edits: kept.iter().map(ToString::to_string).collect(),
            pruned: pruned.iter().map(ToString::to_string).collect(),
            combined: combined
                .combined
                .iter()
                .map(|&k| admitted_from[k] as i32)
                .collect(),
            results,
            confirmed,
            ..Default::default()
        });
        proposal = Some(text);
    }
    write_outputs(s, &report, &counting, proposal.as_deref())
}

/// A result's change in per cent, its area where it has no base, or its
/// failure.
fn change(result: &VariantResult) -> String {
    match (result.passed, result.change) {
        (true, Some(c)) => format!("{c:+.1} %"),
        (true, None) => format!("{:.1} µm²", result.area as f64 / 1e6),
        (false, _) => result.said.clone(),
    }
}

/// Writes the outputs, `proposal` the proposal's text where the search
/// makes one, and applies it where `--apply` asks and every variant's
/// confirmation passed; whether every strict draw passed and nothing that
/// was asked was refused.
fn write_outputs(
    s: &Search,
    report: &SearchReport,
    counting: &Counting,
    proposal: Option<&str>,
) -> Result<bool, String> {
    let args = s.args;
    let output = &args.output;
    let mut report = report.clone();
    let mut done = report.strict.iter().all(|r| r.passed);
    let mut table = format!("# The search of {}\n\n", args.block);
    let _ = writeln!(table, "Mode: {}.\n", report.heuristic);
    if let Some(p) = args.allow_loss {
        let _ = writeln!(
            table,
            "`--allow-loss={p}`: a counted variant may be up to {p} % worse where the mean of \
             the counted variants' changes, each in per cent of its own strict area, is below \
             zero.\n"
        );
    }
    table.push_str(
        "## Strict\n\n| Variant | Counted | Strict | Lowering CPU (informational) |\n\
         | -- | -- | -- | -- |\n",
    );
    for r in &report.strict {
        let counted = if counting.counted.contains(&r.variant) {
            "yes"
        } else {
            "no"
        };
        let _ = writeln!(
            table,
            "| {} | {counted} | {} | {:.1} s |",
            r.variant, r.said, r.lowering_cpu
        );
    }
    if !done {
        table.push_str("\nA strict draw fails: no candidate is judged against it.\n");
    }
    if !report.freed.is_empty() {
        let default_wide = args.jobs.clamp(1, DEFAULT_WIDE_WORKERS) as i32;
        let _ = write!(
            table,
            "\n## Freed solves\n\nDrawn at {}; every strict draw at the build's.\n\n\
             | Variant | Freed | Result | Against the strict |\n| -- | -- | -- | -- |\n",
            limits_said(
                report.freed_limits.as_option(),
                report.freed_workers,
                default_wide
            )
        );
        for f in &report.freed {
            let r = f.result.as_option().cloned().unwrap_or_default();
            let _ = writeln!(
                table,
                "| {} | {} | {} | {} |",
                f.variant,
                f.what,
                r.said,
                change(&r)
            );
        }
    }
    let parts: Vec<String> = report
        .freed
        .iter()
        .flat_map(|f| {
            f.inexpressible.iter().map(move |p| {
                let left = p
                    .area_left
                    .map_or("-".into(), |a| format!("{:+.1} µm²", a as f64 / 1e6));
                format!(
                    "- {} freed in {}: `{}` of {} stood above `{}` on a common layer; what it \
                     writes back leaves {left} of the freed solve behind",
                    f.what, p.variant, p.track, p.list, p.beyond
                )
            })
        })
        .collect();
    if !parts.is_empty() {
        table.push_str("\nWhat the freed solves did that edits can't express:\n\n");
        table.push_str(&parts.join("\n"));
        table.push('\n');
    }
    if !report.candidates.is_empty() {
        let _ = write!(
            table,
            "\n## Candidates\n\n| # | Sources | Edits | Verdict |"
        );
        for label in &s.labels {
            let _ = write!(table, " {label} |");
        }
        table.push_str("\n| -- | -- | -- | -- |");
        table.push_str(&" -- |".repeat(s.labels.len()));
        table.push('\n');
        for (i, c) in report.candidates.iter().enumerate() {
            let verdict = c
                .verdict
                .as_known()
                .map_or_else(|| "?".to_string(), |v| format!("{v:?}"));
            let why = if c.why.is_empty() {
                String::new()
            } else {
                format!(": {}", c.why)
            };
            let _ = write!(
                table,
                "| {i} | {} | {} | {verdict}{why} |",
                c.sources.join("; "),
                c.edits.join("; ")
            );
            for label in &s.labels {
                let cell = c
                    .results
                    .iter()
                    .find(|r| r.variant == *label)
                    .map_or("-".to_string(), change);
                let _ = write!(table, " {cell} |");
            }
            table.push('\n');
        }
    }
    match (report.proposal.as_option().cloned(), proposal) {
        (Some(mut p), Some(text)) => {
            table.push_str("\n## Proposal\n\n");
            let pruned = if p.pruned.is_empty() {
                "nothing".to_string()
            } else {
                p.pruned.join("; ")
            };
            let _ = writeln!(
                table,
                "Combined from candidates {:?}; pruned: {pruned}.\n",
                p.combined
            );
            for e in &p.edits {
                let _ = writeln!(table, "    {e}");
            }
            table.push_str("\n| Variant | Strict | Proposal | Change |\n| -- | -- | -- | -- |\n");
            for r in &p.results {
                let before = report
                    .strict
                    .iter()
                    .find(|x| x.variant == r.variant)
                    .map_or("-".into(), |x| x.said.clone());
                let _ = writeln!(
                    table,
                    "| {} | {before} | {} | {} |",
                    r.variant,
                    r.said,
                    change(r)
                );
            }
            publish(&s.work, output, "proposal.stk", text)?;
            let name = args.diagram.display().to_string();
            publish(
                &s.work,
                output,
                "proposal.diff",
                unified(&name, &format!("{name} (proposed)"), &s.text, text),
            )?;
            if args.apply {
                // The diagram as the search read it, or another's edit of it
                // since, which applying would discard.
                let unchanged =
                    std::fs::read(&args.diagram).is_ok_and(|now| now == s.text.as_bytes());
                if !unchanged {
                    let _ = writeln!(
                        table,
                        "\n`--apply` refused: {name} changed since the search read it, so the \
                         proposal, of the text that it read, would discard that change."
                    );
                    done = false;
                } else if p.confirmed {
                    write_file(&args.diagram, text)?;
                    p.applied = true;
                    let _ = writeln!(table, "\nApplied to {name}.");
                } else {
                    let _ = writeln!(
                        table,
                        "\n`--apply` refused: a variant's confirmation failed."
                    );
                    done = false;
                }
            }
            report.proposal = MessageField::some(p);
        }
        _ => {
            table.push_str(
                "\nNo proposal: no candidate is admitted, so the diagram keeps its text.\n",
            );
            if args.apply {
                table.push_str("`--apply` has nothing to write.\n");
            }
        }
    }
    publish(&s.work, output, "report.binpb", report.encode_to_vec())?;
    publish(&s.work, output, "table.md", &table)?;
    print!("{table}");
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::{Batch, WorkFile, limits, workers};

    #[test]
    fn workers_read_as_the_lowerings_program_reads_its_flag() {
        assert_eq!(workers("1"), Ok(1));
        assert_eq!(workers("4"), Ok(4));
        assert_eq!(workers("+8"), Ok(8));
        assert_eq!(workers("2147483647"), Ok(i32::MAX));
        for given in ["0", "-1", "1.5", "four", "2147483648", ""] {
            assert!(workers(given).is_err(), "{given}");
        }
    }

    #[test]
    fn limits_read_as_the_lowerings_program_reads_its_flags() {
        // What `lower` takes (lower.rs's `units` and `conflicts`, Rust's own
        // parsing of an f64 and an i64), each value in its place.
        for (given, (work, conflicts, budget)) in [
            ("1000,10000000,11000", (1000.0, 10_000_000, 11_000.0)),
            ("1e2,+5,+0.5", (100.0, 5, 0.5)),
            (".5,9223372036854775807,2.", (0.5, i64::MAX, 2.0)),
        ] {
            let found = limits(given).unwrap_or_else(|e| panic!("{given}: {e}"));
            assert_eq!(
                (found.work, found.conflicts, found.budget),
                (work, conflicts, budget),
                "{given}"
            );
        }
        // And what it refuses: no positive, finite double, no whole number
        // from 1 to 2^63 - 1, or other than three values.
        for given in [
            "0,1,1",
            "-1,1,1",
            "inf,1,1",
            "NaN,1,1",
            "1,1,1e309",
            " 1,1,1",
            "1_0,1,1",
            "1,0,1",
            "1,-5,1",
            "1,5.0,1",
            "1,1e3,1",
            "1,9223372036854775808,1",
            "1,0x10,1",
            "1,1",
            "1,1,1,1",
        ] {
            assert!(limits(given).is_err(), "{given}");
        }
    }

    #[test]
    fn a_work_file_is_recognized_as_its_writer_names_it_exactly() {
        for file in [
            WorkFile::Diagram,
            WorkFile::Strict(0),
            WorkFile::Freed(12),
            WorkFile::Text(Batch::Candidate, 3),
            WorkFile::Text(Batch::Round(7), 0),
            WorkFile::Drawn(Batch::Proposal, 0, 2),
            WorkFile::Drawn(Batch::Round(10), 4, 1),
            WorkFile::Staged(2),
        ] {
            assert_eq!(WorkFile::of(&file.name()), Some(file), "{}", file.name());
        }
        for name in [
            "candidate_0_0.stk",
            "strict_0.stk",
            "freed_0_1.binpb",
            "candidate_0.binpb",
            "candidate_00.stk",
            "round_0.stk",
            "diagram.binpb",
            "notes.txt",
            "proposal_0_1_2.binpb",
            "output_2.binpb",
            "staged_2.staged",
            "output_02.staged",
        ] {
            assert_eq!(WorkFile::of(name), None, "{name}");
        }
    }
}
