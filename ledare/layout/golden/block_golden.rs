// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A block's own golden test, `<block>_layout_golden` (ledare.bzl's
//! `_block_golden_test`), as block_golden.py's `--drawing` half once ran
//! it: the Drawing, the cells and the circuit that the
//! block's layout action wrote on each process, read, held to each other,
//! their fingers recognised (tree_fingers.rs), and compared with the golden
//! file, or written into it with `--update` (the crate `golden`). It draws
//! nothing. And the runner of the size variants' golden tests
//! (`layout_golden_test`), whose drawing half, block_golden.py, draws each
//! entry in its process, recognises its fingers and hands what it drew over
//! (`--entries`, drawn_entries.proto), which it compares alike.
//!
//!     block_golden --drawing=<pdk>=<rlocation> --cells=<pdk>=<rlocation>
//!                  --circuit=<pdk>=<rlocation> ...
//!                  --golden=<rlocation> --source=<path> --target=<label>
//!                  [--update [--written=<file>]] [--dump=<dir>] [@<rlocation>]
//!     block_golden --entries=<path>
//!                  --golden=<rlocation> --source=<path> --target=<label>
//!                  [--update [--written=<file>]] [--dump=<dir>]
//!
//! Options are parsed with `lexopt` strictly as `--flag=value` (plus bare
//! `--update`), after expanding `@<rlocation>` argument files (one argument per
//! line) from the runfiles. Filesystem path flags (`--entries`, `--written`,
//! `--dump`) keep raw `OsStr`/`PathBuf` bytes, while data flags validate UTF-8
//! on every occurrence. `-h` and `--help` print usage to stdout and exit 0;
//! usage errors (including `--flag value`, prefix abbreviations, `--`, chained
//! short flags, `-h=x`, `--help=x`, `-hx`, `-hh`, non-UTF-8 data flags, and
//! unknown or missing flags) print `usage:` followed by `block_golden: error:`
//! to stderr and exit 2. Its
//! runfiles are a Python program's (`eda::Runfiles`), each file named as
//! Python's runfiles take a name, and its environment's variables are as
//! Python's `os.environ` gives them. It reads the three files as protobuf
//! reads them, but in what no writer of protobuf writes (`decoded`), and
//! the golden file as Python's `read_text` reads it.
//! block_golden.py's drawing half, `--layout` with its parameters, changes
//! and children's layouts, draws in its process and stays Python, for the
//! size variants' tests (proposals/done/layout_in_rust.md, step 12c): given them,
//! this refuses them, and takes what it drew by `--entries`.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{DecodeError, DecodeOptions, Message};
use cell_rust_proto::ledare::{Cell, Library, cell};
use cell_tree::Tree;
use circuit_rust_proto::ledare::Package;
use drawn_entries_rust_proto::ledare::{DrawnEntries, drawn_entry};
use geometry::Rect;
use golden::{Args, Entry, Place, Raised, Shard};
use golden_rust_proto::ledare::Drawing;
use lexopt::Arg;

#[cfg(test)]
#[path = "block_golden_tests.rs"]
mod tests;

/// How deep a message's messages and groups may nest: protobuf's own
/// depth, past which it refuses, as cell_tree.rs's `DEPTH` is.
const DEPTH: u32 = 100;

/// The program's path in Ledare's repository, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "ledare/layout/golden/block_golden";

/// The changes that block_golden.py's `--changes` chooses from (`CHANGES`).
const CHANGES: [&str; 6] = [
    "fingers+1",
    "fingers*2",
    "width*3/2",
    "width*2/3",
    "length*2",
    "multiplier*2",
];

/// Usage printed for `-h`/`--help` (exit 0) and before each command-line error
/// (exit 2).
const USAGE: &str = "usage: block_golden [-h] [--golden=GOLDEN] --source=SOURCE --target=TARGET \
                     [--repository=REPOSITORY] [--spdx-header=RLOCATION] [--update] \
                     [--written=WRITTEN] [--dump=DUMP] \
                     [--drawing=PDK=RLOCATION] [--cells=PDK=RLOCATION] \
                     [--circuit=PDK=RLOCATION] [--entries=ENTRIES]";

/// Why the test stopped: a usage error (exit 2), a runtime error (exit 1), or
/// `-h`/`--help` (exit 0).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stop {
    Usage(String),
    Raised(Raised),
    Help,
}

impl From<Raised> for Stop {
    fn from(raised: Raised) -> Stop {
        Stop::Raised(raised)
    }
}

fn raised(class: &'static str, words: impl Into<String>) -> Stop {
    Stop::Raised(Raised {
        class,
        words: words.into(),
    })
}

/// The options given, as block_golden.py's parser held them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    args: Args,
    spdx_header_rlocation: String,
    layout: Option<String>,
    parameters_files: Vec<String>,
    changes: Vec<String>,
    child_layouts: Vec<String>,
    drawing: Vec<String>,
    cells: Vec<String>,
    circuit: Vec<String>,
    entries: Option<PathBuf>,
}

/// The lines of the file at `path`, as UTF-8 split on `\r\n`, `\r`, or `\n`
/// (dropping a final empty line), refusing unreadable or non-UTF-8 argument
/// files with exit 2.
fn lines(path: &Path) -> Result<Vec<OsString>, Stop> {
    let bytes =
        std::fs::read(path).map_err(|error| Stop::Usage(golden::os_raised(&error, path).words))?;
    let text = String::from_utf8(bytes)
        .map_err(|error| Stop::Usage(format!("{:?}: {error}", path.as_os_str().to_string_lossy())))?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    Ok(text.lines().map(OsString::from).collect())
}

/// `argv` with each `@<rlocation>` in it read as a file of arguments, the
/// file by its path in the runfiles (`runfile`), then recursively expanding
/// any line that begins with `@` as a path from the working directory.
fn expanded(
    argv: &[OsString],
    runfile: &dyn Fn(&str) -> Result<PathBuf, Stop>,
) -> Result<Vec<OsString>, Stop> {
    if argv.iter().any(|arg| arg.as_bytes() == b"@") {
        return Err(Stop::Usage(
            "@ names no file of arguments: give its path, @<rlocation>".into(),
        ));
    }
    fn read_nested(args: Vec<OsString>, depth: usize) -> Result<Vec<OsString>, Stop> {
        let mut found = Vec::new();
        for arg in args {
            match arg.as_bytes().strip_prefix(b"@") {
                Some(path) if depth < 100 => found.extend(read_nested(
                    lines(Path::new(OsStr::from_bytes(path)))?,
                    depth + 1,
                )?),
                _ => found.push(arg),
            }
        }
        Ok(found)
    }
    let mut found = Vec::new();
    for arg in argv {
        match arg.as_bytes().strip_prefix(b"@") {
            Some(rlocation) => {
                let rlocation = std::str::from_utf8(rlocation).map_err(|_| {
                    Stop::Usage(format!(
                        "argument file rlocation is not UTF-8: {:?}",
                        OsStr::from_bytes(rlocation).to_string_lossy()
                    ))
                })?;
                let path = runfile(rlocation)?;
                found.extend(read_nested(lines(&path)?, 1)?);
            }
            None => found.push(arg.clone()),
        }
    }
    Ok(found)
}

fn next_is_double_dash(parser: &mut lexopt::Parser) -> bool {
    parser
        .try_raw_args()
        .and_then(|raw| raw.peek().map(|arg| arg == "--"))
        .unwrap_or(false)
}

fn require_utf8(flag: &str, raw: OsString) -> Result<String, Stop> {
    raw.into_string().map_err(|raw| {
        Stop::Usage(format!(
            "{flag} value is not UTF-8: {:?}",
            raw.to_string_lossy()
        ))
    })
}

/// Parses `args` (after `@<rlocation>` expansion) using `lexopt`: exact
/// `--flag=value` options and bare `--update`, with `-h`/`--help` returning
/// `Stop::Help`. Filesystem path flags (`--entries`, `--written`, `--dump`)
/// keep raw `OsStr`/`PathBuf` bytes; data flags validate UTF-8 on every
/// occurrence.
fn parsed(args: Vec<OsString>) -> Result<Options, Stop> {
    let mut found = Options::default();
    let mut saw_source = false;
    let mut saw_target = false;
    let mut saw_repository = false;
    let mut parser = lexopt::Parser::from_args(args);
    loop {
        if next_is_double_dash(&mut parser) {
            return Err(Stop::Usage("unexpected argument \"--\"".into()));
        }
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Short('h'))) | Ok(Some(Arg::Long("help"))) => {
                if parser.optional_value().is_some() {
                    return Err(Stop::Usage("-h/--help does not take a value".into()));
                }
                return Err(Stop::Help);
            }
            Ok(Some(Arg::Long("update"))) => {
                if parser.optional_value().is_some() {
                    return Err(Stop::Usage("--update does not take a value".into()));
                }
                found.args.update = true;
            }
            Ok(Some(Arg::Long(long_name))) => {
                let flag = match long_name {
                    "golden" => "--golden",
                    "source" => "--source",
                    "target" => "--target",
                    "repository" => "--repository",
                    "spdx-header" => "--spdx-header",
                    "written" => "--written",
                    "dump" => "--dump",
                    "layout" => "--layout",
                    "parameters-file" => "--parameters-file",
                    "changes" => "--changes",
                    "child-layout" => "--child-layout",
                    "drawing" => "--drawing",
                    "cells" => "--cells",
                    "circuit" => "--circuit",
                    "entries" => "--entries",
                    other => {
                        return Err(Stop::Usage(format!(
                            "unexpected option {:?}",
                            format!("--{other}")
                        )));
                    }
                };
                let Some(raw_value) = parser.optional_value() else {
                    return Err(Stop::Usage(format!("{flag} requires {flag}=<value>")));
                };
                match flag {
                    "--written" => found.args.written = PathBuf::from(raw_value),
                    "--dump" => found.args.dump = PathBuf::from(raw_value),
                    "--entries" => found.entries = Some(PathBuf::from(raw_value)),
                    _ => {
                        let value = require_utf8(flag, raw_value)?;
                        if flag == "--changes" && !CHANGES.contains(&value.as_str()) {
                            return Err(Stop::Usage(format!(
                                "unknown --changes {value:?}: expected {}",
                                CHANGES.join(", ")
                            )));
                        }
                        match flag {
                            "--golden" => found.args.golden = value,
                            "--repository" => {
                                // Of another module's block, which the macro
                                // gives once, so that a later one can't name
                                // none and let `--update` write the
                                // workspace's file.
                                if saw_repository {
                                    return Err(Stop::Usage("--repository is given twice".into()));
                                }
                                if value.is_empty() {
                                    return Err(Stop::Usage(
                                        "--repository is empty: it names the repository of \
                                         another module's block, which --update refuses"
                                            .into(),
                                    ));
                                }
                                saw_repository = true;
                                found.args.repository = value;
                            }
                            "--spdx-header" => found.spdx_header_rlocation = value,
                            "--source" => {
                                saw_source = true;
                                found.args.source = value;
                            }
                            "--target" => {
                                saw_target = true;
                                found.args.target = value;
                            }
                            "--layout" => found.layout = Some(value),
                            "--parameters-file" => found.parameters_files.push(value),
                            "--changes" => found.changes.push(value),
                            "--child-layout" => found.child_layouts.push(value),
                            "--drawing" => found.drawing.push(value),
                            "--cells" => found.cells.push(value),
                            "--circuit" => found.circuit.push(value),
                            _ => unreachable!("known flags handled above"),
                        }
                    }
                }
            }
            Ok(Some(Arg::Short(ch))) => {
                return Err(Stop::Usage(format!(
                    "unexpected option {:?}",
                    format!("-{ch}")
                )));
            }
            Ok(Some(Arg::Value(raw))) => {
                return Err(Stop::Usage(format!(
                    "unexpected argument {:?}",
                    raw.to_string_lossy()
                )));
            }
            Err(error) => return Err(Stop::Usage(error.to_string())),
        }
    }
    let mut missing = Vec::new();
    if !saw_source {
        missing.push("--source");
    }
    if !saw_target {
        missing.push("--target");
    }
    if !missing.is_empty() {
        return Err(Stop::Usage(format!("missing {}", missing.join(", "))));
    }
    Ok(found)
}

/// What a block's layout action wrote on a process: the layout's Drawing,
/// its cells and its circuit, by their paths (block_golden.py's `Drawn`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Drawn {
    pdk: String,
    drawing: PathBuf,
    cells: PathBuf,
    circuit: PathBuf,
}

/// `values`, each `<pdk>=<rlocation>`, by process, in their order; a
/// process given twice is refused with a usage error (`_by_pdk`).
fn by_pdk(flag: &str, values: &[String]) -> Result<Vec<(String, String)>, Stop> {
    let mut found: Vec<(String, String)> = Vec::new();
    for value in values {
        let (pdk, rlocation) = value.split_once('=').unwrap_or((value, ""));
        if found.iter().any(|(known, _)| known == pdk) {
            return Err(Stop::Usage(format!("{flag} names {pdk} twice")));
        }
        found.push((pdk.to_string(), rlocation.to_string()));
    }
    Ok(found)
}

/// The three files of each process that `--drawing`, `--cells` and
/// `--circuit` name, which each flag must name alike (`_drawn`), each found
/// in the runfiles (`runfile`).
fn drawn_files(
    options: &Options,
    runfile: &dyn Fn(&str) -> Result<PathBuf, Stop>,
) -> Result<Vec<Drawn>, Stop> {
    let drawings = by_pdk("--drawing", &options.drawing)?;
    let cells = by_pdk("--cells", &options.cells)?;
    let circuits = by_pdk("--circuit", &options.circuit)?;
    fn names(set: &[(String, String)]) -> Vec<&str> {
        set.iter().map(|(p, _)| p.as_str()).collect()
    }
    fn sorted(set: &[(String, String)]) -> Vec<&str> {
        let mut names = names(set);
        names.sort_unstable();
        names
    }
    if drawings.is_empty()
        || sorted(&drawings) != sorted(&cells)
        || sorted(&drawings) != sorted(&circuits)
    {
        let listed = |set: &[(String, String)]| {
            let joined = names(set).join(", ");
            if joined.is_empty() {
                "none".to_string()
            } else {
                joined
            }
        };
        return Err(Stop::Usage(format!(
            "--drawing, --cells and --circuit name a layout action's files on the same PDKs, not \
             on {}, {} and {}",
            listed(&drawings),
            listed(&cells),
            listed(&circuits)
        )));
    }
    let of = |set: &[(String, String)], pdk: &str| {
        set.iter()
            .find(|(p, _)| p == pdk)
            .map(|(_, r)| r.clone())
            .unwrap_or_default()
    };
    drawings
        .iter()
        .map(|(pdk, drawing)| {
            Ok(Drawn {
                pdk: pdk.clone(),
                drawing: runfile(drawing)?,
                cells: runfile(&of(&cells, pdk))?,
                circuit: runfile(&of(&circuits, pdk))?,
            })
        })
        .collect()
}

/// `rlocation` as Python's runfiles take it (`Runfiles.Rlocation`): the
/// ValueError of an empty one, of one that isn't normalized, and of one
/// that a backslash begins.
fn normalized(rlocation: &str) -> Result<(), Raised> {
    if rlocation.is_empty() {
        return Err(python("ValueError", ""));
    }
    if rlocation.starts_with("../")
        || rlocation.contains("/..")
        || rlocation.starts_with("./")
        || rlocation.contains("/./")
        || rlocation.ends_with("/.")
        || rlocation.contains("//")
    {
        return Err(python(
            "ValueError",
            format!("path is not normalized: \"{rlocation}\""),
        ));
    }
    if rlocation.starts_with('\\') {
        return Err(python(
            "ValueError",
            format!("path is absolute without a drive letter: \"{rlocation}\""),
        ));
    }
    Ok(())
}

/// The message `M`, of type `full_name`, of the file `path`'s `bytes`, as
/// protobuf reads it, to its depth, with no bound of buffa's own on its
/// unknown fields or its elements, which protobuf has none of; its
/// DecodeError in protobuf's words. buffa refuses two things that protobuf
/// reads and no writer of protobuf writes, as every Rust reader of the
/// build's files does (decisions/pdks_and_tools.md), and names them: a
/// field of a number that the schema knows in another wire type, and a
/// varint of ten bytes whose last holds bits past 64, which it can't tell
/// from one past ten, which protobuf refuses too. It reads the third, a
/// tag of more than five bytes, which protobuf refuses.
fn decoded<M: Message>(bytes: &[u8], full_name: &str, path: &Path) -> Result<M, Raised> {
    DecodeOptions::new()
        .with_recursion_limit(DEPTH)
        .with_unknown_field_limit(usize::MAX)
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
        .map_err(|error| match error {
            DecodeError::WireTypeMismatch {
                field_number,
                expected,
                actual,
            } => python(
                "DecodeError",
                format!(
                    "{} holds a {full_name} whose field {field_number} is of wire type \
                     {actual}, not {expected}: protobuf reads it as unknown, and Ledare's Rust \
                     readers refuse it, as no writer of protobuf writes it",
                    path.display()
                ),
            ),
            DecodeError::VarintTooLong => python(
                "DecodeError",
                format!(
                    "{} holds a {full_name} with a varint past ten bytes, or of ten whose last \
                     holds bits past 64: protobuf refuses the one and reads the other, and \
                     Ledare's Rust readers refuse both, as no writer of protobuf writes them",
                    path.display()
                ),
            ),
            _ => python(
                "DecodeError",
                format!("Error parsing message with type '{full_name}'"),
            ),
        })
}

fn read(path: &Path) -> Result<Vec<u8>, Raised> {
    std::fs::read(path).map_err(|error| golden::os_raised(&error, path))
}

fn python(class: &'static str, words: impl Into<String>) -> Raised {
    Raised {
        class,
        words: words.into(),
    }
}

fn rect_corners(rect: Option<&cell_rust_proto::ledare::Rect>) -> (i64, i64, i64, i64) {
    let r = cell_tree::rect(rect);
    (r.x0, r.y0, r.x1, r.y1)
}

/// `cell`, a cell's message, in the canonical form that the drawing
/// program writes (draw/finishing_files.rs's `canonical`): whole, its
/// repeated fields whose order means nothing sorted, each by its key, a
/// subcell scope's records by their bytes, and its shapes without their
/// sources.
fn canonical(mut cell: Cell) -> Cell {
    fn bytes<M: Message>(message: &M) -> Vec<u8> {
        message.encode_to_vec()
    }
    match &mut cell.body {
        Some(cell::Body::ExternalGds(external)) => {
            external.pins.sort_by_key(|p| {
                (
                    p.net.clone(),
                    p.layer.clone(),
                    rect_corners(p.rect.as_option()),
                )
            });
        }
        Some(cell::Body::Geometry(g)) => {
            g.shapes.sort_by_key(|s| {
                (
                    s.layer.clone(),
                    s.net.clone(),
                    rect_corners(s.rect.as_option()),
                    s.relaxed_strip,
                    s.scope.clone(),
                )
            });
            g.placements.sort_by_key(|p| p.name.clone());
            g.pins.sort_by_key(|p| {
                (
                    p.net.clone(),
                    p.layer.clone(),
                    rect_corners(p.rect.as_option()),
                )
            });
            g.dummies.sort_by_key(|d| d.name.clone());
            g.single_cuts.sort_by_key(bytes);
            g.named_cuts.sort_by_key(bytes);
            g.least_widths.sort_by_key(bytes);
            g.no_end_pads.sort_by_key(bytes);
            g.g13_lines.sort_by_key(bytes);
            g.end_pad_outcomes.sort_by_key(bytes);
            g.g13_outcomes.sort_by_key(bytes);
            g.guard_rings.sort_by_key(bytes);
            g.no_matched_enclosures.sort_by_key(bytes);
            g.least_rows.sort_by_key(bytes);
            g.tap_rows.sort_by_key(bytes);
            g.transistor_rows.sort_by_key(bytes);
            g.allow_unrelated_conductors.sort_by_key(bytes);
            g.partial_same_metal.sort_by_key(bytes);
            g.gaps_alike.sort_by_key(bytes);
            g.subcells.sort_by_key(|s| s.path.clone());
            for scope in &mut g.subcells {
                scope.transistor_rows.sort_by_key(bytes);
                scope.tap_rows.sort_by_key(bytes);
                scope.guard_rings.sort_by_key(bytes);
                scope.least_rows.sort_by_key(bytes);
                scope.gaps_alike.sort_by_key(bytes);
                scope.single_cuts.sort_by_key(bytes);
                scope.no_end_pads.sort_by_key(bytes);
                scope.least_widths.sort_by_key(bytes);
                scope.named_cuts.sort_by_key(bytes);
                scope.allow_unrelated_conductors.sort_by_key(bytes);
            }
            for shape in &mut g.shapes {
                shape.source = Default::default();
            }
        }
        None => {}
    }
    cell
}

/// The box of the cell made at `at` of `tree`, as `Cell.bbox` gives it: its
/// shapes', its pins' and the cells' that it places, where they stand, each
/// cell's box found once; the CellError of a cell of none, and the
/// OverflowError of a box past 64 bits. A walk of a stack.
fn cell_box(tree: &Tree, at: usize) -> Result<Rect, Raised> {
    struct Frame {
        at: usize,
        next: usize,
        rects: Vec<Rect>,
    }
    let pins = |at: usize| match &tree.message(at).body {
        Some(cell::Body::Geometry(geometry)) => geometry.pins.as_slice(),
        Some(cell::Body::ExternalGds(external)) => external.pins.as_slice(),
        None => &[],
    };
    let begun = |at: usize| {
        let mut rects = tree.cells()[at].rects.clone();
        rects.extend(
            pins(at)
                .iter()
                .map(|pin| cell_tree::rect(pin.rect.as_option())),
        );
        Frame { at, next: 0, rects }
    };
    let overflow = || Raised {
        class: "OverflowError",
        words: cell_tree::Overflow.to_string(),
    };
    let mut found: std::collections::HashMap<usize, Rect> = Default::default();
    let mut stack = vec![begun(at)];
    while let Some(frame) = stack.last_mut() {
        if let Some(instance) = tree.cells()[frame.at].instances.get(frame.next) {
            match found.get(&instance.cell) {
                Some(inner) => {
                    let moved = instance
                        .transform
                        .checked_rect(inner)
                        .ok_or_else(overflow)?;
                    frame.rects.push(moved);
                    frame.next += 1;
                }
                None => {
                    let child = begun(instance.cell);
                    stack.push(child);
                }
            }
            continue;
        }
        let Some(ended) = stack.pop() else { break };
        let bounds = Rect::bounding(ended.rects).ok_or_else(|| Raised {
            class: "CellError",
            words: format!("{} is empty", tree.name(ended.at)),
        })?;
        found.insert(ended.at, bounds);
    }
    found.get(&at).copied().ok_or_else(overflow)
}

/// The entry of what a layout action wrote on a process, `drawn`
/// (block_golden.py's `_read`): its Drawing, read rather than drawn, the
/// three files held to be of one action, and the fingers of its cells that
/// aren't its circuit's put into `unrecognised`, by the process.
fn read_entry(drawn: &Drawn, unrecognised: &mut Vec<String>) -> Result<Entry, Raised> {
    let drawing: Drawing = decoded(&read(&drawn.drawing)?, "ledare.Drawing", &drawn.drawing)?;
    let library_bytes = read(&drawn.cells)?;
    let library: Library = decoded(&library_bytes, "ledare.Library", &drawn.cells)?;
    let package: Package = decoded(&read(&drawn.circuit)?, "ledare.Package", &drawn.circuit)?;
    let tree = Tree::of(library, library_bytes).map_err(|r| python(r.kind(), r.to_string()))?;
    let library = tree.library();
    let mut problems = Vec::new();
    if library.pdk != drawn.pdk {
        let of = if library.pdk.is_empty() {
            "no PDK"
        } else {
            library.pdk.as_str()
        };
        problems.push(format!("the cells are of {of}"));
    }
    if library.top != package.top {
        problems.push(format!(
            "the cells' top is {}, the circuit's {}",
            library.top, package.top
        ));
    }
    let mut cells: Vec<Cell> = library.cells.clone();
    cells.sort_by(|a, b| a.name.cmp(&b.name));
    let cells: Vec<Cell> = cells.into_iter().map(canonical).collect();
    let alike = drawing.cells == cells && {
        let b = cell_box(&tree, 0)?;
        let held = drawing.bbox.as_option().cloned().unwrap_or_default();
        (held.x0, held.y0, held.x1, held.y1) == (b.x0, b.y0, b.x1, b.y1)
    };
    if !alike {
        problems.push("the Drawing's cells aren't the cells'".to_string());
    }
    if !problems.is_empty() {
        return Err(python(
            "ValueError",
            format!(
                "{}: the layout action's files disagree: {} ({}, {}, {})",
                drawn.pdk,
                problems.join("; "),
                drawn.drawing.display(),
                drawn.cells.display(),
                drawn.circuit.display()
            ),
        ));
    }
    match tree_fingers::of_tree(&tree, &package) {
        Ok(_) => {}
        Err(tree_fingers::Refused::Fingers(error)) => {
            unrecognised.push(format!("{}: {error}", drawn.pdk));
        }
        Err(tree_fingers::Refused::Overflow) => {
            return Err(python("OverflowError", cell_tree::Overflow.to_string()));
        }
    }
    Ok(Entry {
        name: drawn.pdk.clone(),
        drawing: Some(drawing),
        error: String::new(),
    })
}

/// The test's exit status (block_golden.py's `report`), of `golden::run`'s
/// `status` and the layouts whose fingers aren't the schematic's, which it
/// writes into `out`: they fail the test, but not with `--update`, which
/// has written the golden file all the same.
fn report(status: i32, unrecognised: &[String], update: bool, out: &mut String) -> i32 {
    use std::fmt::Write as _;
    if unrecognised.is_empty() {
        return status;
    }
    let _ = writeln!(
        out,
        "The fingers of {} layouts aren't the schematic's:",
        unrecognised.len()
    );
    for problem in unrecognised {
        let _ = writeln!(out, "{problem}");
    }
    if update {
        let _ = writeln!(out, "The test fails until they are.");
        return status;
    }
    if status != 0 { status } else { 1 }
}

/// The test of `argv`, in the environment that `variable` gives and the
/// runfiles that `runfile` finds files in: its exit status, what it wrote
/// into `out` first.
fn test(
    argv: &[OsString],
    variable: &dyn Fn(&str) -> Option<String>,
    runfile: &dyn Fn(&str) -> Result<PathBuf, Stop>,
    out: &mut String,
) -> Result<i32, Stop> {
    let mut options = parsed(expanded(argv, runfile)?)?;
    // Another module's golden file isn't in the workspace that `bazel run`
    // runs in: refused before anything but the arguments is read.
    if options.args.update && !options.args.repository.is_empty() {
        out.push_str(&golden::other_repository(&options.args));
        out.push('\n');
        return Ok(2);
    }
    let shard = Shard::from_env(variable)?;
    options.args.spdx_header =
        runfile_text(&options.spdx_header_rlocation, runfile)?.unwrap_or_default();
    // `--layout` given empty, as Python's `if args.layout` reads it: none.
    let layout = options.layout.as_deref().is_some_and(|l| !l.is_empty());
    if let Some(path) = options.entries.as_deref() {
        if layout
            || !options.parameters_files.is_empty()
            || !options.changes.is_empty()
            || !options.child_layouts.is_empty()
            || !options.drawing.is_empty()
            || !options.cells.is_empty()
            || !options.circuit.is_empty()
        {
            return Err(Stop::Usage(
                "--entries hands over what block_golden.py drew, which neither \
                 --layout, --parameters-file, --changes and --child-layout nor --drawing, \
                 --cells and --circuit come with"
                    .into(),
            ));
        }
        let (entries, unrecognised) = drawn_entries(path)?;
        let status = golden::run(
            &options.args,
            &mut || Ok(entries.clone()),
            &shard,
            &mut || runfile_text(&options.args.golden, runfile),
            &place(variable),
            out,
        )?;
        return Ok(report(status, &unrecognised, options.args.update, out));
    }
    if options.drawing.is_empty() && options.cells.is_empty() && options.circuit.is_empty() {
        if !layout {
            return Err(Stop::Usage(
                "give --layout, or --drawing, --cells and --circuit".into(),
            ));
        }
        return Err(Stop::Usage(
            "--layout draws a layout, which block_golden.py draws and this test, which reads a \
             layout action's --drawing, --cells and --circuit, doesn't"
                .into(),
        ));
    }
    if layout
        || !options.parameters_files.is_empty()
        || !options.changes.is_empty()
        || !options.child_layouts.is_empty()
    {
        return Err(Stop::Usage(
            "--layout, --parameters-file, --changes and --child-layout draw a layout, which \
             --drawing, --cells and --circuit read from a layout action"
                .into(),
        ));
    }
    let drawn = drawn_files(&options, runfile)?;
    let mut unrecognised: Vec<String> = Vec::new();
    let status = golden::run(
        &options.args,
        &mut || {
            let mut entries = Vec::new();
            for one in shard.select(&drawn) {
                entries.push(read_entry(&one, &mut unrecognised)?);
            }
            Ok(entries)
        },
        &shard,
        &mut || runfile_text(&options.args.golden, runfile),
        &place(variable),
        out,
    )?;
    Ok(report(status, &unrecognised, options.args.update, out))
}

/// Where the test writes and reads, from the environment that `variable`
/// gives, each as Python's tests read it, empty as unset.
fn place(variable: &dyn Fn(&str) -> Option<String>) -> Place {
    let set = |name: &str| variable(name).filter(|v| !v.is_empty());
    Place {
        workspace: set("BUILD_WORKSPACE_DIRECTORY"),
        working: Some(set("BUILD_WORKING_DIRECTORY").unwrap_or_else(|| ".".into())),
        outputs: set("TEST_UNDECLARED_OUTPUTS_DIR"),
    }
}

/// The text at `rlocation` in the runfiles (`runfile`), as Python's
/// `Path.read_text` reads it; none where no path is given.
fn runfile_text(
    rlocation: &str,
    runfile: &dyn Fn(&str) -> Result<PathBuf, Stop>,
) -> Result<Option<String>, Raised> {
    if rlocation.is_empty() {
        return Ok(None);
    }
    let path = runfile(rlocation).map_err(|stop| match stop {
        Stop::Raised(raised) => raised,
        _ => Raised {
            class: "FileNotFoundError",
            words: format!("{rlocation} is not in the runfiles"),
        },
    })?;
    let bytes = std::fs::read(&path).map_err(|error| golden::os_raised(&error, &path))?;
    golden::read_text(bytes).map(Some)
}

/// The entries that block_golden.py's drawing half drew, in its order, and
/// the layouts whose fingers it found aren't the schematic's, from the file
/// `path` that it wrote (drawn_entries.proto): each entry its Drawing, or the
/// error that kept it from being drawn.
fn drawn_entries(path: &Path) -> Result<(Vec<Entry>, Vec<String>), Raised> {
    let drawn: DrawnEntries = decoded(&read(path)?, "ledare.DrawnEntries", path)?;
    let entries = drawn
        .entries
        .into_iter()
        .map(|entry| match entry.result {
            Some(drawn_entry::Result::Drawing(drawing)) => Entry {
                name: entry.name,
                drawing: Some(*drawing),
                error: String::new(),
            },
            Some(drawn_entry::Result::Error(error)) => Entry {
                name: entry.name,
                drawing: None,
                error,
            },
            None => Entry {
                name: entry.name,
                drawing: None,
                error: String::new(),
            },
        })
        .collect();
    Ok((entries, drawn.unrecognised))
}

/// The environment's variable `name`, as Python's `os.environ` gives it,
/// set empty or not.
fn environment(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// The file at `rlocation` in `files`, the program's runfiles, as Python's
/// runfiles find one: the ValueError of one that Python's `Rlocation`
/// refuses (`normalized`), and the FileNotFoundError of one that isn't
/// there.
fn runfile_in(files: Option<&eda::Runfiles>, rlocation: &str) -> Result<PathBuf, Stop> {
    normalized(rlocation)?;
    match files.and_then(|files| files.rlocation(rlocation)) {
        Some(path) if path.exists() => Ok(path),
        _ => Err(raised(
            "FileNotFoundError",
            format!("{rlocation} is not in the runfiles"),
        )),
    }
}

/// Formats a usage error as two lines: `USAGE` followed by `block_golden: error: ...`.
fn format_usage_error(words: &str) -> String {
    let clean = words.replace('\n', "\\n").replace('\r', "\\r");
    format!("{USAGE}\nblock_golden: error: {clean}")
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let files = eda::Runfiles::of_program(OWN);
    let runfile = |rlocation: &str| runfile_in(files.as_ref().ok(), rlocation);
    let mut out = String::new();
    let result = test(&argv, &environment, &runfile, &mut out);
    print!("{out}");
    match result {
        Ok(status) => ExitCode::from(u8::try_from(status).unwrap_or(1)),
        Err(Stop::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(Stop::Usage(words)) => {
            eprintln!("{}", format_usage_error(&words));
            ExitCode::from(2)
        }
        Err(Stop::Raised(raised)) => {
            eprintln!("{raised}");
            ExitCode::FAILURE
        }
    }
}
