// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A drawn schematic's front end (proposals/done/schematic_format.md, "The front
//! end"; proposals/done/schematic_geometry.md, Step 3): reads a `.schi` file,
//! evaluates it in one variant of its block and writes its declarations, a
//! binary `ledare.procedural.Declarations`, which the scripts' finish makes the
//! circuit from, and optionally writes its resolved `ledare.schematic.Scene`
//! and `ledare.schematic.Symbol`, exiting 0. Where the file fails, it writes
//! nothing, prints each error at its place on stdout and exits 1; where its
//! inputs don't read, it says so on stderr and exits 2.
//!
//! Its required flags are the scripts' host's, `script_declarations`', flag for
//! flag, plus optional geometry outputs and child symbols:
//!
//! ```text
//! schi_declarations --script=<block.schi> --name=<the path that places name>
//!     --descriptors=<descriptor set> --message=<parameters message's full name>
//!     --parameters=<parameters.binpb>
//!     [--child=<field>=<schematic_circuit.binpb> ...]
//!     [--child-symbol=<field>=<symbol.binpb> ...]
//!     --output=<declarations.binpb>
//!     [--scene=<scene.binpb>]
//!     [--symbol=<symbol.binpb>]
//! ```
//!
//! When `--scene` or `--symbol` is requested, non-fatal style notes from
//! `Scene.notes` are printed to stderr without failing the action.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use schematic_format::{Inputs, Symbol, declare, declare_with_scene, format_style_note};

/// The flags that are given once each and required.
const REQUIRED_FLAGS: &[&str] = &[
    "--script",
    "--name",
    "--descriptors",
    "--message",
    "--parameters",
    "--output",
];

/// The flags that are given at most once and optional.
const OPTIONAL_FLAGS: &[&str] = &["--scene", "--symbol"];

struct Args {
    flags: BTreeMap<&'static str, String>,
    children: BTreeMap<String, String>,
    child_symbols: BTreeMap<String, String>,
}

impl Args {
    fn get(&self, flag: &str) -> &str {
        &self.flags[flag]
    }

    fn opt(&self, flag: &str) -> Option<&str> {
        self.flags.get(flag).map(String::as_str)
    }
}

fn args() -> Result<Args, String> {
    let mut flags = BTreeMap::new();
    let mut children = BTreeMap::new();
    let mut child_symbols = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        if flag == "--child" {
            let Some((field, path)) = value.split_once('=') else {
                return Err(format!(
                    "{arg}: not --child=<field>=<schematic_circuit.binpb>"
                ));
            };
            if children
                .insert(field.to_string(), path.to_string())
                .is_some()
            {
                return Err(format!("--child gives the child `{field}` twice"));
            }
            continue;
        }
        if flag == "--child-symbol" {
            let Some((field, path)) = value.split_once('=') else {
                return Err(format!("{arg}: not --child-symbol=<field>=<symbol.binpb>"));
            };
            if child_symbols
                .insert(field.to_string(), path.to_string())
                .is_some()
            {
                return Err(format!("--child-symbol gives the child `{field}` twice"));
            }
            continue;
        }
        let known = REQUIRED_FLAGS
            .iter()
            .chain(OPTIONAL_FLAGS.iter())
            .find(|known| **known == flag);
        let Some(known) = known else {
            return Err(format!("{flag} is no flag of schi_declarations"));
        };
        if flags.insert(*known, value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    if let Some(missing) = REQUIRED_FLAGS
        .iter()
        .find(|flag| !flags.contains_key(**flag))
    {
        return Err(format!("{missing} is required"));
    }
    Ok(Args {
        flags,
        children,
        child_symbols,
    })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// Allocates a unique sibling path inside `parent_dir` via `O_CREAT | O_EXCL`
/// and returns both the opened file handle and its path.
fn create_exclusive_sibling(
    parent_dir: &Path,
    raw_path: &str,
    tag: &str,
    idx: usize,
) -> Result<(std::fs::File, PathBuf), String> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    for attempt in 0_u32..1024 {
        let candidate = parent_dir.join(format!(
            ".schi_declarations_{tag}_{pid}_{nanos}_{idx}_{attempt}.tmp"
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((file, candidate)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{raw_path}: {e}")),
        }
    }
    Err(format!("{raw_path}: could not allocate staging file"))
}

/// Creates an exclusive sibling staging file (`O_CREAT | O_EXCL`) inside
/// `parent_dir`, writes `bytes` to it, and returns its path.
fn write_exclusive_temp(
    parent_dir: &Path,
    raw_path: &str,
    idx: usize,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    let (mut file, candidate) = create_exclusive_sibling(parent_dir, raw_path, "stage", idx)?;
    if let Err(e) = file.write_all(bytes) {
        drop(file);
        let _ = std::fs::remove_file(&candidate);
        return Err(format!("{raw_path}: {e}"));
    }
    Ok(candidate)
}

/// Validates that all output destinations are non-directory file paths with
/// existing parent directories and distinct OS-level entries (including across
/// case-insensitive filesystems and relative aliases), stages payloads via
/// exclusive sibling temp files, backs up pre-existing targets, and rolls back
/// if any rename fails so a failure on one output never leaves another
/// partially overwritten.
fn write_outputs_atomically(outputs: &[(&str, Vec<u8>)]) -> Result<(), String> {
    let mut seen_paths: BTreeSet<(PathBuf, std::ffi::OsString)> = BTreeSet::new();
    #[cfg(unix)]
    let mut seen_inodes: BTreeSet<(PathBuf, u64, u64)> = BTreeSet::new();
    let mut resolved: Vec<(&str, PathBuf, PathBuf, bool)> = Vec::with_capacity(outputs.len());

    // Phase 1 (read-only): reject directories (including symlinks to
    // directories), missing parents, and aliases among existing files before
    // touching the filesystem.
    for &(raw_path, _) in outputs {
        // Reject trailing slashes and terminal `.` / `..` components before
        // `Path::file_name` normalizes them away (e.g. `existing.binpb/.`).
        if raw_path.ends_with('/')
            || raw_path.ends_with('\\')
            || matches!(raw_path, "." | "..")
            || raw_path.ends_with("/.")
            || raw_path.ends_with("\\.")
            || raw_path.ends_with("/..")
            || raw_path.ends_with("\\..")
        {
            return Err(format!("{raw_path}: not a file path"));
        }
        let path = Path::new(raw_path);
        let Some(file_name) = path.file_name() else {
            return Err(format!("{raw_path}: not a file path"));
        };
        let parent = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        let canonical_parent =
            std::fs::canonicalize(parent).map_err(|e| format!("{raw_path}: {e}"))?;
        let canonical_target = canonical_parent.join(file_name);
        let key = (canonical_parent.clone(), file_name.to_os_string());
        if !seen_paths.insert(key) {
            return Err(format!(
                "{raw_path}: output destination is given more than once"
            ));
        }
        let existed = match std::fs::symlink_metadata(&canonical_target) {
            Ok(meta) => {
                if meta.is_dir() || std::fs::metadata(&canonical_target).is_ok_and(|m| m.is_dir()) {
                    return Err(format!("{raw_path}: is a directory"));
                }
                #[cfg(unix)]
                if !seen_inodes.insert((canonical_parent.clone(), meta.dev(), meta.ino())) {
                    return Err(format!(
                        "{raw_path}: output destination is given more than once"
                    ));
                }
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(format!("{raw_path}: {e}")),
        };
        resolved.push((raw_path, canonical_parent, canonical_target, existed));
    }

    // Phase 2: reserve non-existent destinations with O_CREAT | O_EXCL so OS-
    // level aliases (e.g. `Case.binpb` vs `case.binpb` on a case-insensitive
    // volume) fail before any existing file is overwritten.
    let mut reserved_new: Vec<&Path> = Vec::new();
    for (raw_path, _, target, existed) in &resolved {
        if *existed {
            continue;
        }
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target)
        {
            Ok(_) => reserved_new.push(target.as_path()),
            Err(e) => {
                for prev in &reserved_new {
                    let _ = std::fs::remove_file(prev);
                }
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    return Err(format!(
                        "{raw_path}: output destination is given more than once"
                    ));
                }
                return Err(format!("{raw_path}: {e}"));
            }
        }
    }

    // Phase 3: stage every payload in an exclusive sibling temp file.
    let mut staged: Vec<(PathBuf, &Path, &str)> = Vec::with_capacity(outputs.len());
    for (idx, ((raw_path, bytes), (_, parent_dir, target, _))) in
        outputs.iter().zip(&resolved).enumerate()
    {
        match write_exclusive_temp(parent_dir, raw_path, idx, bytes) {
            Ok(tmp) => staged.push((tmp, target.as_path(), *raw_path)),
            Err(err) => {
                for (prev, _, _) in &staged {
                    let _ = std::fs::remove_file(prev);
                }
                for prev in &reserved_new {
                    let _ = std::fs::remove_file(prev);
                }
                return Err(err);
            }
        }
    }

    // Phase 4a: move every pre-existing destination to an exclusive sibling
    // backup before publishing any staged payload. If any destination cannot
    // be replaced (e.g. immutable via `uchg`), roll back all backups cleanly
    // so every pre-existing file keeps its exact original contents and inode.
    let mut backups: Vec<(PathBuf, &Path)> = Vec::new();
    for (idx, (raw_path, parent_dir, target, existed)) in resolved.iter().enumerate() {
        if !*existed {
            continue;
        }
        let backup = match create_exclusive_sibling(parent_dir, raw_path, "bak", idx) {
            Ok((file, path)) => {
                drop(file);
                path
            }
            Err(err) => {
                for (bak, orig) in backups.iter().rev() {
                    let _ = std::fs::rename(bak, orig);
                }
                for (tmp, _, _) in &staged {
                    let _ = std::fs::remove_file(tmp);
                }
                for prev in &reserved_new {
                    let _ = std::fs::remove_file(prev);
                }
                return Err(err);
            }
        };
        if let Err(e) = std::fs::rename(target, &backup) {
            let _ = std::fs::remove_file(&backup);
            for (bak, orig) in backups.iter().rev() {
                let _ = std::fs::rename(bak, orig);
            }
            for (tmp, _, _) in &staged {
                let _ = std::fs::remove_file(tmp);
            }
            for prev in &reserved_new {
                let _ = std::fs::remove_file(prev);
            }
            return Err(format!("{raw_path}: {e}"));
        }
        backups.push((backup, target.as_path()));
    }

    // Phase 4b: publish every staged payload into place, rolling back backups
    // before removing newly reserved targets if any rename fails.
    for (idx, (tmp, target, raw_path)) in staged.iter().enumerate() {
        if let Err(e) = std::fs::rename(tmp, target) {
            for (rem, _, _) in &staged[idx..] {
                let _ = std::fs::remove_file(rem);
            }
            for (bak, orig) in backups.iter().rev() {
                let _ = std::fs::rename(bak, orig);
            }
            for prev in &reserved_new {
                let _ = std::fs::remove_file(prev);
            }
            return Err(format!("{raw_path}: {e}"));
        }
    }

    // Phase 4c: commit succeeded; remove backups.
    for (bak, _) in &backups {
        let _ = std::fs::remove_file(bak);
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("schi_declarations: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, String> {
    let args = args()?;
    let descriptors = args.get("--descriptors");
    let pool = Arc::new(
        DescriptorPool::decode_with_options(&read_file(descriptors)?, &build_decode::options())
            .map_err(|e| format!("{descriptors}: {e}"))?,
    );
    let message = args.get("--message");
    let mut parameters = DynamicMessage::new_by_name(pool, message)
        .ok_or_else(|| format!("{descriptors}: the descriptor set has no {message}"))?;
    let path = args.get("--parameters");
    parameters
        .merge_with_options(&read_file(path)?, &build_decode::options())
        .map_err(|e| format!("{path}: {e}"))?;
    let mut children = BTreeMap::new();
    for (field, path) in &args.children {
        let package = build_decode::decode::<Package>(&read_file(path)?)
            .map_err(|e| format!("{path}: {e}"))?;
        children.insert(field.clone(), package);
    }
    let mut child_symbols = BTreeMap::new();
    for (field, path) in &args.child_symbols {
        let symbol = build_decode::decode::<Symbol>(&read_file(path)?)
            .map_err(|e| format!("{path}: {e}"))?;
        child_symbols.insert(field.clone(), symbol);
    }
    let file = args.get("--script");
    let text = String::from_utf8(read_file(file)?).map_err(|e| format!("{file}: {e}"))?;
    let name = args.get("--name");
    let inputs = Inputs::new(name, text, parameters, &children)?.with_child_symbols(child_symbols);
    let scene_out = args.opt("--scene");
    let symbol_out = args.opt("--symbol");
    let want_scene = scene_out.is_some() || symbol_out.is_some();

    if want_scene {
        match declare_with_scene(&inputs) {
            Ok(declared) => {
                let output = args.get("--output");
                let mut payloads: Vec<(&str, Vec<u8>)> =
                    vec![(output, declared.declarations.encode_to_vec())];
                if let Some(scene_path) = scene_out {
                    payloads.push((scene_path, declared.scene.encode_to_vec()));
                }
                if let Some(symbol_path) = symbol_out {
                    payloads.push((symbol_path, declared.symbol.encode_to_vec()));
                }
                write_outputs_atomically(&payloads)?;
                for note in &declared.scene.notes {
                    eprintln!("{}", format_style_note(name, note));
                }
                Ok(true)
            }
            Err(diagnostics) => {
                for diagnostic in diagnostics {
                    print!("{}", diagnostic.render(name, inputs.text()));
                }
                Ok(false)
            }
        }
    } else {
        match declare(&inputs) {
            Ok(declarations) => {
                let output = args.get("--output");
                write_outputs_atomically(&[(output, declarations.encode_to_vec())])?;
                Ok(true)
            }
            Err(diagnostics) => {
                for diagnostic in diagnostics {
                    print!("{}", diagnostic.render(name, inputs.text()));
                }
                Ok(false)
            }
        }
    }
}
