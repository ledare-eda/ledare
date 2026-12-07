// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Section-based command-line and `@<rlocation>` argument-file parser for the
//! sign-off judge.
//!
//! Arguments before the first `--entry=<key>` configure the run as a whole:
//!
//! ```text
//! --pdk-list=<rlocation>        compiled ledare.PdkList (required)
//! --block=<label>               block or variant label (required)
//! --pdk-manifest=<rlocation>    compiled ledare.PdkManifest for DRC/signoff runs
//! --circuit-only                skip entries whose CheckEntry.circuit_mode is false
//! --filter=<expr>               override TESTBRIDGE_TEST_ONLY filter expression
//! ```
//!
//! Each `--entry=<key>` begins a section for that check entry:
//!
//! ```text
//! --entry=<key>
//!   --report=<rlocation>                    report proto file for this entry's run
//!   --listed=<check>|<rlocation>            extracted CheckExceptions (repeatable)
//!   --listed-child=<target>|<check>|<rloc>  placed child's CheckExceptions (repeatable)
//!   --listed-guidelines=<rlocation>         extracted GuidelineDeclines (repeatable)
//!   --transient-figures=<rlocation>         extracted TransientFigures (repeatable)
//!   --estimates=<pdk>|<rlocation>           entry-scoped EstimateReasons (repeatable)
//!   --owns-estimate=<name>                  estimate name owned by this entry (repeatable)
//!   --files=<rlocation>                     DRC output directory containing drc.lyrdb
//!   --signoff-report=<rlocation>            SignoffReport for DRC package guidelines
//!   --pdk-manifest=<rlocation>              entry-level PdkManifest override
//!   --config=<rlocation>                    run configuration file (repeatable): of DRC its
//!                                           judge configuration, ledare.DrcJudgeConfig; of
//!                                           the sign-off tool its ledare.SignoffToolConfig
//!   --decks=<rlocation>                     the drc.Decks that a DRC run read
//!   --pool-check=<kind>                     pool-check report kind (defaults to key)
//! ```

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;

use argument_files::expanded;
use tests_program::files::Raised;

/// Global arguments parsed before the first `--entry=<key>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlobalArgs {
    /// Rlocation of the compiled `ledare.PdkList` `.binpb`.
    pub pdk_list: String,
    /// Block or variant Bazel label.
    pub block: String,
    /// Optional rlocation of the PDK's runfiles `ledare.PdkManifest`.
    pub pdk_manifest: Option<String>,
    /// True for circuit-only sign-off, of a target without a layout.
    pub circuit_only: bool,
    /// Optional explicit `--filter=<expr>` overriding `TESTBRIDGE_TEST_ONLY`.
    pub filter: Option<String>,
}

/// Per-entry section arguments parsed after `--entry=<key>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryArgs {
    /// Check key matching `CheckEntry.key`.
    pub key: String,
    /// Report `.binpb` rlocation, if the run produced one.
    pub report: Option<String>,
    /// Extracted `CheckExceptions` (`<check>|<rlocation>`).
    pub listed: Vec<String>,
    /// Placed children's `CheckExceptions` (`<target>|<check>|<rlocation>`).
    pub listed_child: Vec<String>,
    /// Package-deck `GuidelineDeclines` rlocations.
    pub listed_guidelines: Vec<String>,
    /// Block's own `TransientFigures` rlocations.
    pub transient_figures: Vec<String>,
    /// Entry-scoped `EstimateReasons` (`<pdk>|<rlocation>`).
    pub estimates: Vec<String>,
    /// Estimate names explicitly owned by this entry (for shared sign-off
    /// `EstimateReasons` files, so stale estimates route strictly to their
    /// owning hazard).
    pub owns_estimate: Vec<String>,
    /// DRC files directory rlocation.
    pub files: Option<String>,
    /// Sign-off report rlocation passed alongside DRC for package guidelines.
    pub signoff_report: Option<String>,
    /// Optional per-entry `PdkManifest` override.
    pub pdk_manifest: Option<String>,
    /// Run configuration file rlocations: of a DRC run its judge-only
    /// `ledare.DrcJudgeConfig`, of the sign-off tool's its
    /// `ledare.SignoffToolConfig`.
    pub config: Vec<String>,
    /// Of a DRC run, its compiled `drc.Decks` `.binpb`, which the run read.
    pub decks: Option<String>,
    /// Explicit pool-check report kind (defaults to `key` when `None`).
    pub pool_check: Option<String>,
}

/// Complete parsed command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedArgs {
    pub global: GlobalArgs,
    pub entries: Vec<EntryArgs>,
}

impl ParsedArgs {
    /// Looks up an entry section by its key.
    pub fn entry(&self, key: &str) -> Option<&EntryArgs> {
        self.entries.iter().find(|entry| entry.key == key)
    }
}

/// Why parsing the command line failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseFailure {
    /// Invalid usage or malformed flag (exit status 2).
    Usage(String),
    /// An `@<rlocation>` argument file could not be resolved in runfiles (exit
    /// status 1, matching `tests_program::command_line`).
    Raised(Raised),
}

/// Expands `@<rlocation>` argument files and parses the judge's arguments.
pub fn parse_os(argv: &[OsString]) -> Result<ParsedArgs, ParseFailure> {
    let mut given = Vec::with_capacity(argv.len());
    for arg in argv {
        match arg.to_str() {
            Some(text) => given.push(text.to_owned()),
            None => {
                return Err(ParseFailure::Usage(format!(
                    "an argument isn't UTF-8: {:?}",
                    arg.to_string_lossy()
                )));
            }
        }
    }
    if given.iter().any(|arg| arg == "@") {
        return Err(ParseFailure::Usage(
            "@ names no file of arguments: give its path, @<rlocation>".to_owned(),
        ));
    }
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for arg in &given {
        if let Some(rlocation) = arg.strip_prefix('@') {
            match report_files::runfile(rlocation) {
                Ok(path) => files.push((rlocation.to_owned(), path)),
                Err(error) => return Err(ParseFailure::Raised(error.into())),
            }
        }
    }
    let find = |rlocation: &str| {
        files
            .iter()
            .find(|(named, _)| named == rlocation)
            .map(|(_, path)| path.clone())
    };
    let expanded_args = expanded(&given, &find).map_err(ParseFailure::Usage)?;
    if let Some(nested) = expanded_args.iter().find(|arg| arg.starts_with('@')) {
        return Err(ParseFailure::Usage(format!(
            "{nested}: a file of arguments names no other in this program"
        )));
    }
    parse_slice(&expanded_args).map_err(ParseFailure::Usage)
}

/// Parses already-expanded arguments into global and per-entry sections.
pub fn parse_slice(args: &[String]) -> Result<ParsedArgs, String> {
    let mut parsed = ParsedArgs::default();
    let mut seen_entries: HashSet<String> = HashSet::new();
    let mut current: Option<EntryArgs> = None;

    for arg in args {
        if arg == "-h" || arg == "--help" {
            return Err(format!("unrecognized argument: {arg}"));
        }
        if arg == "--circuit-only" {
            if current.is_some() {
                return Err("--circuit-only must appear before any --entry".to_owned());
            }
            parsed.global.circuit_only = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!(
                "unrecognized argument {arg:?}: expected --option=value"
            ));
        };
        if flag == "--entry" {
            if value.is_empty() {
                return Err("--entry= names no check key".to_owned());
            }
            if !seen_entries.insert(value.to_owned()) {
                return Err(format!("--entry names {value} twice"));
            }
            if let Some(finished) = current.take() {
                parsed.entries.push(finished);
            }
            current = Some(EntryArgs {
                key: value.to_owned(),
                ..EntryArgs::default()
            });
            continue;
        }
        match current.as_mut() {
            None => parse_global_flag(&mut parsed.global, flag, value, arg)?,
            Some(entry) => parse_entry_flag(entry, flag, value, arg)?,
        }
    }

    if let Some(finished) = current.take() {
        parsed.entries.push(finished);
    }

    if parsed.global.pdk_list.is_empty() {
        return Err("missing required argument: --pdk-list".to_owned());
    }
    if parsed.global.block.is_empty() {
        return Err("missing required argument: --block".to_owned());
    }

    Ok(parsed)
}

fn non_empty<'a>(flag: &str, value: &'a str) -> Result<&'a str, String> {
    if value.is_empty() {
        return Err(format!("{flag}= requires a non-empty value"));
    }
    Ok(value)
}

fn parse_global_flag(
    global: &mut GlobalArgs,
    flag: &str,
    value: &str,
    raw: &str,
) -> Result<(), String> {
    match flag {
        "--pdk-list" => global.pdk_list = non_empty(flag, value)?.to_owned(),
        "--block" => global.block = non_empty(flag, value)?.to_owned(),
        "--pdk-manifest" => global.pdk_manifest = Some(non_empty(flag, value)?.to_owned()),
        "--filter" => global.filter = Some(value.to_owned()),
        "--report"
        | "--listed"
        | "--listed-child"
        | "--listed-guidelines"
        | "--transient-figures"
        | "--estimates"
        | "--owns-estimate"
        | "--files"
        | "--signoff-report"
        | "--config"
        | "--decks"
        | "--pool-check" => {
            return Err(format!("{raw} names no entry: give --entry=<key> first"));
        }
        _ => return Err(format!("unrecognized argument: {raw}")),
    }
    Ok(())
}

fn parse_entry_flag(
    entry: &mut EntryArgs,
    flag: &str,
    value: &str,
    raw: &str,
) -> Result<(), String> {
    match flag {
        "--report" => entry.report = Some(non_empty(flag, value)?.to_owned()),
        "--listed" => entry.listed.push(non_empty(flag, value)?.to_owned()),
        "--listed-child" => entry.listed_child.push(non_empty(flag, value)?.to_owned()),
        "--listed-guidelines" => entry
            .listed_guidelines
            .push(non_empty(flag, value)?.to_owned()),
        "--transient-figures" => entry
            .transient_figures
            .push(non_empty(flag, value)?.to_owned()),
        "--estimates" => entry.estimates.push(non_empty(flag, value)?.to_owned()),
        "--owns-estimate" => entry.owns_estimate.push(non_empty(flag, value)?.to_owned()),
        "--files" => entry.files = Some(non_empty(flag, value)?.to_owned()),
        "--signoff-report" => entry.signoff_report = Some(non_empty(flag, value)?.to_owned()),
        "--pdk-manifest" => entry.pdk_manifest = Some(non_empty(flag, value)?.to_owned()),
        "--config" => entry.config.push(non_empty(flag, value)?.to_owned()),
        "--decks" => entry.decks = Some(non_empty(flag, value)?.to_owned()),
        "--pool-check" => entry.pool_check = Some(non_empty(flag, value)?.to_owned()),
        "--pdk-list" | "--block" | "--filter" => {
            return Err(format!("{flag} must appear before any --entry"));
        }
        _ => return Err(format!("unrecognized argument: {raw}")),
    }
    Ok(())
}
