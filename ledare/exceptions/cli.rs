//! CLI implementation for `exceptions_extract`.
//!
//! Validates a block's exceptions file and extracts deterministic per-check
//! `CheckExceptions` and per-PDK `GuidelineDeclines` binary protos.
//!
//! Accepts `@<argfile>` (direct filesystem paths from Bazel actions, falling
//! back to Bazel runfiles lookup).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use buffa::Message;

use crate::items::py_trim;
use crate::validate::{
    CheckSpec, TargetSpec, ValidationContext, opt_out_message, parse_and_extract, py_repr,
};

const USAGE: &str = "usage: exceptions_extract --file=<path> --target=<name> --reader=<spec> ...";

fn parse_bool(value: &str, flag: &str, field_name: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!(
            "{flag}: {field_name} must be true/false or 1/0, got {}",
            py_repr(value)
        )),
    }
}

fn parse_flag01(value: &str, flag: &str, field_name: &str) -> Result<bool, String> {
    match value {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err(format!(
            "{flag}: {field_name} must be 0 or 1, got {}",
            py_repr(value)
        )),
    }
}

fn parse_readers(
    raw_readers: &[String],
    target: &str,
) -> Result<BTreeMap<String, TargetSpec>, String> {
    if raw_readers.is_empty() {
        return Err("at least one --reader is required".to_string());
    }
    let mut readers = BTreeMap::new();
    for raw in raw_readers {
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() != 4 {
            return Err(format!(
                "--reader={} must be <target>|<pdk1>,<pdk2>,...|<layout:0|1>|<spec:0|1>",
                py_repr(raw)
            ));
        }
        let (name, raw_pdks, raw_layout, raw_spec) = (parts[0], parts[1], parts[2], parts[3]);
        if name.is_empty() || name != py_trim(name) {
            return Err(format!(
                "--reader={}: target name must be non-empty and trimmed",
                py_repr(raw)
            ));
        }
        if readers.contains_key(name) {
            return Err(format!(
                "--reader names target {} more than once",
                py_repr(name)
            ));
        }
        let mut processes = Vec::new();
        if !raw_pdks.is_empty() {
            let mut seen_pdks = BTreeSet::new();
            for pdk in raw_pdks.split(',') {
                if pdk.is_empty() || pdk != py_trim(pdk) {
                    return Err(format!(
                        "--reader={}: empty or untrimmed PDK in {}",
                        py_repr(raw),
                        py_repr(raw_pdks)
                    ));
                }
                if !seen_pdks.insert(pdk) {
                    return Err(format!(
                        "--reader={}: duplicate PDK {}",
                        py_repr(raw),
                        py_repr(pdk)
                    ));
                }
                processes.push(pdk.to_string());
            }
        }
        let flag = format!("--reader={raw}");
        let layout = parse_flag01(raw_layout, &flag, "layout")?;
        let spec = parse_flag01(raw_spec, &flag, "spec")?;
        readers.insert(
            name.to_string(),
            TargetSpec {
                processes,
                layout,
                spec,
            },
        );
    }
    if !readers.contains_key(target) {
        let sorted = readers.keys().cloned().collect::<Vec<_>>().join(", ");
        return Err(format!(
            "--target={} is not among --reader targets ({sorted})",
            py_repr(target)
        ));
    }
    Ok(readers)
}

fn parse_checks(raw_checks: &[String]) -> Result<BTreeMap<String, CheckSpec>, String> {
    let mut checks = BTreeMap::new();
    for raw in raw_checks {
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() != 7 || parts[0].is_empty() {
            return Err(format!(
                "--check={} must be <name>|<figure>|<layout>|<opt_out>|<spec>|<unfinished>|<opt_out_follows>",
                py_repr(raw)
            ));
        }
        let name = parts[0];
        if checks.contains_key(name) {
            return Err(format!("--check names {} more than once", py_repr(name)));
        }
        let flag = format!("--check={raw}");
        checks.insert(
            name.to_string(),
            CheckSpec {
                figure: parse_bool(parts[1], &flag, "figure")?,
                layout: parse_bool(parts[2], &flag, "layout")?,
                opt_out: parse_bool(parts[3], &flag, "opt_out")?,
                spec: parse_bool(parts[4], &flag, "spec")?,
                unfinished: parse_bool(parts[5], &flag, "unfinished")?,
                opt_out_follows: (!parts[6].is_empty()).then(|| parts[6].to_string()),
            },
        );
    }
    check_opt_out_follows(&checks)?;
    Ok(checks)
}

/// That each check that follows another's opt-out can opt out, and follows
/// one whose opt-out is its own: the entry whose reason its file gets.
pub(crate) fn check_opt_out_follows(checks: &BTreeMap<String, CheckSpec>) -> Result<(), String> {
    for (name, spec) in checks {
        let Some(followed) = &spec.opt_out_follows else {
            continue;
        };
        if !spec.opt_out {
            return Err(format!(
                "--check={name} follows {followed}'s opt-out, but has no opt_out"
            ));
        }
        match checks.get(followed) {
            Some(rules) if rules.opt_out && rules.opt_out_follows.is_none() => {}
            Some(_) => {
                return Err(format!(
                    "--check={name} follows {followed}'s opt-out, which isn't an opt-out of its own"
                ));
            }
            None => {
                return Err(format!(
                    "--check={name} follows {followed}'s opt-out, which no --check names"
                ));
            }
        }
    }
    Ok(())
}

fn parse_pair_map(
    raw_pairs: &[String],
    flag: &str,
) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut mapping: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for raw in raw_pairs {
        let Some((pdk, item)) = raw.split_once('|') else {
            return Err(format!("{flag}={} must be <pdk>|<name>", py_repr(raw)));
        };
        if pdk.is_empty() || item.is_empty() {
            return Err(format!("{flag}={} must be <pdk>|<name>", py_repr(raw)));
        }
        mapping
            .entry(pdk.to_string())
            .or_default()
            .insert(item.to_string());
    }
    Ok(mapping)
}

fn parse_out_checks(raw_outputs: &[String]) -> Result<Vec<(String, String, PathBuf)>, String> {
    let mut outputs = Vec::with_capacity(raw_outputs.len());
    for raw in raw_outputs {
        let parts: Vec<&str> = raw.splitn(3, '|').collect();
        if parts.len() != 3 || parts[0].is_empty() || parts[1].is_empty() || parts[2].is_empty() {
            return Err(format!(
                "--out-check={} must be <pdk>|<check>|<path>",
                py_repr(raw)
            ));
        }
        outputs.push((
            parts[0].to_string(),
            parts[1].to_string(),
            PathBuf::from(parts[2]),
        ));
    }
    Ok(outputs)
}

fn parse_out_guidelines(raw_outputs: &[String]) -> Result<Vec<(String, PathBuf)>, String> {
    let mut outputs = Vec::with_capacity(raw_outputs.len());
    for raw in raw_outputs {
        let Some((pdk, path)) = raw.split_once('|') else {
            return Err(format!(
                "--out-guidelines={} must be <pdk>|<path>",
                py_repr(raw)
            ));
        };
        if pdk.is_empty() || path.is_empty() {
            return Err(format!(
                "--out-guidelines={} must be <pdk>|<path>",
                py_repr(raw)
            ));
        }
        outputs.push((pdk.to_string(), PathBuf::from(path)));
    }
    Ok(outputs)
}

fn parse_out_opt_outs(raw_outputs: &[String]) -> Result<Vec<(String, PathBuf)>, String> {
    let mut outputs = Vec::with_capacity(raw_outputs.len());
    for raw in raw_outputs {
        let Some((check, path)) = raw.split_once('|') else {
            return Err(format!(
                "--out-opt-out={} must be <check>|<path>",
                py_repr(raw)
            ));
        };
        if check.is_empty() || path.is_empty() {
            return Err(format!(
                "--out-opt-out={} must be <check>|<path>",
                py_repr(raw)
            ));
        }
        outputs.push((check.to_string(), PathBuf::from(path)));
    }
    Ok(outputs)
}

fn split_lines_like_python(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r'
                | '\u{000b}'
                | '\u{000c}'
                | '\u{001c}'
                | '\u{001d}'
                | '\u{001e}'
                | '\u{0085}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if is_break {
            out.push(text[start..idx].to_string());
            if ch == '\r'
                && let Some(&(_, '\n')) = chars.peek()
            {
                chars.next();
                start = idx + 2;
            } else {
                start = idx + ch.len_utf8();
            }
        }
    }
    if start < text.len() {
        out.push(text[start..].to_string());
    }
    out
}

fn locate_runfile(files: &runfiles::Runfiles, ref_path: &str) -> Option<PathBuf> {
    let raw_resolve = |candidate: &str| {
        runfiles::rlocation!(files, candidate).or_else(|| files.rlocation(candidate))
    };
    if let Some(exact) = raw_resolve(ref_path) {
        return exact.exists().then_some(exact);
    }
    // Walk parent prefixes for manifest-listed directories (tree artifacts),
    // stopping at the closest matching manifest entry just as Python's
    // `runfiles.Rlocation` does.
    let mut prefix = ref_path;
    while let Some((head, _)) = prefix.rsplit_once('/') {
        if let Some(dir) = raw_resolve(head) {
            let suffix = &ref_path[head.len() + 1..];
            let candidate = dir.join(suffix);
            return (dir.is_dir() && candidate.exists()).then_some(candidate);
        }
        prefix = head;
    }
    None
}

#[cfg(test)]
pub(crate) fn locate_runfile_for_test(
    files: &runfiles::Runfiles,
    ref_path: &str,
) -> Option<PathBuf> {
    locate_runfile(files, ref_path)
}

fn expand_argv(argv: &[String]) -> Result<Vec<String>, String> {
    let mut resolved = Vec::new();
    let mut rf: Option<runfiles::Runfiles> = None;
    for arg in argv {
        if arg == "@" {
            return Err("@ names no file of arguments: give its path, @<path>".to_string());
        }
        let Some(ref_path) = arg.strip_prefix('@') else {
            resolved.push(arg.clone());
            continue;
        };
        let direct = Path::new(ref_path);
        let path = if direct.exists() {
            direct.to_path_buf()
        } else {
            if rf.is_none() {
                rf = runfiles::Runfiles::create().ok();
            }
            let located = rf
                .as_ref()
                .and_then(|files| locate_runfile(files, ref_path));
            match located {
                Some(p) => p,
                None => return Err(format!("{ref_path} is not in the runfiles")),
            }
        };
        let contents =
            fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        resolved.extend(split_lines_like_python(&contents));
    }
    Ok(resolved)
}

#[derive(Default)]
struct RawArgs {
    file: Option<PathBuf>,
    target: Option<String>,
    readers: Vec<String>,
    known_pdks: Vec<String>,
    unfinished: Vec<String>,
    checks: Vec<String>,
    guideline_checks: Vec<String>,
    guideline_matching_rules: Vec<String>,
    out_checks: Vec<String>,
    out_guidelines: Vec<String>,
    out_opt_outs: Vec<String>,
}

enum ParseOutcome {
    Parsed(Box<RawArgs>),
    Help,
}

/// Whether a space-separated token is an ASCII negative number (`-1`, `-1.5`,
/// `-.5`), which is accepted as a flag value rather than rejected as a flag;
/// any other value starting with `-` must be passed as `--flag=value`.
fn is_negative_number_arg(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('-') else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    if let Some((whole, frac)) = rest.split_once('.') {
        !frac.is_empty()
            && whole.bytes().all(|b| b.is_ascii_digit())
            && frac.bytes().all(|b| b.is_ascii_digit())
    } else {
        rest.bytes().all(|b| b.is_ascii_digit())
    }
}

fn parse_cli_args(args: &[String]) -> Result<ParseOutcome, String> {
    let mut parsed = RawArgs::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "-h" || arg == "--help" {
            return Ok(ParseOutcome::Help);
        }
        let (flag, inline_val) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v)),
            None => (arg.as_str(), None),
        };
        let take_value =
            |i: &mut usize, inline: Option<&str>, flag: &str| -> Result<String, String> {
                if let Some(v) = inline {
                    Ok(v.to_string())
                } else {
                    let Some(next) = args.get(*i + 1) else {
                        return Err(format!("argument {flag}: expected one argument"));
                    };
                    if next.starts_with('-') && next.len() > 1 && !is_negative_number_arg(next) {
                        return Err(format!("argument {flag}: expected one argument"));
                    }
                    *i += 1;
                    Ok(next.clone())
                }
            };
        match flag {
            "--file" => parsed.file = Some(PathBuf::from(take_value(&mut i, inline_val, flag)?)),
            "--target" => parsed.target = Some(take_value(&mut i, inline_val, flag)?),
            "--reader" => parsed.readers.push(take_value(&mut i, inline_val, flag)?),
            "--known-pdk" => parsed
                .known_pdks
                .push(take_value(&mut i, inline_val, flag)?),
            "--unfinished" => parsed
                .unfinished
                .push(take_value(&mut i, inline_val, flag)?),
            "--check" => parsed.checks.push(take_value(&mut i, inline_val, flag)?),
            "--guideline-check" => parsed
                .guideline_checks
                .push(take_value(&mut i, inline_val, flag)?),
            "--guideline-matching-rule" => parsed
                .guideline_matching_rules
                .push(take_value(&mut i, inline_val, flag)?),
            "--out-check" => parsed
                .out_checks
                .push(take_value(&mut i, inline_val, flag)?),
            "--out-guidelines" => parsed
                .out_guidelines
                .push(take_value(&mut i, inline_val, flag)?),
            "--out-opt-out" => parsed
                .out_opt_outs
                .push(take_value(&mut i, inline_val, flag)?),
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        i += 1;
    }
    if parsed.file.is_none() {
        return Err("the following arguments are required: --file".to_string());
    }
    if parsed.target.is_none() {
        return Err("the following arguments are required: --target".to_string());
    }
    Ok(ParseOutcome::Parsed(Box::new(parsed)))
}

fn write_proto(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)
}

/// Runs the `exceptions_extract` CLI with raw OS arguments (excluding argv[0]),
/// returning exit code `2` cleanly if any argument is not valid UTF-8.
pub fn run_os<W: Write>(argv: &[OsString], stderr: &mut W) -> i32 {
    let mut strings = Vec::with_capacity(argv.len());
    for arg in argv {
        match arg.to_str() {
            Some(s) => strings.push(s.to_string()),
            None => {
                let _ = writeln!(stderr, "invalid non-UTF-8 command-line argument: {arg:?}");
                return 2;
            }
        }
    }
    run(&strings, stderr)
}

/// Runs the `exceptions_extract` CLI with `argv` (excluding argv[0]), writing
/// diagnostics to `stderr` and returning the process exit code:
/// - `0`: success
/// - `1`: source file read error, validation error, or output write error
/// - `2`: CLI argument or `@argfile` error
pub fn run<W: Write>(argv: &[String], stderr: &mut W) -> i32 {
    let expanded = match expand_argv(argv) {
        Ok(args) => args,
        Err(error) => {
            let _ = writeln!(stderr, "argument file error: {error}");
            return 2;
        }
    };

    let raw = match parse_cli_args(&expanded) {
        Ok(ParseOutcome::Help) => {
            let _ = writeln!(stderr, "{USAGE}");
            return 0;
        }
        Ok(ParseOutcome::Parsed(raw)) => raw,
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            return 2;
        }
    };

    let file = raw.file.expect("--file checked");
    let target = raw.target.expect("--target checked");

    let (
        readers,
        checks,
        guideline_checks,
        guideline_matching_rules,
        out_checks,
        out_guidelines,
        out_opt_outs,
    ) = match (|| {
        let readers = parse_readers(&raw.readers, &target)?;
        let checks = parse_checks(&raw.checks)?;
        let guideline_checks = parse_pair_map(&raw.guideline_checks, "--guideline-check")?;
        let guideline_matching_rules =
            parse_pair_map(&raw.guideline_matching_rules, "--guideline-matching-rule")?;
        let out_checks = parse_out_checks(&raw.out_checks)?;
        let out_guidelines = parse_out_guidelines(&raw.out_guidelines)?;
        let out_opt_outs = parse_out_opt_outs(&raw.out_opt_outs)?;
        Ok::<_, String>((
            readers,
            checks,
            guideline_checks,
            guideline_matching_rules,
            out_checks,
            out_guidelines,
            out_opt_outs,
        ))
    })() {
        Ok(values) => values,
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            return 2;
        }
    };

    let known_pdk_set: Option<BTreeSet<String>> = if raw.known_pdks.is_empty() {
        None
    } else {
        Some(raw.known_pdks.into_iter().collect())
    };
    let unfinished_set: BTreeSet<String> = raw.unfinished.into_iter().collect();

    let source_text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) => {
            let _ = writeln!(stderr, "{}: {error}", file.display());
            return 1;
        }
    };

    let source_str = file.to_string_lossy();
    let ctx = ValidationContext {
        source: &source_str,
        target: &target,
        readers: &readers,
        checks: &checks,
        guideline_checks: &guideline_checks,
        guideline_matching_rules: &guideline_matching_rules,
        known_pdks: known_pdk_set.as_ref(),
        unfinished_pdks: &unfinished_set,
        item_checks: None,
    };

    let extracted = match parse_and_extract(&source_text, &ctx) {
        Ok(extracted) => extracted,
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            return 1;
        }
    };

    for (pdk, check, _) in &out_checks {
        if !extracted.checks.contains_key(&(pdk.clone(), check.clone())) {
            let _ = writeln!(
                stderr,
                "--out-check requests ({}, {}), which is not in the target's PDKs and checks",
                py_repr(pdk),
                py_repr(check)
            );
            return 2;
        }
    }

    for (pdk, _) in &out_guidelines {
        if !extracted.guidelines.contains_key(pdk) {
            let _ = writeln!(
                stderr,
                "--out-guidelines requests {}, which is not in the target's PDKs",
                py_repr(pdk)
            );
            return 2;
        }
    }

    for (check, _) in &out_opt_outs {
        if !checks.get(check).is_some_and(|spec| spec.opt_out) {
            let _ = writeln!(
                stderr,
                "--out-opt-out requests {}, which is not an opt-out check",
                py_repr(check)
            );
            return 2;
        }
    }

    for (pdk, check, path) in &out_checks {
        let bytes = extracted.checks[&(pdk.clone(), check.clone())].encode_to_vec();
        if let Err(error) = write_proto(path, &bytes) {
            let _ = writeln!(stderr, "{}: {error}", path.display());
            return 1;
        }
    }

    for (pdk, path) in &out_guidelines {
        let bytes = extracted.guidelines[pdk].encode_to_vec();
        if let Err(error) = write_proto(path, &bytes) {
            let _ = writeln!(stderr, "{}: {error}", path.display());
            return 1;
        }
    }

    for (check, path) in &out_opt_outs {
        let bytes = opt_out_message(&extracted, check).encode_to_vec();
        if let Err(error) = write_proto(path, &bytes) {
            let _ = writeln!(stderr, "{}: {error}", path.display());
            return 1;
        }
    }

    0
}
