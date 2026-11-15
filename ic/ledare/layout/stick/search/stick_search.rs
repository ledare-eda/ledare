//! Searches one variant of a block for a better order of its diagram's
//! tracks (proposals/stick_blocks.md, step 6b): draws it strictly, frees
//! each channel's tracks in turn and then all of them, at the build's
//! limits, writes what each freed lowering chose back as track edits, which
//! the front end makes and checks in the variant, and draws each proposal
//! strictly to confirm it. It writes into `--output` a table of what each
//! gave, each proposal's text and edits, and every draw report, and keeps
//! nothing else; it edits no diagram.
//!
//! ```text
//! stick_search --block=<block> --variant=<variant> --pdk=<pdk>
//!     --diagram=<block>.stk --draw=<stick_draw_report>
//!     --descriptors=<descriptor set> --message=<parameters message>
//!     --pdks=gf180mcuD,sky130A --pdk-descriptors=<pdk.proto's set>
//!     --files=<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb>
//!     --output=<directory> [--jobs=<count>]
//! ```
//!
//! The draws are subprocesses of the draw program, `--jobs` at once, the
//! machine's CPUs by default. Its decisions read no time: a proposal is
//! judged by its strict draw's area alone, and the table lists them in the
//! order of the text. Exits 0 where it wrote the table, 1 where the
//! diagram's strict draw fails, 2 where its inputs don't read.
//! ic/framework_tests' `stick_search` runs it for a block of the seven.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::{Arc, Mutex};

use buffa::Message;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, VariantFacts, edit, read,
};
use stick_search::channels::channels;
use stick_search::outcome::{area, said};
use stick_search::report::{DrawReport, Stage};
use stick_search::writeback::write_back;

struct Args {
    block: String,
    variant: String,
    pdk: String,
    diagram: PathBuf,
    draw: PathBuf,
    descriptors: String,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: String,
    files: [String; 4],
    output: PathBuf,
    jobs: usize,
}

fn args() -> Result<Args, String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        flags.insert(flag.to_string(), value.to_string());
    }
    let mut take = |flag: &str| {
        flags
            .remove(flag)
            .ok_or_else(|| format!("{flag} is required"))
    };
    let files: Vec<String> = take("--files")?.split(':').map(String::from).collect();
    let files = <[String; 4]>::try_from(files)
        .map_err(|_| "--files is parameters:circuit:images:pdk".to_string())?;
    let found = Args {
        block: take("--block")?,
        variant: take("--variant")?,
        pdk: take("--pdk")?,
        diagram: take("--diagram")?.into(),
        draw: take("--draw")?.into(),
        descriptors: take("--descriptors")?,
        message: take("--message")?,
        pdks: take("--pdks")?.split(',').map(Pdk::new).collect(),
        pdk_descriptors: take("--pdk-descriptors")?,
        files,
        output: take("--output")?.into(),
        jobs: match flags.remove("--jobs") {
            Some(jobs) => jobs
                .parse()
                .map_err(|_| format!("--jobs={jobs}: not a count"))?,
            None => std::thread::available_parallelism().map_or(1, |n| n.get()),
        },
    };
    if let Some(flag) = flags.keys().next() {
        return Err(format!("{flag}: no flag that it takes"));
    }
    Ok(found)
}

fn read_file(path: impl AsRef<Path>) -> Result<Vec<u8>, String> {
    std::fs::read(path.as_ref()).map_err(|e| format!("{}: {e}", path.as_ref().display()))
}

/// A draw that the search asks for: of the diagram at `diagram`, its
/// report written to `output`, the tracks that `free` names freed.
struct Draw {
    diagram: PathBuf,
    output: PathBuf,
    free: Option<String>,
}

/// Each of `draws` drawn by the draw program, `jobs` at once: each one's
/// report, or why it gave none, in the order of `draws`.
fn draw_all(args: &Args, draws: Vec<Draw>) -> Vec<Result<DrawReport, String>> {
    let count = draws.len();
    let queue = Arc::new(Mutex::new(
        draws.into_iter().enumerate().collect::<VecDeque<_>>(),
    ));
    let found = Arc::new(Mutex::new(BTreeMap::new()));
    std::thread::scope(|scope| {
        for _ in 0..args.jobs.max(1).min(count.max(1)) {
            let (queue, found) = (Arc::clone(&queue), Arc::clone(&found));
            scope.spawn(move || {
                loop {
                    let next = queue.lock().expect("the queue").pop_front();
                    let Some((i, draw)) = next else {
                        return;
                    };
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
    let mut command = Command::new(&args.draw);
    command
        .arg(format!("--block={}", args.block))
        .arg(format!("--variant={}", args.variant))
        .arg(format!("--pdk={}", args.pdk))
        .arg(format!("--diagram={}", draw.diagram.display()))
        .arg(format!("--output={}", draw.output.display()));
    if let Some(free) = &draw.free {
        command.arg(format!("--free={free}"));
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
    DrawReport::decode_from_slice(&read_file(&draw.output)?)
        .map_err(|e| format!("{}: {e}", draw.output.display()))
}

/// The lowering's CPU, informational: no decision reads it.
fn lowering_cpu(report: &DrawReport) -> String {
    report
        .work
        .as_option()
        .and_then(|work| {
            work.cpu
                .iter()
                .find(|t| t.stage.as_known() == Some(Stage::LOWERING))
                .map(|t| format!("{:.1} s", t.seconds))
        })
        .unwrap_or_else(|| "-".to_string())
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
    let pool = Arc::new(
        DescriptorPool::decode(&read_file(&args.descriptors)?)
            .map_err(|e| format!("{}: {e}", args.descriptors))?,
    );
    let pdk_pool = Arc::new(
        DescriptorPool::decode(&read_file(&args.pdk_descriptors)?)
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
    let [parameters, circuit, images, descriptor] = &args.files;
    let mut values = DynamicMessage::new_by_name(pool.clone(), &args.message)
        .ok_or_else(|| format!("the descriptor set has no {}", args.message))?;
    values
        .merge(&read_file(parameters)?)
        .map_err(|e| format!("{parameters}: {e}"))?;
    let layers = PdkLayers::decode(&pdk_pool, &read_file(descriptor)?)
        .map_err(|e| format!("{descriptor}: {e}"))?;
    let facts = Facts::decode(&read_file(circuit)?, &read_file(images)?, layers)
        .map_err(|e| format!("{circuit}: {e}"))?;
    let label = format!("{} on {}", args.variant, args.pdk);
    let variants = [VariantFacts {
        name: label.clone(),
        parameters: &values,
        pdk: Pdk::new(&args.pdk),
        facts: &facts,
    }];
    let output = &args.output;
    let reports = output.join("reports");
    let candidates = output.join("candidates");
    for directory in [output, &reports, &candidates] {
        std::fs::create_dir_all(directory).map_err(|e| format!("{}: {e}", directory.display()))?;
    }
    let mut table = format!("# The search of {} on {label}\n\n", args.block);

    // The diagram, strictly.
    let strict = draw_all(
        &args,
        vec![Draw {
            diagram: args.diagram.clone(),
            output: reports.join("strict.binpb"),
            free: None,
        }],
    )
    .remove(0)?;
    let _ = writeln!(
        table,
        "Strict: {}, lowering {} of CPU (informational).\n",
        said(&strict),
        lowering_cpu(&strict)
    );
    let Some(base) = area(&strict) else {
        // No proposal is judged against a draw that fails: the search stops.
        if let Some(outcome) = strict.outcome.as_option() {
            let _ = writeln!(table, "```text\n{}\n```", outcome.message.trim_end());
        }
        std::fs::write(output.join("table.md"), &table)
            .map_err(|e| format!("{}: {e}", output.display()))?;
        print!("{table}");
        return Ok(false);
    };

    // Each channel of two tracks or more that stand in the variant, then all.
    let standing: Vec<String> = strict
        .frames
        .iter()
        .flat_map(|f| &f.tracks)
        .map(|t| t.label.clone())
        .collect();
    // Each: what it frees in words, `--free`'s value, of the tracks that
    // stand, and the channel's tracks, which the write-back edits, those of
    // other variants too, which stand nowhere here.
    let mut frees: Vec<(String, String, Vec<String>)> = Vec::new();
    for channel in channels(&document) {
        let tracks: Vec<&String> = channel.tracks().filter(|t| standing.contains(*t)).collect();
        if tracks.len() > 1 {
            let joined: Vec<&str> = tracks.iter().map(|t| t.as_str()).collect();
            frees.push((
                format!("the channel {}", channel.name),
                joined.join(","),
                channel.tracks().cloned().collect(),
            ));
        }
    }
    frees.push(("every track".to_string(), "*".to_string(), Vec::new()));
    let freed = draw_all(
        &args,
        frees
            .iter()
            .enumerate()
            .map(|(k, (_, free, _))| Draw {
                diagram: args.diagram.clone(),
                output: reports.join(format!("freed_{k}.binpb")),
                free: Some(free.clone()),
            })
            .collect(),
    );

    // Each freed lowering written back, and checked.
    let mut proposals: Vec<(usize, Vec<String>, String)> = Vec::new();
    let mut rows: Vec<[String; 5]> = Vec::new();
    for (k, ((what, free, scope), report)) in frees.iter().zip(&freed).enumerate() {
        let report = match report {
            Ok(report) => report,
            Err(error) => {
                rows.push([
                    what.clone(),
                    error.clone(),
                    "-".into(),
                    "-".into(),
                    "-".into(),
                ]);
                continue;
            }
        };
        let freed_said = said(report);
        if area(report).is_none() {
            rows.push([what.clone(), freed_said, "-".into(), "-".into(), "-".into()]);
            continue;
        }
        let edits = write_back(&document, report, |t| {
            free == "*" || scope.iter().any(|s| s == t)
        });
        if edits.is_empty() {
            rows.push([
                what.clone(),
                freed_said,
                "none: it keeps the written order".into(),
                "-".into(),
                "-".into(),
            ]);
            continue;
        }
        let words: Vec<String> = edits.iter().map(ToString::to_string).collect();
        match edit(&text, &document, &edits, &variants) {
            Ok((edited, _)) => {
                let path = candidates.join(format!("{k}.stk"));
                std::fs::write(&path, &edited).map_err(|e| format!("{}: {e}", path.display()))?;
                let list = candidates.join(format!("{k}.edits"));
                std::fs::write(&list, words.join("\n") + "\n")
                    .map_err(|e| format!("{}: {e}", list.display()))?;
                proposals.push((k, words, freed_said));
            }
            Err(refusal) => {
                let why = refusal
                    .diagnostics
                    .first()
                    .map_or_else(String::new, |d| d.message.clone());
                rows.push([
                    what.clone(),
                    freed_said,
                    format!("{} edits, refused: {why}", edits.len()),
                    "-".into(),
                    "-".into(),
                ]);
            }
        }
    }

    // Each proposal, strictly.
    let confirmed = draw_all(
        &args,
        proposals
            .iter()
            .map(|(k, ..)| Draw {
                diagram: candidates.join(format!("{k}.stk")),
                output: reports.join(format!("candidate_{k}.binpb")),
                free: None,
            })
            .collect(),
    );
    for ((k, words, freed_said), report) in proposals.iter().zip(confirmed) {
        let (strict_said, delta) = match &report {
            Ok(report) => (
                said(report),
                area(report).map_or("-".into(), |a| {
                    format!("{:+.1} µm² ({:+.1} %)", a - base, (a - base) / base * 100.0)
                }),
            ),
            Err(error) => (error.clone(), "-".into()),
        };
        rows.push([
            frees[*k].0.clone(),
            freed_said.clone(),
            format!("{} edits (candidates/{k}.edits)", words.len()),
            strict_said,
            delta,
        ]);
    }
    // In the order of the text: the channels', then every track's.
    let order: BTreeMap<&str, usize> = frees
        .iter()
        .enumerate()
        .map(|(k, (w, ..))| (w.as_str(), k))
        .collect();
    rows.sort_by_key(|row| order.get(row[0].as_str()).copied().unwrap_or(usize::MAX));
    table.push_str(
        "| Freed | Freed lowering | Write-back | Strict lowering | Against the strict |\n",
    );
    table.push_str("| -- | -- | -- | -- | -- |\n");
    for row in &rows {
        let _ = writeln!(table, "| {} |", row.join(" | "));
    }
    std::fs::write(output.join("table.md"), &table)
        .map_err(|e| format!("{}: {e}", output.display()))?;
    print!("{table}");
    Ok(true)
}
