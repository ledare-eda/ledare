// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Expands a stick diagram in one variant of its block on its placed rows
//! (proposals/done/stick_blocks.md, step 2): reads the diagram, evaluates its
//! formulas in the variant, resolves it there with every check of
//! stick_format.md's "Each variant checks", and writes the graph that it
//! makes on the rows, with each name's provenance, a binary
//! `ledare.stick.Expanded` (expansion.proto), with the statements, the
//! abutting edges and the pins' places that the caller states on the
//! layout. Its rows, a binary `ledare.rows.Rows` (rows/placed.proto), are
//! those that the rows' placement places from the variant's declarations,
//! which `stick_declarations` writes, before any lowering widens a gap. Where the
//! diagram fails in the variant, or the expansion refuses it on the rows,
//! prints each diagnostic at its place and exits 1, writing nothing; exits
//! 2 where its inputs don't read. Where it expands, it prints the cells'
//! pins that no symmetry statement gives an image as placed
//! (`Expanded.unpaired`), each at what takes it, and exits 0. It is a step
//! with protobuf in and out, as the lowering's program is.
//!
//! Usage:
//!
//! ```text
//! stick_expand --diagram=<block>.stk --descriptors=<descriptor set>
//!     --message=<parameters message's full name> --pdks=gf180mcuD,sky130A
//!     --pdk-descriptors=<pdk.proto's descriptor set>
//!     --variant=<name>:<pdk>:<parameters.binpb>:<circuit.binpb>:<images.binpb>:<pdk.binpb>
//!     --rows=<rows.binpb> --output=<expanded.binpb>
//!     [--part=<part.binpb> [--callee=<part.binpb> ...] | --subcells=<directory>]
//!     [--allow-unpinned-ports]
//! ```
//!
//! `--allow-unpinned-ports`, which no build line gives and which is refused
//! with `--part`, skips the block-level check that every schematic port is
//! pinned, for test harnesses that expand partial-layout fixtures.
//!
//! The variant's files are what its block's targets write, as
//! `stick_check` and `stick_declarations` read them. With `--text=<path>`,
//! it writes the `Expanded` as text there too, as the fixtures' golden
//! holds it (`expanded_text::describe`), which framework_tests' golden of
//! the seven diagrams' expansions holds.
//!
//! With `--free=<track>,...` or `--free=*`, it leaves out the orders between
//! each two of those tracks, or of all, that the written order binds
//! (`stick_expansion::expand_freeing`): the search's own mode, which no
//! build, nor the harness's draw, nor the framework's entry passes, and
//! which the `Expanded` records (`freed`).
//!
//! A scope of a diagram with subcells is expanded from its derived source,
//! which `stick_declarations` writes (stick_format.md, "Subcells"):
//! `--part=<part.binpb>`, a subcell's part in the variant, reads
//! `--diagram` as that subcell's derived source, its diagnostics naming the
//! subcell and a line of it, "compensation:4", each subcell that it calls,
//! of the level below its own, given its part, a `--callee=<part.binpb>`
//! each, as `stick_declarations` writes them (`level_<k>/<def>/part.binpb`),
//! each that its part names and no other, whose pins the row of cells that
//! calls it takes as its contacts; and `--subcells=<dir>`, the
//! directory that `stick_declarations` writes, reads it as the block's own
//! layout's derived source, each subcell that it calls in the variant of
//! the part in `<dir>/level_1/<def>/part.binpb`, whose pins the row of cells
//! that calls it takes as its contacts. A directory that isn't there is
//! one of no subcells, as the build gives none for a level that no subcell
//! reaches.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use placed_rust_proto::ledare::rows::Rows;
use stick_frontend::{
    DescriptorPool, Diagnostic, DynamicMessage, Facts, Part, Pdk, PdkLayers, Schema, Scope, Span,
    read_resolved,
};

/// The line, from 1, of the byte `at` of `text`.
fn line_of(text: &str, at: u32) -> usize {
    text.as_bytes()[..(at as usize).min(text.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

struct VariantArgs {
    name: String,
    pdk: String,
    parameters: PathBuf,
    circuit: PathBuf,
    images: PathBuf,
    descriptor: PathBuf,
}

struct Args {
    diagram: PathBuf,
    descriptors: PathBuf,
    message: String,
    pdks: Vec<Pdk>,
    pdk_descriptors: PathBuf,
    variant: VariantArgs,
    rows: PathBuf,
    output: PathBuf,
    /// Where to write the `Expanded` as text too, if anywhere.
    text: Option<PathBuf>,
    /// What the search frees.
    free: stick_expansion::Free,
    /// The part of the subcell whose derived source the diagram is, if it
    /// is one.
    part: Option<PathBuf>,
    /// The directory of the subcells that the diagram, the block's own
    /// layout's derived source, calls, if it is one.
    subcells: Option<PathBuf>,
    /// The parts of the subcells that the subcell of `part` calls, a
    /// `--callee` each.
    callees: Vec<PathBuf>,
    /// Skip the block-level check that every schematic port is pinned.
    allow_unpinned_ports: bool,
}

fn utf8_data(flag: &str, value: &OsStr) -> Result<String, String> {
    value
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{flag} is not UTF-8"))
}

fn parse_variant(raw: &OsStr) -> Result<VariantArgs, String> {
    let parts: Vec<&[u8]> = raw.as_bytes().split(|&b| b == b':').collect();
    let Ok([name, pdk, parameters, circuit, images, descriptor]) = <[&[u8]; 6]>::try_from(parts)
    else {
        return Err(format!(
            "--variant={}: not name:pdk:parameters:circuit:images:pdk_descriptor",
            raw.to_string_lossy()
        ));
    };
    Ok(VariantArgs {
        name: std::str::from_utf8(name)
            .map(str::to_owned)
            .map_err(|_| "--variant is not UTF-8".to_string())?,
        pdk: std::str::from_utf8(pdk)
            .map(str::to_owned)
            .map_err(|_| "--variant is not UTF-8".to_string())?,
        parameters: PathBuf::from(OsStr::from_bytes(parameters)),
        circuit: PathBuf::from(OsStr::from_bytes(circuit)),
        images: PathBuf::from(OsStr::from_bytes(images)),
        descriptor: PathBuf::from(OsStr::from_bytes(descriptor)),
    })
}

fn parse_free(raw: &OsStr) -> Result<stick_expansion::Free, String> {
    match utf8_data("--free", raw)?.as_str() {
        "*" => Ok(stick_expansion::Free::All),
        labels => Ok(stick_expansion::Free::Tracks(
            labels
                .split(',')
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect(),
        )),
    }
}

fn args() -> Result<Args, String> {
    let mut flags: BTreeMap<String, OsString> = BTreeMap::new();
    let mut callees = Vec::new();
    let mut message: Option<String> = None;
    let mut pdks_text: Option<String> = None;
    let mut variant: Option<VariantArgs> = None;
    let mut free = stick_expansion::Free::Nothing;
    let mut allow_unpinned_ports = false;
    for arg in std::env::args_os().skip(1) {
        if arg.as_bytes() == b"--allow-unpinned-ports" {
            allow_unpinned_ports = true;
            continue;
        }
        let bytes = arg.as_bytes();
        let Some(equals) = bytes.iter().position(|&b| b == b'=') else {
            return Err(format!("{}: not --flag=value", arg.to_string_lossy()));
        };
        let flag = std::str::from_utf8(&bytes[..equals])
            .map_err(|_| format!("{}: flag is not UTF-8", arg.to_string_lossy()))?;
        let value = OsString::from_vec(bytes[equals + 1..].to_vec());
        // Validate every occurrence of each data flag at parse time so an
        // earlier non-UTF-8 value is never silently overwritten; keep
        // last-wins for valid duplicates.
        match flag {
            "--callee" => callees.push(PathBuf::from(value)),
            "--message" => message = Some(utf8_data("--message", &value)?),
            "--pdks" => pdks_text = Some(utf8_data("--pdks", &value)?),
            "--free" => free = parse_free(&value)?,
            "--variant" => variant = Some(parse_variant(&value)?),
            _ => {
                flags.insert(flag.to_string(), value);
            }
        }
    }
    let part = flags.remove("--part").map(PathBuf::from);
    let subcells = flags.remove("--subcells").map(PathBuf::from);
    if part.is_some() && subcells.is_some() {
        return Err(
            "--part and --subcells: a derived source is a subcell's or the block's own layout's"
                .to_string(),
        );
    }
    if part.is_none() && !callees.is_empty() {
        return Err(
            "--callee without --part: a callee's part is given to the subcell that calls it"
                .to_string(),
        );
    }
    if allow_unpinned_ports && part.is_some() {
        return Err(
            "--allow-unpinned-ports and --part: a subcell's cut ports are always checked"
                .to_string(),
        );
    }
    let variant = variant.ok_or_else(|| "--variant is required".to_string())?;
    let text = flags.remove("--text").map(PathBuf::from);
    let mut take_os = |flag: &str| {
        flags
            .remove(flag)
            .ok_or_else(|| format!("{flag} is required"))
    };
    let diagram = PathBuf::from(take_os("--diagram")?);
    let descriptors = PathBuf::from(take_os("--descriptors")?);
    let message = message.ok_or_else(|| "--message is required".to_string())?;
    let pdks_text = pdks_text.ok_or_else(|| "--pdks is required".to_string())?;
    let pdks = pdks_text.split(',').map(Pdk::new).collect();
    let pdk_descriptors = PathBuf::from(take_os("--pdk-descriptors")?);
    let rows = PathBuf::from(take_os("--rows")?);
    let output = PathBuf::from(take_os("--output")?);
    let args = Args {
        text,
        free,
        part,
        subcells,
        callees,
        diagram,
        descriptors,
        message,
        pdks,
        pdk_descriptors,
        variant,
        rows,
        output,
        allow_unpinned_ports,
    };
    if let Some(flag) = flags.keys().next() {
        return Err(format!("{flag}: no flag that it takes"));
    }
    Ok(args)
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_part(path: &Path) -> Result<Part, String> {
    let bytes = read_file(path)?;
    Part::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_level_parts(directory: &Path) -> Result<Vec<Part>, String> {
    let level = directory.join("level_1");
    let entries = match std::fs::read_dir(&level) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", level.display())),
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| format!("{}: {e}", level.display()))?
            .path()
            .join("part.binpb");
        found.push(read_part(&path)?);
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("stick_expand: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args = args()?;
    let pool = Arc::new(
        DescriptorPool::decode_with_options(
            &read_file(&args.descriptors)?,
            &build_decode::options(),
        )
        .map_err(|e| format!("{}: {e}", args.descriptors.display()))?,
    );
    let pdk_pool = Arc::new(
        DescriptorPool::decode_with_options(
            &read_file(&args.pdk_descriptors)?,
            &build_decode::options(),
        )
        .map_err(|e| format!("{}: {e}", args.pdk_descriptors.display()))?,
    );
    let diagram_name = args
        .diagram
        .file_name()
        .unwrap_or(args.diagram.as_os_str())
        .to_string_lossy();
    let text = String::from_utf8(read_file(&args.diagram)?)
        .map_err(|e| format!("{}: {e}", args.diagram.display()))?;
    let schema = Schema::new(&pool, &args.message, &args.pdks).map_err(|diagnostics| {
        diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let VariantArgs {
        name: variant,
        pdk,
        parameters,
        circuit,
        images,
        descriptor,
    } = &args.variant;
    let mut values = DynamicMessage::new_by_name(pool.clone(), &args.message)
        .ok_or_else(|| format!("the descriptor set has no {}", args.message))?;
    values
        .merge_with_options(&read_file(parameters)?, &build_decode::options())
        .map_err(|e| format!("{}: {e}", parameters.display()))?;
    let layers = PdkLayers::decode(&pdk_pool, &read_file(descriptor)?)
        .map_err(|e| format!("{}: {e}", descriptor.display()))?;
    let mut facts = Facts::decode(&read_file(circuit)?, &read_file(images)?, layers)
        .map_err(|e| format!("{}: {e}", circuit.display()))?;
    if args.allow_unpinned_ports {
        facts = facts.without_port_pin_check();
    }
    let rows = build_decode::decode::<Rows>(&read_file(&args.rows)?)
        .map_err(|e| format!("{}: {e}", args.rows.display()))?;
    let label = format!("{variant} on {pdk}");
    let part = args.part.as_deref().map(read_part).transpose()?;
    let callees = args.subcells.as_deref().map(read_level_parts).transpose()?;
    let called: Vec<Part> = args
        .callees
        .iter()
        .map(|path| read_part(path))
        .collect::<Result<_, _>>()?;
    if let Some(part) = &part {
        part.callees_given(&called)?;
    }
    // A subcell's derived source is named after it in its diagnostics.
    let name = part
        .as_ref()
        .map_or(diagram_name.as_ref(), |p| p.name.as_str());
    let scope = match (&part, &callees) {
        (Some(part), _) => Some(Scope::Subcell(part, &called)),
        (None, Some(callees)) => Some(Scope::Block(callees)),
        (None, None) => None,
    };
    let found = read_resolved(&text, &schema, &values, Pdk::new(pdk), &facts, scope)
        .and_then(|resolved| stick_expansion::expand_freeing(&resolved, &rows, &facts, &args.free));
    match found {
        Ok(expanded) => {
            std::fs::write(&args.output, expanded.encode_to_vec())
                .map_err(|e| format!("{}: {e}", args.output.display()))?;
            if let Some(path) = &args.text {
                let described = expanded_text::describe(&expanded, name, &text);
                std::fs::write(path, described).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            // The cells' pins that no symmetry statement gives an image,
            // listed and never refused, in the words and the form in which
            // `stick_check` lists the points that the front end finds so.
            if !expanded.unpaired.is_empty() {
                println!("The cells' pins that no symmetry statement gives an image:");
                for unpaired in &expanded.unpaired {
                    let line = line_of(&text, unpaired.statement_start);
                    let message = if unpaired.reason.is_empty() {
                        format!(
                            "{} has no image under the symmetry statement at line {line} that \
                             compares it, as the rows place it",
                            unpaired.pin
                        )
                    } else {
                        format!(
                            "{} has no image under the symmetry statement at line {line} that \
                             compares it, as the rows place it: {}",
                            unpaired.pin, unpaired.reason
                        )
                    };
                    let listed = Diagnostic::new(Span::new(unpaired.start, unpaired.end), message)
                        .in_variant(&label);
                    print!("{}", listed.render(name, &text));
                }
            }
            Ok(true)
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                let diagnostic: Diagnostic = diagnostic.in_variant(&label);
                print!("{}", diagnostic.render(name, &text));
            }
            Ok(false)
        }
    }
}
