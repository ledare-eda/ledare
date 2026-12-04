// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI implementation for `exceptions_extract`.
//!
//! Validates a block's exceptions file and extracts deterministic per-check
//! `CheckExceptions`, per-PDK `GuidelineDeclines` and `TransientFigures`, per
//! PDK and kind of estimate `TakenEstimates`, and per PDK and reader
//! `EstimateReasons` binary protos.
//!
//! Accepts `@<argfile>` (direct filesystem paths from Bazel actions, falling
//! back to Bazel runfiles lookup). Options are parsed with `lexopt` strictly as
//! `--flag=value` (no space-separated values, `--`, short options other than
//! `-h`, or argparse negative-number heuristics); `-h` and `--help` print usage
//! and exit 0, and usage errors print `usage:` followed by
//! `exceptions_extract: error:` and exit 2.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use buffa::Message;
use lexopt::Arg;
use list_rust_proto::ledare::PdkList;

use crate::items::py_trim;
use crate::validate::{
    ESTIMATE_KINDS, EstimateSpec, Estimates, PdkChecks, TargetSpec, ValidationContext,
    opt_out_message, parse_and_extract, py_repr,
};

const USAGE: &str = "usage: exceptions_extract [-h] --file=PATH --target=TARGET --reader=SPEC \
                     [--list=SPEC] [--known-pdk=PDK] [--unfinished=PDK] \
                     [--estimate=SPEC] [--estimate-spec=SPEC] [--reader-pdk-estimates=SPEC] \
                     [--estimate-reader=SPEC] \
                     [--out-check=SPEC] [--out-guidelines=SPEC] [--out-transient-figures=SPEC] \
                     [--out-estimates=SPEC] [--out-estimate-reasons=SPEC] [--out-opt-out=SPEC]";

fn write_usage_error<W: Write>(stderr: &mut W, message: &str) {
    let clean = message.replace('\n', "\\n").replace('\r', "\\r");
    let _ = writeln!(stderr, "{USAGE}\nexceptions_extract: error: {clean}");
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
                pdk_checks: None,
                pdk_estimates: None,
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

enum ListError {
    Usage(String),
    Io(String),
}

fn parse_lists(
    raw_lists: &[OsString],
    readers: &mut BTreeMap<String, TargetSpec>,
) -> Result<BTreeMap<(String, String), Vec<String>>, ListError> {
    for target_spec in readers.values_mut() {
        target_spec.pdk_checks = Some(BTreeMap::new());
    }
    let mut list_estimates: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for raw in raw_lists {
        let mut parts = raw.as_bytes().splitn(3, |&b| b == b'|');
        let (Some(raw_reader), Some(raw_pdk), Some(raw_path)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(ListError::Usage(format!(
                "--list={} must be <reader>|<pdk>|<path>",
                format_raw_spec(raw)
            )));
        };
        if raw_reader.is_empty() || raw_pdk.is_empty() || raw_path.is_empty() {
            return Err(ListError::Usage(format!(
                "--list={} must be <reader>|<pdk>|<path>",
                format_raw_spec(raw)
            )));
        }
        let reader = std::str::from_utf8(raw_reader).map_err(|_| {
            ListError::Usage(format!(
                "--list: reader is not UTF-8: {:?}",
                OsStr::from_bytes(raw_reader)
            ))
        })?;
        let pdk = std::str::from_utf8(raw_pdk).map_err(|_| {
            ListError::Usage(format!(
                "--list: PDK is not UTF-8: {:?}",
                OsStr::from_bytes(raw_pdk)
            ))
        })?;
        if reader != py_trim(reader) || pdk != py_trim(pdk) {
            return Err(ListError::Usage(format!(
                "--list={}: reader and PDK must be trimmed",
                format_raw_spec(raw)
            )));
        }
        let Some(target_spec) = readers.get_mut(reader) else {
            return Err(ListError::Usage(format!(
                "--list={}: reader {} is not among --reader targets",
                format_raw_spec(raw),
                py_repr(reader)
            )));
        };
        if !target_spec.processes.iter().any(|p| p == pdk) {
            return Err(ListError::Usage(format!(
                "--list={}: PDK {} is not among {}'s processes",
                format_raw_spec(raw),
                py_repr(pdk),
                py_repr(reader)
            )));
        }
        let by_pdk = target_spec.pdk_checks.as_mut().expect("initialized above");
        if by_pdk.contains_key(pdk) {
            return Err(ListError::Usage(format!(
                "--list names ({}, {}) more than once",
                py_repr(reader),
                py_repr(pdk)
            )));
        }
        let path = PathBuf::from(OsStr::from_bytes(raw_path));
        let bytes =
            fs::read(&path).map_err(|err| ListError::Io(format!("{}: {err}", path.display())))?;
        let pdk_list = PdkList::decode_from_slice(&bytes).map_err(|err| {
            ListError::Io(format!(
                "{}: failed to decode PdkList: {err}",
                path.display()
            ))
        })?;
        if !pdk_list.name.is_empty() && pdk_list.name != pdk {
            return Err(ListError::Usage(format!(
                "--list={}: PdkList names {}, not {}",
                format_raw_spec(raw),
                py_repr(&pdk_list.name),
                py_repr(pdk)
            )));
        }
        let pdk_checks = PdkChecks::from_pdk_list(&pdk_list)
            .map_err(|err| ListError::Usage(format!("--list={}: {err}", format_raw_spec(raw))))?;
        by_pdk.insert(pdk.to_string(), pdk_checks);
        list_estimates.insert((reader.to_string(), pdk.to_string()), pdk_list.estimates);
    }
    for (reader, target_spec) in readers.iter() {
        let by_pdk = target_spec.pdk_checks.as_ref().expect("initialized above");
        for pdk in &target_spec.processes {
            if !by_pdk.contains_key(pdk) {
                return Err(ListError::Usage(format!(
                    "missing --list for ({}, {})",
                    py_repr(reader),
                    py_repr(pdk)
                )));
            }
        }
    }
    Ok(list_estimates)
}

/// Ledare's estimates, from either `--estimate` arguments
/// ("<name>|<pdk>,...|<fills>|<figure>,...|<unit>|<plans:0|1>") or
/// `--estimate-spec` ("<name>|<fills>|<figure>,...|<unit>|<plans:0|1>") with
/// per-reader `--reader-pdk-estimates` ("<reader>|<pdk>|<estimate>,..."), and
/// their readers, of `--estimate-reader` arguments ("<reader>|<estimate>,...").
fn parse_estimates(
    raw_estimates: &[String],
    raw_estimate_specs: &[String],
    raw_reader_pdk_estimates: &[String],
    list_estimates: &BTreeMap<(String, String), Vec<String>>,
    raw_readers: &[String],
    readers: &mut BTreeMap<String, TargetSpec>,
) -> Result<Estimates, String> {
    if !raw_estimates.is_empty() && !raw_estimate_specs.is_empty() {
        return Err("--estimate and --estimate-spec may not be combined".to_string());
    }
    if !raw_estimates.is_empty() && !raw_reader_pdk_estimates.is_empty() {
        return Err("--estimate and --reader-pdk-estimates may not be combined".to_string());
    }
    let mut found = Estimates::default();
    for raw in raw_estimates {
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() != 6 || parts[0].is_empty() || parts[1].is_empty() {
            return Err(format!(
                "--estimate={} must be <name>|<pdk>,...|<fills>|<figure>,...|<unit>|<plans:0|1>",
                py_repr(raw)
            ));
        }
        let name = parts[0];
        if found.estimates.contains_key(name) {
            return Err(format!("--estimate names {} more than once", py_repr(name)));
        }
        let flag = format!("--estimate={raw}");
        let fills = parts[2];
        if !matches!(fills, "mismatch" | "stress" | "signoff") {
            return Err(format!(
                "{flag}: fills must be mismatch, stress or signoff, got {}",
                py_repr(fills)
            ));
        }
        let spec = EstimateSpec {
            pdks: parts[1].split(',').map(str::to_string).collect(),
            fills: fills.to_string(),
            figures: if parts[3].is_empty() {
                Vec::new()
            } else {
                parts[3].split(',').map(str::to_string).collect()
            },
            unit: parts[4].to_string(),
            plans: parse_flag01(parts[5], &flag, "plans")?,
        };
        // What a simulation reads is a value of one figure, as its file
        // holds one (`TakenEstimate`).
        if spec.kind().is_some() && (!spec.figures.is_empty() || spec.unit.is_empty()) {
            return Err(format!(
                "{flag}: a simulation reads it, but it isn't of one figure, which a simulation's file holds"
            ));
        }
        found.estimates.insert(name.to_string(), spec);
    }
    for raw in raw_estimate_specs {
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() != 5 || parts[0].is_empty() {
            return Err(format!(
                "--estimate-spec={} must be <name>|<fills>|<figure>,...|<unit>|<plans:0|1>",
                py_repr(raw)
            ));
        }
        let name = parts[0];
        if found.estimates.contains_key(name) {
            return Err(format!(
                "--estimate-spec names {} more than once",
                py_repr(name)
            ));
        }
        let flag = format!("--estimate-spec={raw}");
        let fills = parts[1];
        if !matches!(fills, "mismatch" | "stress" | "signoff") {
            return Err(format!(
                "{flag}: fills must be mismatch, stress or signoff, got {}",
                py_repr(fills)
            ));
        }
        let spec = EstimateSpec {
            pdks: Vec::new(),
            fills: fills.to_string(),
            figures: if parts[2].is_empty() {
                Vec::new()
            } else {
                parts[2].split(',').map(str::to_string).collect()
            },
            unit: parts[3].to_string(),
            plans: parse_flag01(parts[4], &flag, "plans")?,
        };
        if spec.kind().is_some() && (!spec.figures.is_empty() || spec.unit.is_empty()) {
            return Err(format!(
                "{flag}: a simulation reads it, but it isn't of one figure, which a simulation's file holds"
            ));
        }
        found.estimates.insert(name.to_string(), spec);
    }
    if !raw_estimate_specs.is_empty() || !raw_reader_pdk_estimates.is_empty() {
        for target_spec in readers.values_mut() {
            target_spec.pdk_estimates = Some(BTreeMap::new());
        }
        if raw_reader_pdk_estimates.is_empty() {
            for ((reader, pdk), names_vec) in list_estimates {
                let target_spec = readers.get_mut(reader).expect("validated reader");
                let by_pdk = target_spec
                    .pdk_estimates
                    .as_mut()
                    .expect("initialized above");
                let mut names = BTreeSet::new();
                for name in names_vec {
                    if !found.estimates.contains_key(name) {
                        return Err(format!(
                            "--list for ({}, {}): {} is no --estimate-spec",
                            py_repr(reader),
                            py_repr(pdk),
                            py_repr(name)
                        ));
                    }
                    names.insert(name.clone());
                }
                by_pdk.insert(pdk.clone(), names);
            }
        }
        for raw in raw_reader_pdk_estimates {
            let parts: Vec<&str> = raw.split('|').collect();
            if parts.len() != 3 || parts[0].is_empty() || parts[1].is_empty() {
                return Err(format!(
                    "--reader-pdk-estimates={} must be <reader>|<pdk>|<estimate>,...",
                    py_repr(raw)
                ));
            }
            let (reader, pdk, raw_names) = (parts[0], parts[1], parts[2]);
            let Some(target_spec) = readers.get_mut(reader) else {
                return Err(format!(
                    "--reader-pdk-estimates={}: reader {} is not among --reader targets",
                    py_repr(raw),
                    py_repr(reader)
                ));
            };
            if pdk != py_trim(pdk) {
                return Err(format!(
                    "--reader-pdk-estimates={}: PDK {} is not trimmed",
                    py_repr(raw),
                    py_repr(pdk)
                ));
            }
            let by_pdk = target_spec
                .pdk_estimates
                .as_mut()
                .expect("initialized above");
            if by_pdk.contains_key(pdk) {
                return Err(format!(
                    "--reader-pdk-estimates names ({}, {}) more than once",
                    py_repr(reader),
                    py_repr(pdk)
                ));
            }
            let mut names = BTreeSet::new();
            if !raw_names.is_empty() {
                for name in raw_names.split(',') {
                    if name.is_empty() {
                        return Err(format!(
                            "--reader-pdk-estimates={}: empty estimate name in {}",
                            py_repr(raw),
                            py_repr(raw_names)
                        ));
                    }
                    if !found.estimates.contains_key(name) {
                        return Err(format!(
                            "--reader-pdk-estimates={}: {} is no --estimate-spec",
                            py_repr(raw),
                            py_repr(name)
                        ));
                    }
                    names.insert(name.to_string());
                }
            }
            by_pdk.insert(pdk.to_string(), names);
        }
    }
    for raw in raw_readers {
        let Some((reader, names)) = raw.split_once('|') else {
            return Err(format!(
                "--estimate-reader={} must be <reader>|<estimate>,...",
                py_repr(raw)
            ));
        };
        if reader.is_empty() {
            return Err(format!(
                "--estimate-reader={} must be <reader>|<estimate>,...",
                py_repr(raw)
            ));
        }
        if found.readers.contains_key(reader) {
            return Err(format!(
                "--estimate-reader names {} more than once",
                py_repr(reader)
            ));
        }
        let mut reads = BTreeSet::new();
        for name in names.split(',').filter(|name| !name.is_empty()) {
            if !found.estimates.contains_key(name) {
                return Err(format!(
                    "--estimate-reader={}: {} is no --estimate",
                    py_repr(raw),
                    py_repr(name)
                ));
            }
            reads.insert(name.to_string());
        }
        found.readers.insert(reader.to_string(), reads);
    }
    Ok(found)
}

fn format_raw_spec(raw: &OsStr) -> String {
    match raw.to_str() {
        Some(text) => py_repr(text),
        None => format!("{raw:?}"),
    }
}

fn parse_out_checks(raw_outputs: &[OsString]) -> Result<Vec<(String, String, PathBuf)>, String> {
    parse_out_pdk_key_file(raw_outputs, "--out-check", "check")
}

/// Outputs of `flag`, each "<pdk>|<key>|<path>", where `key` names what
/// the second field is.
fn parse_out_pdk_key_file(
    raw_outputs: &[OsString],
    flag: &str,
    key: &str,
) -> Result<Vec<(String, String, PathBuf)>, String> {
    let mut outputs = Vec::with_capacity(raw_outputs.len());
    for raw in raw_outputs {
        let mut parts = raw.as_bytes().splitn(3, |&b| b == b'|');
        let (Some(raw_pdk), Some(raw_check), Some(raw_path)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(format!(
                "{flag}={} must be <pdk>|<{key}>|<path>",
                format_raw_spec(raw)
            ));
        };
        if raw_pdk.is_empty() || raw_check.is_empty() || raw_path.is_empty() {
            return Err(format!(
                "{flag}={} must be <pdk>|<{key}>|<path>",
                format_raw_spec(raw)
            ));
        }
        let pdk = std::str::from_utf8(raw_pdk)
            .map_err(|_| format!("{flag}: PDK is not UTF-8: {:?}", OsStr::from_bytes(raw_pdk)))?;
        let check = std::str::from_utf8(raw_check).map_err(|_| {
            format!(
                "{flag}: {key} is not UTF-8: {:?}",
                OsStr::from_bytes(raw_check)
            )
        })?;
        outputs.push((
            pdk.to_string(),
            check.to_string(),
            PathBuf::from(OsStr::from_bytes(raw_path)),
        ));
    }
    Ok(outputs)
}

fn parse_out_pdk_file(
    raw_outputs: &[OsString],
    flag: &str,
) -> Result<Vec<(String, PathBuf)>, String> {
    let mut outputs = Vec::with_capacity(raw_outputs.len());
    for raw in raw_outputs {
        let mut parts = raw.as_bytes().splitn(2, |&b| b == b'|');
        let (Some(raw_pdk), Some(raw_path)) = (parts.next(), parts.next()) else {
            return Err(format!(
                "{flag}={} must be <pdk>|<path>",
                format_raw_spec(raw)
            ));
        };
        if raw_pdk.is_empty() || raw_path.is_empty() {
            return Err(format!(
                "{flag}={} must be <pdk>|<path>",
                format_raw_spec(raw)
            ));
        }
        let pdk = std::str::from_utf8(raw_pdk)
            .map_err(|_| format!("{flag}: PDK is not UTF-8: {:?}", OsStr::from_bytes(raw_pdk)))?;
        outputs.push((pdk.to_string(), PathBuf::from(OsStr::from_bytes(raw_path))));
    }
    Ok(outputs)
}

fn parse_out_opt_outs(raw_outputs: &[OsString]) -> Result<Vec<(String, PathBuf)>, String> {
    let mut outputs = Vec::with_capacity(raw_outputs.len());
    for raw in raw_outputs {
        let mut parts = raw.as_bytes().splitn(2, |&b| b == b'|');
        let (Some(raw_check), Some(raw_path)) = (parts.next(), parts.next()) else {
            return Err(format!(
                "--out-opt-out={} must be <check>|<path>",
                format_raw_spec(raw)
            ));
        };
        if raw_check.is_empty() || raw_path.is_empty() {
            return Err(format!(
                "--out-opt-out={} must be <check>|<path>",
                format_raw_spec(raw)
            ));
        }
        let check = std::str::from_utf8(raw_check).map_err(|_| {
            format!(
                "--out-opt-out: check is not UTF-8: {:?}",
                OsStr::from_bytes(raw_check)
            )
        })?;
        outputs.push((
            check.to_string(),
            PathBuf::from(OsStr::from_bytes(raw_path)),
        ));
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

fn expand_argv(argv: &[OsString]) -> Result<Vec<OsString>, String> {
    let mut resolved = Vec::new();
    let mut rf: Option<runfiles::Runfiles> = None;
    for arg in argv {
        let bytes = arg.as_bytes();
        if bytes == b"@" {
            return Err("@ names no file of arguments: give its path, @<path>".to_string());
        }
        let Some(ref_bytes) = bytes.strip_prefix(b"@") else {
            resolved.push(arg.clone());
            continue;
        };
        let direct = Path::new(OsStr::from_bytes(ref_bytes));
        let path = if direct.exists() {
            direct.to_path_buf()
        } else {
            let located = std::str::from_utf8(ref_bytes).ok().and_then(|ref_path| {
                if rf.is_none() {
                    rf = runfiles::Runfiles::create().ok();
                }
                rf.as_ref()
                    .and_then(|files| locate_runfile(files, ref_path))
            });
            match located {
                Some(p) => p,
                None => return Err(format!("{direct:?} is not in the runfiles")),
            }
        };
        let contents = fs::read_to_string(&path).map_err(|err| format!("{path:?}: {err}"))?;
        resolved.extend(
            split_lines_like_python(&contents)
                .into_iter()
                .map(OsString::from),
        );
    }
    Ok(resolved)
}

#[derive(Default)]
struct RawArgs {
    file: Option<PathBuf>,
    target: Option<String>,
    readers: Vec<String>,
    lists: Vec<OsString>,
    known_pdks: Vec<String>,
    unfinished: Vec<String>,
    out_checks: Vec<OsString>,
    out_guidelines: Vec<OsString>,
    out_transient_figures: Vec<OsString>,
    estimates: Vec<String>,
    estimate_specs: Vec<String>,
    reader_pdk_estimates: Vec<String>,
    estimate_readers: Vec<String>,
    out_estimates: Vec<OsString>,
    out_estimate_reasons: Vec<OsString>,
    out_opt_outs: Vec<OsString>,
}

enum ParseOutcome {
    Parsed(Box<RawArgs>),
    Help,
}

fn next_is_double_dash(parser: &mut lexopt::Parser) -> bool {
    parser
        .try_raw_args()
        .and_then(|raw| raw.peek().map(|arg| arg == "--"))
        .unwrap_or(false)
}

fn require_utf8(flag: &str, raw: OsString) -> Result<String, String> {
    raw.into_string()
        .map_err(|raw| format!("{flag} value is not UTF-8: {raw:?}"))
}

fn parse_cli_args(args: &[OsString]) -> Result<ParseOutcome, String> {
    let mut parsed = RawArgs::default();
    let mut parser = lexopt::Parser::from_args(args);
    loop {
        if next_is_double_dash(&mut parser) {
            return Err("unexpected argument \"--\"".to_string());
        }
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Short('h'))) | Ok(Some(Arg::Long("help"))) => {
                if parser.optional_value().is_some() {
                    return Err("-h/--help does not take a value".to_string());
                }
                return Ok(ParseOutcome::Help);
            }
            Ok(Some(Arg::Long(long_name))) => {
                let flag = match long_name {
                    "file" => "--file",
                    "target" => "--target",
                    "reader" => "--reader",
                    "list" => "--list",
                    "known-pdk" => "--known-pdk",
                    "unfinished" => "--unfinished",
                    "out-check" => "--out-check",
                    "out-guidelines" => "--out-guidelines",
                    "out-transient-figures" => "--out-transient-figures",
                    "estimate" => "--estimate",
                    "estimate-spec" => "--estimate-spec",
                    "reader-pdk-estimates" => "--reader-pdk-estimates",
                    "estimate-reader" => "--estimate-reader",
                    "out-estimates" => "--out-estimates",
                    "out-estimate-reasons" => "--out-estimate-reasons",
                    "out-opt-out" => "--out-opt-out",
                    other => {
                        return Err(format!("unexpected option {:?}", format!("--{other}")));
                    }
                };
                let Some(raw_value) = parser.optional_value() else {
                    return Err(format!("{flag} requires {flag}=<value>"));
                };
                match flag {
                    "--file" => parsed.file = Some(PathBuf::from(raw_value)),
                    "--list" => parsed.lists.push(raw_value),
                    "--out-check" => parsed.out_checks.push(raw_value),
                    "--out-guidelines" => parsed.out_guidelines.push(raw_value),
                    "--out-transient-figures" => parsed.out_transient_figures.push(raw_value),
                    "--out-estimates" => parsed.out_estimates.push(raw_value),
                    "--out-estimate-reasons" => parsed.out_estimate_reasons.push(raw_value),
                    "--out-opt-out" => parsed.out_opt_outs.push(raw_value),
                    "--estimate" => parsed.estimates.push(require_utf8(flag, raw_value)?),
                    "--estimate-spec" => parsed.estimate_specs.push(require_utf8(flag, raw_value)?),
                    "--reader-pdk-estimates" => parsed
                        .reader_pdk_estimates
                        .push(require_utf8(flag, raw_value)?),
                    "--estimate-reader" => {
                        parsed.estimate_readers.push(require_utf8(flag, raw_value)?)
                    }
                    "--target" => parsed.target = Some(require_utf8(flag, raw_value)?),
                    "--reader" => parsed.readers.push(require_utf8(flag, raw_value)?),
                    "--known-pdk" => parsed.known_pdks.push(require_utf8(flag, raw_value)?),
                    "--unfinished" => parsed.unfinished.push(require_utf8(flag, raw_value)?),
                    _ => unreachable!("known flags handled above"),
                }
            }
            Ok(Some(Arg::Short(ch))) => {
                return Err(format!("unexpected option {:?}", format!("-{ch}")));
            }
            Ok(Some(Arg::Value(raw))) => {
                return Err(format!("unexpected argument {raw:?}"));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    let mut missing = Vec::new();
    if parsed.file.is_none() {
        missing.push("--file");
    }
    if parsed.target.is_none() {
        missing.push("--target");
    }
    if !missing.is_empty() {
        return Err(format!("missing {}", missing.join(", ")));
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

/// Runs the `exceptions_extract` CLI with `argv` (excluding argv[0]), writing
/// diagnostics to `stderr` and returning the process exit code:
/// - `0`: success (or `-h`/`--help`)
/// - `1`: source file read error, validation error, or output write error
/// - `2`: CLI argument or `@argfile` error
pub fn run<W: Write>(argv: &[String], stderr: &mut W) -> i32 {
    let os_args: Vec<OsString> = argv.iter().map(OsString::from).collect();
    run_os(&os_args, stderr)
}

/// Runs the `exceptions_extract` CLI with raw OS arguments (excluding argv[0]).
/// Filesystem paths (`@<argfile>`, `--file`, and the path fields of
/// `--out-check`, `--out-guidelines`, and `--out-opt-out`) are kept as raw
/// `OsStr` bytes; non-UTF-8 data fields exit `2`.
pub fn run_os<W: Write>(argv: &[OsString], stderr: &mut W) -> i32 {
    let expanded = match expand_argv(argv) {
        Ok(args) => args,
        Err(error) => {
            write_usage_error(stderr, &format!("argument file: {error}"));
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
            write_usage_error(stderr, &error);
            return 2;
        }
    };

    let file = raw.file.expect("--file checked");
    let target = raw.target.expect("--target checked");

    let mut readers = match parse_readers(&raw.readers, &target) {
        Ok(readers) => readers,
        Err(error) => {
            write_usage_error(stderr, &error);
            return 2;
        }
    };

    let list_estimates = match parse_lists(&raw.lists, &mut readers) {
        Ok(estimates) => estimates,
        Err(ListError::Usage(error)) => {
            write_usage_error(stderr, &error);
            return 2;
        }
        Err(ListError::Io(error)) => {
            let _ = writeln!(stderr, "{error}");
            return 1;
        }
    };

    let (
        out_checks,
        out_guidelines,
        out_transient_figures,
        estimates,
        out_estimates,
        out_estimate_reasons,
        out_opt_outs,
    ) = match (|| {
        let out_checks = parse_out_checks(&raw.out_checks)?;
        let out_guidelines = parse_out_pdk_file(&raw.out_guidelines, "--out-guidelines")?;
        let out_transient_figures =
            parse_out_pdk_file(&raw.out_transient_figures, "--out-transient-figures")?;
        let estimates = parse_estimates(
            &raw.estimates,
            &raw.estimate_specs,
            &raw.reader_pdk_estimates,
            &list_estimates,
            &raw.estimate_readers,
            &mut readers,
        )?;
        let out_estimates = parse_out_pdk_key_file(&raw.out_estimates, "--out-estimates", "kind")?;
        let out_estimate_reasons = parse_out_pdk_key_file(
            &raw.out_estimate_reasons,
            "--out-estimate-reasons",
            "reader",
        )?;
        let out_opt_outs = parse_out_opt_outs(&raw.out_opt_outs)?;
        Ok::<_, String>((
            out_checks,
            out_guidelines,
            out_transient_figures,
            estimates,
            out_estimates,
            out_estimate_reasons,
            out_opt_outs,
        ))
    })() {
        Ok(values) => values,
        Err(error) => {
            write_usage_error(stderr, &error);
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

    let empty_pdk_checks = BTreeMap::new();
    let source_str = file.to_string_lossy();
    let ctx = ValidationContext {
        source: &source_str,
        target: &target,
        readers: &readers,
        pdk_checks: &empty_pdk_checks,
        known_pdks: known_pdk_set.as_ref(),
        unfinished_pdks: &unfinished_set,
        item_checks: None,
        estimates: Some(&estimates),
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
            write_usage_error(
                stderr,
                &format!(
                    "--out-check requests ({}, {}), which is not in the target's PDKs and checks",
                    py_repr(pdk),
                    py_repr(check)
                ),
            );
            return 2;
        }
    }

    for (pdk, _) in &out_guidelines {
        if !extracted.guidelines.contains_key(pdk) {
            write_usage_error(
                stderr,
                &format!(
                    "--out-guidelines requests {}, which is not in the target's PDKs",
                    py_repr(pdk)
                ),
            );
            return 2;
        }
    }

    for (pdk, _) in &out_transient_figures {
        if !extracted.transient_figures.contains_key(pdk) {
            write_usage_error(
                stderr,
                &format!(
                    "--out-transient-figures requests {}, which is not in the target's PDKs",
                    py_repr(pdk)
                ),
            );
            return 2;
        }
    }

    for (pdk, kind, _) in &out_estimates {
        if !extracted.taken.contains_key(&(pdk.clone(), kind.clone())) {
            write_usage_error(
                stderr,
                &format!(
                    "--out-estimates requests ({}, {}), which is not in the target's PDKs and the kinds of estimates ({})",
                    py_repr(pdk),
                    py_repr(kind),
                    ESTIMATE_KINDS.join(", ")
                ),
            );
            return 2;
        }
    }

    for (pdk, reader, _) in &out_estimate_reasons {
        if !extracted
            .reasons
            .contains_key(&(pdk.clone(), reader.clone()))
        {
            write_usage_error(
                stderr,
                &format!(
                    "--out-estimate-reasons requests ({}, {}), which is not in the target's PDKs and the --estimate-reader readers",
                    py_repr(pdk),
                    py_repr(reader)
                ),
            );
            return 2;
        }
    }

    let target_pdk_checks = readers[&target].pdk_checks.as_ref();
    for (check, _) in &out_opt_outs {
        let is_opt_out = target_pdk_checks
            .is_some_and(|by_pdk| by_pdk.values().any(|pc| pc.is_own_opt_out(check).is_some()));
        if !is_opt_out {
            write_usage_error(
                stderr,
                &format!(
                    "--out-opt-out requests {}, which is not an opt-out check",
                    py_repr(check)
                ),
            );
            return 2;
        }
    }

    let cwd = std::env::current_dir().unwrap_or_default();
    let mut seen_outputs: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut check_unique_output = |path: &Path, owner: String| -> Result<(), String> {
        let normalized = normalize_output_path(&cwd, path);
        if let Some(first) = seen_outputs.insert(normalized, owner.clone()) {
            return Err(format!(
                "output path {} is requested more than once (by {first} and {owner})",
                path.display()
            ));
        }
        Ok(())
    };
    for (pdk, check, path) in &out_checks {
        if let Err(err) = check_unique_output(path, format!("--out-check={pdk}|{check}")) {
            write_usage_error(stderr, &err);
            return 2;
        }
    }
    for (pdk, path) in &out_guidelines {
        if let Err(err) = check_unique_output(path, format!("--out-guidelines={pdk}")) {
            write_usage_error(stderr, &err);
            return 2;
        }
    }
    for (pdk, path) in &out_transient_figures {
        if let Err(err) = check_unique_output(path, format!("--out-transient-figures={pdk}")) {
            write_usage_error(stderr, &err);
            return 2;
        }
    }
    for (pdk, kind, path) in &out_estimates {
        if let Err(err) = check_unique_output(path, format!("--out-estimates={pdk}|{kind}")) {
            write_usage_error(stderr, &err);
            return 2;
        }
    }
    for (pdk, reader, path) in &out_estimate_reasons {
        if let Err(err) =
            check_unique_output(path, format!("--out-estimate-reasons={pdk}|{reader}"))
        {
            write_usage_error(stderr, &err);
            return 2;
        }
    }
    for (check, path) in &out_opt_outs {
        if let Err(err) = check_unique_output(path, format!("--out-opt-out={check}")) {
            write_usage_error(stderr, &err);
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

    for (pdk, path) in &out_transient_figures {
        let bytes = extracted.transient_figures[pdk].encode_to_vec();
        if let Err(error) = write_proto(path, &bytes) {
            let _ = writeln!(stderr, "{}: {error}", path.display());
            return 1;
        }
    }

    for (pdk, kind, path) in &out_estimates {
        let bytes = extracted.taken[&(pdk.clone(), kind.clone())].encode_to_vec();
        if let Err(error) = write_proto(path, &bytes) {
            let _ = writeln!(stderr, "{}: {error}", path.display());
            return 1;
        }
    }

    for (pdk, reader, path) in &out_estimate_reasons {
        let bytes = extracted.reasons[&(pdk.clone(), reader.clone())].encode_to_vec();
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

/// Normalizes an output path lexically against `cwd`: resolves relative paths
/// against `cwd`, drops `.` components, and collapses `..` components.
fn normalize_output_path(cwd: &Path, path: &Path) -> PathBuf {
    use std::path::Component;

    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    normalized.pop();
                } else if !normalized.has_root() {
                    normalized.push(component.as_os_str());
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    if normalized.as_os_str().is_empty() {
        joined
    } else {
        normalized
    }
}
