// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The host of procedural schematics (proposals/done/procedural_schematics.md,
//! "The crate and its program (2b)"; proposals/done/schematic_geometry.md, Step 5A):
//! evaluates a schematic script in one variant of its block and writes its
//! declarations, a binary `ledare.procedural.Declarations`, and optionally its
//! validated block symbol, a binary `ledare.schematic.Symbol`, exiting 0. Where
//! the script fails, it writes nothing, prints each error at its place on
//! stdout and exits 1; where its inputs don't read, it says so on stderr and
//! exits 2.
//!
//! Usage:
//!
//! ```text
//! script_declarations --script=<script.schi.star> --name=<the path that places name>
//!     --descriptors=<descriptor set> --message=<parameters message's full name>
//!     --parameters=<parameters.binpb>
//!     [--child=<field>=<schematic_circuit.binpb> ...]
//!     --output=<declarations.binpb>
//!     [--symbol=<symbol.binpb>]
//! ```
//!
//! `--name`, `blocks/cdac/cdac.schi.star`, is the path that the script's places
//! and errors give, whose file's name without `.schi.star` names the module.
//! `--descriptors` and `--message` are the descriptor set of the block's
//! protos and the full name of its parameters message, by which
//! `--parameters` decodes. `--child` comes once for each field that the
//! block's BUILD names in `children`: that child's circuit from its
//! schematic, a binary `ledare.Package`. When `--symbol` is given, the
//! validated `ledare.schematic.Symbol` (explicit or default box) is written
//! there on success.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom, Write};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use procedural_schematic::{Inputs, declare_with_symbol};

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
const OPTIONAL_FLAGS: &[&str] = &["--symbol"];

struct Args {
    flags: BTreeMap<&'static str, String>,
    children: BTreeMap<String, String>,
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
        let known = REQUIRED_FLAGS
            .iter()
            .chain(OPTIONAL_FLAGS.iter())
            .find(|known| **known == flag);
        let Some(known) = known else {
            return Err(format!("{flag} is no flag of script_declarations"));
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
    Ok(Args { flags, children })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// Maximum symlink hops followed while resolving an output destination.
const MAX_SYMLINK_HOPS: usize = 40;

/// Creates an exclusive sibling temp file (`O_CREAT | O_EXCL`) inside
/// `parent_dir`, writes `bytes` to it, and returns its path. When
/// `restrictive_mode` is true on Unix, the file is created with mode `0o600`.
fn write_exclusive_temp(
    parent_dir: &Path,
    raw_path: &str,
    tag: &str,
    idx: usize,
    bytes: &[u8],
    restrictive_mode: bool,
) -> Result<PathBuf, String> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    for attempt in 0_u32..1024 {
        let candidate = parent_dir.join(format!(
            ".script_declarations_{tag}_{pid}_{nanos}_{idx}_{attempt}.tmp"
        ));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if restrictive_mode {
            options.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = restrictive_mode;
        match options.open(&candidate) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes) {
                    drop(file);
                    let _ = std::fs::remove_file(&candidate);
                    return Err(format!("{raw_path}: {e}"));
                }
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{raw_path}: {e}")),
        }
    }
    Err(format!("{raw_path}: could not allocate staging file"))
}

/// Rewrites an open regular file handle in place with `bytes`, preserving its
/// inode, permissions, ownership, ACLs, xattrs, and hardlinks.
fn rewrite_in_place(file: &mut std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
    file.seek(SeekFrom::Start(0))?;
    file.write_all(bytes)?;
    file.set_len(bytes.len() as u64)
}

/// Creates a private per-invocation temp directory inside `parent_dir` for
/// probing OS-level filename collisions without touching real destinations.
fn create_exclusive_temp_dir(parent_dir: &Path, raw_path: &str) -> Result<PathBuf, String> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    for attempt in 0_u32..1024 {
        let candidate = parent_dir.join(format!(
            ".script_declarations_probe_{pid}_{nanos}_{attempt}"
        ));
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{raw_path}: {e}")),
        }
    }
    Err(format!("{raw_path}: could not allocate probe directory"))
}

/// Removes probe files and their private probe directory when dropped.
struct ProbeDirGuard {
    dir: PathBuf,
    files: Vec<PathBuf>,
}

impl Drop for ProbeDirGuard {
    fn drop(&mut self) {
        for file in self.files.drain(..) {
            let _ = std::fs::remove_file(file);
        }
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// Validates that `path` syntactically names a file (no trailing slash or
/// terminal `.` / `..` component) and splits it into `(parent, file_name)`.
fn split_file_path<'a>(
    path: &'a Path,
    raw_path: &str,
) -> Result<(&'a Path, &'a std::ffi::OsStr), String> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if bytes.is_empty()
        || bytes.ends_with(b"/")
        || bytes.ends_with(b"\\")
        || bytes == b"."
        || bytes == b".."
        || bytes.ends_with(b"/.")
        || bytes.ends_with(b"\\.")
        || bytes.ends_with(b"/..")
        || bytes.ends_with(b"\\..")
    {
        return Err(format!("{raw_path}: not a file path"));
    }
    let Some(file_name) = path.file_name() else {
        return Err(format!("{raw_path}: not a file path"));
    };
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    Ok((parent, file_name))
}

/// OS-level `(dev, ino)` identity of a directory or regular file on Unix.
#[cfg(unix)]
type InodeId = (u64, u64);

/// Entries sharing one parent directory to probe for OS filename collisions.
type ProbeGroup<'a> = (&'a Path, Vec<(&'a str, &'a std::ffi::OsStr)>);

/// Held exclusive parent-directory locks and the `(dev, ino)` set they cover.
#[cfg(unix)]
struct DirectoryLocks {
    ids: BTreeSet<InodeId>,
    _guards: Vec<std::fs::File>,
}

struct ResolvedTarget<'a> {
    raw_path: &'a str,
    parent_dir: PathBuf,
    #[cfg(unix)]
    parent_id: InodeId,
    file_name: std::ffi::OsString,
    target: PathBuf,
    existed: bool,
    #[cfg(unix)]
    existing_id: Option<InodeId>,
}

/// Resolves any symlink chain (including dangling symlinks) up to
/// `MAX_SYMLINK_HOPS` to its ultimate `(canonical_parent, final_file_name)` so
/// aliases are detected even when the final target does not exist yet and
/// writes preserve symlink-following semantics.
fn resolve_destination(raw_path: &str) -> Result<ResolvedTarget<'_>, String> {
    let mut current = PathBuf::from(raw_path);
    for _ in 0..=MAX_SYMLINK_HOPS {
        let (parent, file_name) = split_file_path(&current, raw_path)?;
        let canonical_parent =
            std::fs::canonicalize(parent).map_err(|e| format!("{raw_path}: {e}"))?;
        let file_name = file_name.to_os_string();
        let target = canonical_parent.join(&file_name);
        match std::fs::symlink_metadata(&target) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let link_target =
                    std::fs::read_link(&target).map_err(|e| format!("{raw_path}: {e}"))?;
                let _ = split_file_path(&link_target, raw_path)?;
                current = if link_target.is_absolute() {
                    link_target
                } else {
                    canonical_parent.join(link_target)
                };
            }
            Ok(meta) => {
                if meta.is_dir() {
                    return Err(format!("{raw_path}: is a directory"));
                }
                if !meta.is_file() {
                    return Err(format!("{raw_path}: not a regular file"));
                }
                #[cfg(unix)]
                let parent_meta =
                    std::fs::metadata(&canonical_parent).map_err(|e| format!("{raw_path}: {e}"))?;
                return Ok(ResolvedTarget {
                    raw_path,
                    parent_dir: canonical_parent,
                    #[cfg(unix)]
                    parent_id: (parent_meta.dev(), parent_meta.ino()),
                    file_name,
                    target,
                    existed: true,
                    #[cfg(unix)]
                    existing_id: Some((meta.dev(), meta.ino())),
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                #[cfg(unix)]
                let parent_meta =
                    std::fs::metadata(&canonical_parent).map_err(|e| format!("{raw_path}: {e}"))?;
                return Ok(ResolvedTarget {
                    raw_path,
                    parent_dir: canonical_parent,
                    #[cfg(unix)]
                    parent_id: (parent_meta.dev(), parent_meta.ino()),
                    file_name,
                    target,
                    existed: false,
                    #[cfg(unix)]
                    existing_id: None,
                });
            }
            Err(e) => return Err(format!("{raw_path}: {e}")),
        }
    }
    Err(format!("{raw_path}: too many levels of symbolic links"))
}

/// Probes OS-level filename aliases (such as case-insensitivity or APFS
/// Unicode normalization) among outputs sharing a parent directory (grouped by
/// `(dev, ino)` on Unix so bind-mounted paths to the same directory are
/// checked together) inside a private per-invocation temp directory, leaving
/// real destinations untouched.
fn check_os_filename_aliases(resolved: &[ResolvedTarget<'_>]) -> Result<(), String> {
    #[cfg(unix)]
    let mut by_parent: BTreeMap<InodeId, ProbeGroup<'_>> = BTreeMap::new();
    #[cfg(not(unix))]
    let mut by_parent: BTreeMap<&Path, ProbeGroup<'_>> = BTreeMap::new();

    for item in resolved {
        #[cfg(unix)]
        let key = item.parent_id;
        #[cfg(not(unix))]
        let key = item.parent_dir.as_path();
        by_parent
            .entry(key)
            .or_insert_with(|| (item.parent_dir.as_path(), Vec::new()))
            .1
            .push((item.raw_path, item.file_name.as_os_str()));
    }
    for (_, (parent_dir, entries)) in by_parent {
        if entries.len() < 2 {
            continue;
        }
        let probe_dir = create_exclusive_temp_dir(parent_dir, entries[0].0)?;
        let mut guard = ProbeDirGuard {
            dir: probe_dir,
            files: Vec::with_capacity(entries.len()),
        };
        for &(raw_path, file_name) in &entries {
            let probe_file = guard.dir.join(file_name);
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&probe_file)
            {
                Ok(_) => guard.files.push(probe_file),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Err(format!(
                        "{raw_path}: output destination is given more than once"
                    ));
                }
                Err(e) => return Err(format!("{raw_path}: {e}")),
            }
        }
    }
    Ok(())
}

/// Maximum iterations to converge on the set of locked parent directories if
/// symlinks change concurrently while acquiring directory locks.
#[cfg(unix)]
const MAX_LOCK_RETRIES: usize = 8;

/// Resolves every output destination and rejects duplicate paths or inodes
/// (including across bind-mounted paths sharing a parent `(dev, ino)`).
fn resolve_all_destinations<'a>(
    outputs: &[(&'a str, Vec<u8>)],
) -> Result<Vec<ResolvedTarget<'a>>, String> {
    #[cfg(unix)]
    let mut seen_paths: BTreeSet<(InodeId, std::ffi::OsString)> = BTreeSet::new();
    #[cfg(not(unix))]
    let mut seen_paths: BTreeSet<(PathBuf, std::ffi::OsString)> = BTreeSet::new();
    #[cfg(unix)]
    let mut seen_inodes: BTreeSet<InodeId> = BTreeSet::new();
    let mut resolved: Vec<ResolvedTarget<'a>> = Vec::with_capacity(outputs.len());

    for &(raw_path, _) in outputs {
        let item = resolve_destination(raw_path)?;
        #[cfg(unix)]
        let key = (item.parent_id, item.file_name.clone());
        #[cfg(not(unix))]
        let key = (item.parent_dir.clone(), item.file_name.clone());
        if !seen_paths.insert(key) {
            return Err(format!(
                "{raw_path}: output destination is given more than once"
            ));
        }
        #[cfg(unix)]
        if let Some(id) = item.existing_id
            && !seen_inodes.insert(id)
        {
            return Err(format!(
                "{raw_path}: output destination is given more than once"
            ));
        }
        resolved.push(item);
    }
    Ok(resolved)
}

/// Opens every directory in `dirs`, deduplicates and orders them by
/// `(dev, ino)` so bind-mounted aliases cannot self-deadlock and multi-dir
/// invocations acquire locks in a global deterministic order, and returns the
/// locked `(dev, ino)` set alongside the lock guards.
#[cfg(unix)]
fn lock_directories(dirs: &BTreeSet<PathBuf>) -> Result<DirectoryLocks, String> {
    let mut by_id: BTreeMap<InodeId, (PathBuf, std::fs::File)> = BTreeMap::new();
    for dir in dirs {
        let file = std::fs::File::open(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        by_id
            .entry((meta.dev(), meta.ino()))
            .or_insert_with(|| (dir.clone(), file));
    }
    let mut ids = BTreeSet::new();
    let mut guards = Vec::with_capacity(by_id.len());
    for (id, (dir, file)) in by_id {
        file.lock().map_err(|e| format!("{}: {e}", dir.display()))?;
        ids.insert(id);
        guards.push(file);
    }
    Ok(DirectoryLocks {
        ids,
        _guards: guards,
    })
}

struct ExistingBackup {
    old_bytes: Vec<u8>,
    path: PathBuf,
}

enum PreparedOutput<'a> {
    Existing {
        raw_path: &'a str,
        file: std::fs::File,
        #[cfg(unix)]
        file_id: InodeId,
        backup: Option<ExistingBackup>,
    },
    New {
        raw_path: &'a str,
        staged: PathBuf,
        target: &'a Path,
    },
}

/// Removes staging files and untouched sibling backups for outputs that were
/// never modified.
fn cleanup_uncommitted(prepared: &[PreparedOutput<'_>]) {
    for entry in prepared {
        match entry {
            PreparedOutput::Existing {
                backup: Some(bak), ..
            } => {
                let _ = std::fs::remove_file(&bak.path);
            }
            PreparedOutput::Existing { backup: None, .. } => {}
            PreparedOutput::New { staged, .. } => {
                let _ = std::fs::remove_file(staged);
            }
        }
    }
}

/// Restores one existing target from its backup; deletes the sibling backup
/// file on success, or preserves it on disk and appends a diagnostic to `err`
/// if restoration fails.
fn restore_existing(
    raw_path: &str,
    file: &mut std::fs::File,
    bak: &ExistingBackup,
    err: &mut String,
) {
    match rewrite_in_place(file, &bak.old_bytes) {
        Ok(()) => {
            let _ = std::fs::remove_file(&bak.path);
        }
        Err(restore_err) => {
            err.push_str(&format!(
                "; rollback failed for {raw_path}: {restore_err} (original preserved at {})",
                bak.path.display()
            ));
        }
    }
}

fn rollback_committed(prepared: &mut [PreparedOutput<'_>], err: &mut String) {
    for entry in prepared.iter_mut().rev() {
        match entry {
            PreparedOutput::Existing {
                raw_path,
                file,
                backup: Some(bak),
                ..
            } => restore_existing(raw_path, file, bak, err),
            PreparedOutput::Existing { backup: None, .. } => {}
            PreparedOutput::New { target, .. } => {
                let _ = std::fs::remove_file(target);
            }
        }
    }
}

/// Checks upfront that every output payload fits within `RLIMIT_FSIZE` so a
/// too-large replacement payload fails before any backup, staging, or rewrite
/// touches the filesystem.
#[cfg(unix)]
fn check_fsize_limit(outputs: &[(&str, Vec<u8>)]) -> Result<(), String> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a valid, writable C-layout `rlimit` struct.
    if unsafe { libc::getrlimit(libc::RLIMIT_FSIZE, &mut limit) } == 0
        && limit.rlim_cur != libc::RLIM_INFINITY
    {
        for (raw_path, bytes) in outputs {
            let fits = libc::rlim_t::try_from(bytes.len()).is_ok_and(|len| len <= limit.rlim_cur);
            if !fits {
                return Err(format!(
                    "{raw_path}: {}",
                    std::io::Error::from_raw_os_error(libc::EFBIG)
                ));
            }
        }
    }
    Ok(())
}

/// Validates that all output destinations are regular-file paths with existing
/// parent directories and distinct OS-level entries (resolving symlink chains
/// including dangling symlinks, and probing case/normalization aliases in a
/// private temp dir), acquires exclusive locks in a strict two-level hierarchy
/// (level 1: parent directories sorted by `(dev, ino)`; level 2: opened
/// existing target handles sorted by `(dev, ino)`), prepares every target
/// before modifying any output (reading `old_bytes` and writing a `0o600`
/// sibling backup for multi-output existing files; staging brand-new files in
/// exclusive sibling temp files), and commits with durable rollback on failure.
fn write_outputs_atomically(outputs: &[(&str, Vec<u8>)]) -> Result<(), String> {
    #[cfg(unix)]
    check_fsize_limit(outputs)?;

    // Phase 1: resolve destinations and hold level-1 exclusive locks on every
    // unique parent directory `(dev, ino)` (deduplicated and sorted to prevent
    // self- or cross-process deadlocks) before inspecting final destination
    // state or touching the filesystem. If symlinks change before locks are
    // acquired, drop the locks, expand the directory set, and re-resolve under
    // the locks.
    #[cfg(unix)]
    let (resolved, _locks) = {
        let mut dir_paths: BTreeSet<PathBuf> = BTreeSet::new();
        let mut locks = DirectoryLocks {
            ids: BTreeSet::new(),
            _guards: Vec::new(),
        };
        let mut converged = None;
        for _ in 0..MAX_LOCK_RETRIES {
            let resolved = resolve_all_destinations(outputs)?;
            let needed_ids: BTreeSet<InodeId> =
                resolved.iter().map(|item| item.parent_id).collect();
            if needed_ids.is_subset(&locks.ids) {
                converged = Some((resolved, locks));
                break;
            }
            drop(locks);
            dir_paths.extend(resolved.iter().map(|item| item.parent_dir.clone()));
            locks = lock_directories(&dir_paths)?;
        }
        converged.ok_or_else(|| {
            "output destinations changed concurrently while locking parent directories".to_string()
        })?
    };
    #[cfg(not(unix))]
    let resolved = resolve_all_destinations(outputs)?;

    if resolved.len() > 1 {
        check_os_filename_aliases(&resolved)?;
    }

    // Phase 2a: open existing target handles (enforcing `0444`/`uchg` and
    // preserving existing inode, permissions, ownership, ACLs, xattrs, and
    // hardlinks) and stage brand-new payloads before modifying any output.
    let multi = outputs.len() > 1;
    let mut prepared: Vec<PreparedOutput<'_>> = Vec::with_capacity(outputs.len());
    #[cfg(unix)]
    let mut seen_open_inodes: BTreeSet<InodeId> = BTreeSet::new();
    for (idx, ((raw_path, bytes), item)) in outputs.iter().zip(&resolved).enumerate() {
        if item.existed {
            let mut options = std::fs::OpenOptions::new();
            options.write(true);
            if multi {
                options.read(true);
            }
            let file = match options.open(&item.target) {
                Ok(file) => file,
                Err(e) => {
                    cleanup_uncommitted(&prepared);
                    return Err(format!("{raw_path}: {e}"));
                }
            };
            #[cfg(unix)]
            let file_id = match file.metadata() {
                Ok(meta) => {
                    let id = (meta.dev(), meta.ino());
                    if !seen_open_inodes.insert(id) {
                        cleanup_uncommitted(&prepared);
                        return Err(format!(
                            "{raw_path}: output destination is given more than once"
                        ));
                    }
                    id
                }
                Err(e) => {
                    cleanup_uncommitted(&prepared);
                    return Err(format!("{raw_path}: {e}"));
                }
            };
            prepared.push(PreparedOutput::Existing {
                raw_path,
                file,
                #[cfg(unix)]
                file_id,
                backup: None,
            });
        } else {
            let staged = match write_exclusive_temp(
                &item.parent_dir,
                raw_path,
                "stage",
                idx,
                bytes,
                false,
            ) {
                Ok(staged) => staged,
                Err(err) => {
                    cleanup_uncommitted(&prepared);
                    return Err(err);
                }
            };
            prepared.push(PreparedOutput::New {
                raw_path,
                staged,
                target: item.target.as_path(),
            });
        }
    }

    // Phase 2b (Unix): acquire level-2 exclusive locks on all opened existing
    // target handles in sorted `(dev, ino)` order before reading `old_bytes`,
    // serializing concurrent invocations even across hardlinks in disjoint
    // directories without risking deadlock.
    #[cfg(unix)]
    {
        let mut existing_order: Vec<(InodeId, usize)> = prepared
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| match entry {
                PreparedOutput::Existing { file_id, .. } => Some((*file_id, idx)),
                PreparedOutput::New { .. } => None,
            })
            .collect();
        existing_order.sort_by_key(|&(id, _)| id);
        for (_, idx) in existing_order {
            if let PreparedOutput::Existing { raw_path, file, .. } = &prepared[idx]
                && let Err(e) = file.lock()
            {
                let err = format!("{raw_path}: {e}");
                cleanup_uncommitted(&prepared);
                return Err(err);
            }
        }
    }

    // Phase 2c (multi-output): read original contents from each locked
    // existing target and write a durable `0o600` sibling backup file before
    // modifying any output (failing cleanly upfront under tight `RLIMIT_FSIZE`).
    if multi {
        for (idx, (entry, item)) in prepared.iter_mut().zip(&resolved).enumerate() {
            let PreparedOutput::Existing {
                raw_path,
                file,
                backup,
                ..
            } = entry
            else {
                continue;
            };
            let mut old_bytes = Vec::new();
            if let Err(e) = file
                .seek(SeekFrom::Start(0))
                .and_then(|_| file.read_to_end(&mut old_bytes))
            {
                let err = format!("{raw_path}: {e}");
                cleanup_uncommitted(&prepared);
                return Err(err);
            }
            let backup_path = match write_exclusive_temp(
                &item.parent_dir,
                raw_path,
                "bak",
                idx,
                &old_bytes,
                true,
            ) {
                Ok(path) => path,
                Err(err) => {
                    cleanup_uncommitted(&prepared);
                    return Err(err);
                }
            };
            *backup = Some(ExistingBackup {
                old_bytes,
                path: backup_path,
            });
        }
    }

    // Phase 3 (commit): rewrite existing handles in place and rename staged
    // new targets into place, rolling back already-committed outputs on error
    // (preserving sibling backups and reporting any restore failure).
    for (idx, (_, bytes)) in outputs.iter().enumerate() {
        let failed = match &mut prepared[idx] {
            PreparedOutput::Existing {
                raw_path,
                file,
                backup,
                ..
            } => match rewrite_in_place(file, bytes) {
                Ok(()) => None,
                Err(e) => {
                    let mut err = format!("{raw_path}: {e}");
                    if let Some(bak) = backup {
                        restore_existing(raw_path, file, bak, &mut err);
                    }
                    Some(err)
                }
            },
            PreparedOutput::New {
                raw_path,
                staged,
                target,
            } => match std::fs::rename(&*staged, target) {
                Ok(()) => None,
                Err(e) => {
                    let _ = std::fs::remove_file(&*staged);
                    Some(format!("{raw_path}: {e}"))
                }
            },
        };
        if let Some(mut err) = failed {
            cleanup_uncommitted(&prepared[idx + 1..]);
            rollback_committed(&mut prepared[..idx], &mut err);
            return Err(err);
        }
    }

    // Commit succeeded: remove durable sibling backups.
    for entry in &prepared {
        if let PreparedOutput::Existing {
            backup: Some(bak), ..
        } = entry
        {
            let _ = std::fs::remove_file(&bak.path);
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    // Ignore SIGXFSZ so exceeding RLIMIT_FSIZE returns EFBIG from write(2)
    // instead of terminating the process mid-commit and bypassing rollback.
    #[cfg(unix)]
    // SAFETY: setting SIGXFSZ to SIG_IGN before doing any I/O is always safe.
    unsafe {
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
    }
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("script_declarations: {error}");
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
    let script = args.get("--script");
    let text = String::from_utf8(read_file(script)?).map_err(|e| format!("{script}: {e}"))?;
    let name = args.get("--name");
    let inputs = Inputs::new(name, text, parameters, &children)?;
    match declare_with_symbol(&inputs) {
        Ok((declarations, symbol)) => {
            let output = args.get("--output");
            let mut payloads: Vec<(&str, Vec<u8>)> = vec![(output, declarations.encode_to_vec())];
            if let Some(symbol_path) = args.opt("--symbol") {
                payloads.push((symbol_path, symbol.encode_to_vec()));
            }
            write_outputs_atomically(&payloads)?;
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
