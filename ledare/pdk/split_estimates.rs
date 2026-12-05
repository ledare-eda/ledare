// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Splits a compiled `ledare.Estimates` binary proto into one deterministic
//! `ledare.PdkEstimate` binary proto per estimate, keyed by `PdkEstimate.name`,
//! and writes an empty marker file (`<checked>`) when all keys match.
//!
//! ```text
//! split_estimates --source=<path in the repository>
//!     [--parts-from=<where>] [--part=<key>=<out> ...]
//!     <estimates.binpb> <checked>
//! ```
//!
//! Errors name `--source` (the textproto a human edits) and `--parts-from`
//! (e.g. `ESTIMATES in ledare/listing.bzl for <pdk>`). On any error, no part
//! file or marker file is written and the program exits with status 1.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use buffa::Message;
use estimates_rust_proto::ledare::{Estimates, PdkEstimate};

const USAGE: &str = "usage: split_estimates --source=<path> [--parts-from=<where>] [--part=<key>=<out> ...] <estimates.binpb> <checked>";

struct Args {
    source: String,
    parts_from: String,
    parts: BTreeMap<String, PathBuf>,
    input: PathBuf,
    checked: PathBuf,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut source: Option<String> = None;
    let mut parts_from = String::from("the build");
    let mut parts: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut positional: Vec<String> = Vec::new();

    for arg in args {
        if let Some(value) = arg.strip_prefix("--source=") {
            if value.is_empty() {
                return Err(format!("--source must not be empty\n{USAGE}"));
            }
            source = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--parts-from=") {
            if value.is_empty() {
                return Err(format!("--parts-from must not be empty\n{USAGE}"));
            }
            parts_from = value.to_string();
        } else if let Some(value) = arg.strip_prefix("--part=") {
            let Some((key, out)) = value.split_once('=') else {
                return Err(format!("--part={value}: expected <key>=<out>\n{USAGE}"));
            };
            if key.is_empty() || out.is_empty() {
                return Err(format!(
                    "--part={value}: both key and output path must be non-empty\n{USAGE}"
                ));
            }
            if parts.insert(key.to_string(), PathBuf::from(out)).is_some() {
                return Err(format!("--part names {key} more than once"));
            }
        } else if arg.starts_with("--") {
            return Err(format!("unknown option {arg}\n{USAGE}"));
        } else {
            positional.push(arg.clone());
        }
    }

    let Some(source) = source else {
        return Err(format!("missing required --source\n{USAGE}"));
    };
    if positional.len() != 2 {
        return Err(USAGE.to_string());
    }
    let mut positional = positional.into_iter();
    let input = PathBuf::from(positional.next().expect("checked length 2"));
    let checked = PathBuf::from(positional.next().expect("checked length 2"));

    Ok(Args {
        source,
        parts_from,
        parts,
        input,
        checked,
    })
}

/// Validates that `estimates` contains each key in `parts` exactly once and no
/// others, returning the deterministic binary encodings to write.
fn split(
    estimates: &Estimates,
    parts: &BTreeMap<String, PathBuf>,
    source: &str,
    parts_from: &str,
) -> Result<Vec<(PathBuf, Vec<u8>)>, Vec<String>> {
    let mut found: BTreeMap<&str, &PdkEstimate> = BTreeMap::new();
    let mut problems: Vec<String> = Vec::new();

    for (index, estimate) in estimates.estimates.iter().enumerate() {
        let name = estimate.name.as_str();
        if name.is_empty() {
            problems.push(format!(
                "{source}: estimates[{index}]: one without a name, which {parts_from} doesn't name"
            ));
            continue;
        }
        if found.contains_key(name) {
            problems.push(format!("{source}: {name}, a second time"));
            continue;
        }
        if !parts.contains_key(name) {
            problems.push(format!("{source}: {name}, which {parts_from} doesn't name"));
        }
        found.insert(name, estimate);
    }

    for name in parts.keys() {
        if !found.contains_key(name.as_str()) {
            problems.push(format!("{source}: has no {name}, which {parts_from} names"));
        }
    }

    if !problems.is_empty() {
        return Err(problems);
    }

    let outputs = parts
        .iter()
        .map(|(name, path)| {
            let estimate = found[name.as_str()];
            (path.clone(), estimate.encode_to_vec())
        })
        .collect();
    Ok(outputs)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("out");
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(format!("{}: {error}", path.display()));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("{}: {error}", path.display()));
    }
    Ok(())
}

fn run(args: &[String], stderr: &mut dyn Write) -> i32 {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            let _ = writeln!(stderr, "split_estimates: {error}");
            return 1;
        }
    };

    let bytes = match fs::read(&parsed.input) {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = writeln!(
                stderr,
                "split_estimates: {}: {error}",
                parsed.input.display()
            );
            return 1;
        }
    };

    let estimates = match build_decode::decode::<Estimates>(&bytes) {
        Ok(estimates) => estimates,
        Err(error) => {
            let _ = writeln!(
                stderr,
                "{}: failed to decode Estimates binary proto ({}): {error}",
                parsed.source,
                parsed.input.display()
            );
            return 1;
        }
    };

    let outputs = match split(
        &estimates,
        &parsed.parts,
        &parsed.source,
        &parsed.parts_from,
    ) {
        Ok(outputs) => outputs,
        Err(problems) => {
            for problem in problems {
                let _ = writeln!(stderr, "{problem}");
            }
            return 1;
        }
    };

    for (path, encoded) in &outputs {
        if let Err(error) = write_atomically(path, encoded) {
            let _ = writeln!(stderr, "split_estimates: {error}");
            return 1;
        }
    }

    if let Err(error) = write_atomically(&parsed.checked, &[]) {
        let _ = writeln!(stderr, "split_estimates: {error}");
        return 1;
    }

    0
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    ExitCode::from(run(&args, &mut std::io::stderr()) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "split_estimates_test_{label}_{}_{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn estimate(name: &str, phrase: &str) -> PdkEstimate {
        PdkEstimate {
            name: name.to_string(),
            phrase: phrase.to_string(),
            ..Default::default()
        }
    }

    fn run_split(
        dir: &Path,
        estimates: &Estimates,
        parts: &[&str],
    ) -> (i32, BTreeMap<String, Vec<u8>>, bool, String) {
        let input = dir.join("toy_estimates.binpb");
        let checked = dir.join("toy.checked");
        fs::write(&input, estimates.encode_to_vec()).expect("write input");

        let mut argv = vec![
            "--source=ledare/pdk/toy_estimates.txtpb".to_string(),
            "--parts-from=ESTIMATES for toy".to_string(),
        ];
        let mut outs = BTreeMap::new();
        for &name in parts {
            let out = dir.join(format!("toy_{name}.binpb"));
            argv.push(format!("--part={name}={}", out.display()));
            outs.insert(name.to_string(), out);
        }
        argv.push(input.display().to_string());
        argv.push(checked.display().to_string());

        let mut stderr = Vec::new();
        let status = run(&argv, &mut stderr);
        let written = outs
            .into_iter()
            .filter_map(|(name, out)| fs::read(&out).ok().map(|bytes| (name, bytes)))
            .collect();
        let checked_exists = checked.exists();
        let printed = String::from_utf8(stderr).expect("utf-8 stderr");
        (status, written, checked_exists, printed)
    }

    #[test]
    fn each_estimate_is_written_deterministically() {
        let dir1 = TempDir::new("det1");
        let dir2 = TempDir::new("det2");
        let a = estimate("estimated_a", "a");
        let b = estimate("estimated_b", "b");
        let input = Estimates {
            estimates: vec![b.clone(), a.clone()],
            ..Default::default()
        };

        let (status1, written1, checked1, printed1) =
            run_split(dir1.path(), &input, &["estimated_a", "estimated_b"]);
        assert_eq!(status1, 0, "{printed1}");
        assert!(checked1);
        assert_eq!(fs::read(dir1.path().join("toy.checked")).unwrap(), b"");
        assert!(printed1.is_empty());
        assert_eq!(written1["estimated_a"], a.encode_to_vec());
        assert_eq!(written1["estimated_b"], b.encode_to_vec());

        // Re-running with identical data yields identical bytes.
        let (status2, written2, checked2, printed2) =
            run_split(dir2.path(), &input, &["estimated_b", "estimated_a"]);
        assert_eq!(status2, 0, "{printed2}");
        assert!(checked2);
        assert_eq!(written1, written2);
    }

    #[test]
    fn zero_parts_writes_checked_and_rejects_unexpected_estimate() {
        let dir = TempDir::new("zero_ok");
        let empty = Estimates::default();
        let (status, written, checked, printed) = run_split(dir.path(), &empty, &[]);
        assert_eq!(status, 0);
        assert!(written.is_empty());
        assert!(checked);
        assert!(printed.is_empty());

        let dir_err = TempDir::new("zero_err");
        let non_empty = Estimates {
            estimates: vec![estimate("estimated_a", "a")],
            ..Default::default()
        };
        let (status, written, checked, printed) = run_split(dir_err.path(), &non_empty, &[]);
        assert_eq!(status, 1);
        assert!(written.is_empty());
        assert!(!checked);
        assert_eq!(
            printed,
            "ledare/pdk/toy_estimates.txtpb: estimated_a, which ESTIMATES for toy doesn't name\n"
        );
    }

    #[test]
    fn rejects_unknown_key() {
        let dir = TempDir::new("unknown");
        let input = Estimates {
            estimates: vec![estimate("estimated_a", "a"), estimate("estimated_b", "b")],
            ..Default::default()
        };
        let (status, written, checked, printed) = run_split(dir.path(), &input, &["estimated_a"]);
        assert_eq!(status, 1);
        assert!(written.is_empty());
        assert!(!checked);
        assert_eq!(
            printed,
            "ledare/pdk/toy_estimates.txtpb: estimated_b, which ESTIMATES for toy doesn't name\n"
        );
    }

    #[test]
    fn rejects_missing_keys_in_sorted_order() {
        let dir = TempDir::new("missing");
        let input = Estimates {
            estimates: vec![estimate("estimated_a", "a")],
            ..Default::default()
        };
        let (status, written, checked, printed) =
            run_split(dir.path(), &input, &["estimated_a", "z", "c"]);
        assert_eq!(status, 1);
        assert!(written.is_empty());
        assert!(!checked);
        assert_eq!(
            printed,
            "ledare/pdk/toy_estimates.txtpb: has no c, which ESTIMATES for toy names\n\
             ledare/pdk/toy_estimates.txtpb: has no z, which ESTIMATES for toy names\n"
        );
    }

    #[test]
    fn rejects_duplicate_key() {
        let dir = TempDir::new("dup");
        let input = Estimates {
            estimates: vec![estimate("estimated_a", "a"), estimate("estimated_a", "b")],
            ..Default::default()
        };
        let (status, written, checked, printed) = run_split(dir.path(), &input, &["estimated_a"]);
        assert_eq!(status, 1);
        assert!(written.is_empty());
        assert!(!checked);
        assert_eq!(
            printed,
            "ledare/pdk/toy_estimates.txtpb: estimated_a, a second time\n"
        );
    }

    #[test]
    fn rejects_empty_name() {
        let dir = TempDir::new("empty_name");
        let input = Estimates {
            estimates: vec![estimate("", "a")],
            ..Default::default()
        };
        let (status, written, checked, printed) = run_split(dir.path(), &input, &[]);
        assert_eq!(status, 1);
        assert!(written.is_empty());
        assert!(!checked);
        assert_eq!(
            printed,
            "ledare/pdk/toy_estimates.txtpb: estimates[0]: one without a name, which ESTIMATES for toy doesn't name\n"
        );
    }

    #[test]
    fn rejects_corrupt_input_and_bad_cli_args() {
        let dir = TempDir::new("corrupt");
        let input = dir.path().join("bad.binpb");
        let checked = dir.path().join("bad.checked");
        fs::write(&input, b"\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff").expect("write bad");
        let mut stderr = Vec::new();
        let status = run(
            &[
                "--source=ledare/pdk/toy_estimates.txtpb".to_string(),
                input.display().to_string(),
                checked.display().to_string(),
            ],
            &mut stderr,
        );
        assert_eq!(status, 1);
        assert!(!checked.exists());
        let printed = String::from_utf8(stderr).unwrap();
        assert!(printed.contains("failed to decode Estimates"), "{printed}");

        // Duplicate --part flag
        let mut stderr = Vec::new();
        let status = run(
            &[
                "--source=ledare/pdk/toy_estimates.txtpb".to_string(),
                "--part=a=/tmp/a1".to_string(),
                "--part=a=/tmp/a2".to_string(),
                input.display().to_string(),
                checked.display().to_string(),
            ],
            &mut stderr,
        );
        assert_eq!(status, 1);
        assert!(
            String::from_utf8(stderr)
                .unwrap()
                .contains("--part names a more than once")
        );
    }
}
