// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Portable stand-in for the solver kernel in `//ledare/sim/sessions/sharing_test`.
//!
//! In `--write-requests <requests_dir> <dealt_dir> [content ...]`, creates both
//! directories and writes each content string to `<requests_dir>/<sha256>.binpb`.
//!
//! Otherwise, acts as the solver kernel: writes what a session's cache key is
//! made of (its command line, environment, and inputs by path and SHA-256),
//! the request's content, and a per-execution nonce, which only a session that
//! is run again changes.

use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn write_requests(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err(
            "usage: stand_in_kernel --write-requests <requests_dir> <dealt_dir> [content ...]"
                .to_string(),
        );
    }
    let requests_dir = Path::new(&args[0]);
    let dealt_dir = Path::new(&args[1]);
    fs::create_dir_all(requests_dir)
        .map_err(|err| format!("can't create {}: {err}", requests_dir.display()))?;
    fs::create_dir_all(dealt_dir)
        .map_err(|err| format!("can't create {}: {err}", dealt_dir.display()))?;
    for content in &args[2..] {
        let name = format!("{}.binpb", sha256_hex(content.as_bytes()));
        let path = requests_dir.join(name);
        fs::write(&path, content.as_bytes())
            .map_err(|err| format!("can't write {}: {err}", path.display()))?;
    }
    Ok(())
}

fn normalize_rel_path(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        let piece = component.as_os_str().to_string_lossy();
        if piece != "." && !piece.is_empty() {
            parts.push(piece.into_owned());
        }
    }
    format!("./{}", parts.join("/"))
}

fn collect_inputs(
    dir: &Path,
    skip_output: &str,
    ancestors: &mut HashSet<PathBuf>,
    out: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|err| format!("can't read {}: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("can't read entry in {}: {err}", dir.display()))?;
        let path = entry.path();
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.is_dir() {
            let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if ancestors.insert(canon.clone()) {
                collect_inputs(&path, skip_output, ancestors, out)?;
                ancestors.remove(&canon);
            }
        } else if meta.is_file() {
            let rel = normalize_rel_path(&path);
            if rel == skip_output {
                continue;
            }
            let bytes =
                fs::read(&path).map_err(|err| format!("can't read {}: {err}", path.display()))?;
            out.push((rel, sha256_hex(&bytes)));
        }
    }
    Ok(())
}

fn make_nonce() -> String {
    let rand_a = RandomState::new().hash_one(0u64);
    let rand_b = RandomState::new().hash_one(1u64);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = process::id();
    format!("{rand_a:016x}{rand_b:016x}-{nanos:032x}-{pid:08x}")
}

fn run_solver(args: &[String]) -> Result<(), String> {
    let mut request: Option<&str> = None;
    let mut output: Option<&str> = None;
    for arg in args {
        if let Some(val) = arg.strip_prefix("--request=") {
            request = Some(val);
        } else if let Some(val) = arg.strip_prefix("--output=") {
            output = Some(val);
        }
    }
    let request = request.ok_or_else(|| "missing --request=<path>".to_string())?;
    let output = output.ok_or_else(|| "missing --output=<path>".to_string())?;
    let skip_output = normalize_rel_path(Path::new(output));

    let mut ancestors = HashSet::new();
    if let Ok(root) = fs::canonicalize(".") {
        ancestors.insert(root);
    }
    let mut inputs = Vec::new();
    collect_inputs(Path::new("."), &skip_output, &mut ancestors, &mut inputs)?;
    inputs.sort_by(|a, b| a.0.cmp(&b.0));

    let mut env_vars: Vec<(String, String)> = env::vars()
        .filter(|(k, _)| !matches!(k.as_str(), "PWD" | "OLDPWD" | "SHLVL" | "_"))
        .collect();
    env_vars.sort();

    let request_text =
        fs::read_to_string(request).map_err(|err| format!("can't read {request}: {err}"))?;

    let mut body = String::new();
    let _ = writeln!(body, "argv: {}", args.join(" "));
    for (k, v) in env_vars {
        let _ = writeln!(body, "env: {k}={v}");
    }
    for (path, digest) in inputs {
        let _ = writeln!(body, "input: {digest}  {path}");
    }
    let _ = writeln!(body, "request: {request_text}");
    let _ = writeln!(body, "nonce: {}", make_nonce());

    if let Some(parent) = Path::new(output).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|err| format!("can't create {}: {err}", parent.display()))?;
    }
    fs::write(output, body).map_err(|err| format!("can't write {output}: {err}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = if args.first().map(String::as_str) == Some("--write-requests") {
        write_requests(&args[1..])
    } else {
        run_solver(&args)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("stand_in_kernel: {msg}");
            ExitCode::FAILURE
        }
    }
}
