// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Command-line parsing for toolbox pool-check programs that read their
//! tool configuration via `--config=<path>` in place of `--answers` and
//! `--signoff`, while leaving `signoff_pool_program` unchanged for the
//! pool checks that have not yet moved (proposals/done/pdk_packages.md,
//! "Step 2's toolbox split", 2.14).

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use ledare_literals::quoted;
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table, refusal_table};
use signoff_pool_program::{Arguments, Takes, Usage};
use signoff_readings::{Class, Raised, of_declared, set_directories};

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

/// Whether `text` is a fill's number as an action writes it: ASCII digits of a `usize`.
fn fill(text: &[u8]) -> Option<usize> {
    if text.is_empty() || !text.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(text).ok()?.parse().ok()
}

/// Parses a toolbox pool-check program's `report` command line with
/// `expected_configs` `--config=<path>` arguments (1 for a single-config check,
/// 2+ for checks taking multiple configs in declaration order), reusing
/// `signoff_pool_program::options(takes)` for every shared flag.
pub fn arguments_with_config(
    program: &str,
    argv: &[OsString],
    takes: Takes,
    expected_configs: usize,
) -> Result<(Arguments, Vec<PathBuf>), Usage> {
    assert!(
        expected_configs >= 1,
        "arguments_with_config requires at least one config file"
    );
    assert!(
        !takes.answers && !takes.signoff,
        "config-based pool checks must not also take --answers or --signoff"
    );
    let options = move |_: &str| {
        let mut opts = signoff_pool_program::options(takes);
        // Place --config right after --pool-answers (or --readings if limits),
        // keeping --circuit first after --block so missing-flag diagnostics
        // remain consistent with signoff_pool_program.
        let config_opt = if expected_configs == 1 {
            Option_::stored("--config", true).path()
        } else {
            Option_::appended("--config").path()
        };
        opts.push(config_opt);
        opts
    };
    let table = Table {
        commands: &["report"],
        options: &options,
    };
    let given = parse_table(program, table, STYLE, argv).map_err(Usage)?;
    let refuse = |words: String| Usage(refusal_table(program, table, STYLE, "report", words));
    let path = |name: &str| given.path(name).map(PathBuf::from);
    let paths =
        |name: &str| -> Vec<PathBuf> { given.paths(name).into_iter().map(PathBuf::from).collect() };
    let part = |name: &str| match given.path(name).map(|v| v.as_bytes()) {
        None | Some(b"given") => Ok(false),
        Some(b"deferred") => Ok(true),
        Some(other) => Err(refuse(format!(
            "{name}={:?} is neither given nor deferred",
            String::from_utf8_lossy(other)
        ))),
    };
    let configs = if expected_configs == 1 {
        vec![path("--config").expect("required --config")]
    } else {
        let found = paths("--config");
        if found.len() != expected_configs {
            return Err(refuse(format!(
                "expected {expected_configs} --config arguments, got {}",
                found.len()
            )));
        }
        found
    };
    let declared: Vec<String> = given
        .all("--model-set")
        .into_iter()
        .map(String::from)
        .collect();
    let mut found = Arguments {
        block: given.one("--block").to_string(),
        circuit: path("--circuit").unwrap_or_default(),
        pdk: given.one("--pdk").to_string(),
        readings: path("--readings").unwrap_or_default(),
        pool_answers: path("--pool-answers").unwrap_or_default(),
        answers: PathBuf::new(),
        cells: path("--cells").unwrap_or_default(),
        report: path("--report").unwrap_or_default(),
        descriptor: path("--descriptor").unwrap_or_default(),
        signoff: None,
        deferred: part("--pool-part")?,
        pool_error: path("--pool-error"),
        pool: path("--pool"),
        channels_deferred: part("--channels-part")?,
        channels: path("--channels"),
        channels_error: path("--channels-error"),
        unrecorded: Vec::new(),
        unrecorded_error: Vec::new(),
        in_process: given.given("--in-process"),
        results: set_directories("simulation-results", &given.paths("--simulation-results"))
            .and_then(|found| of_declared("simulation-results", found, &declared))
            .map_err(refuse)?,
        channel_results: set_directories("channel-results", &given.paths("--channel-results"))
            .and_then(|found| of_declared("channel-results", found, &declared))
            .map_err(refuse)?,
    };
    for value in given.all("--unrecorded") {
        let k = fill(value.as_bytes())
            .ok_or_else(|| refuse(format!("--unrecorded={value:?} isn't a fill's number")))?;
        found.unrecorded.push(k);
    }
    for value in given.paths("--unrecorded-error") {
        let bytes = value.as_bytes();
        let at = bytes.iter().position(|&b| b == b':');
        let (Some(at), Some(k)) = (at, at.and_then(|at| fill(&bytes[..at]))) else {
            return Err(refuse(format!(
                "--unrecorded-error={:?} isn't <fill>:<path>",
                value.to_string_lossy()
            )));
        };
        found.unrecorded_error.push((
            k,
            PathBuf::from(OsString::from_vec(bytes[at + 1..].to_vec())),
        ));
    }
    if found.deferred && found.pool.is_some() {
        return Err(refuse(
            "--pool isn't given with --pool-part=deferred".to_string(),
        ));
    }
    if found.channels_deferred && found.channels.is_some() {
        return Err(refuse(
            "--channels isn't given with --channels-part=deferred".to_string(),
        ));
    }
    if let Some((k, _)) = found
        .unrecorded_error
        .iter()
        .find(|(k, _)| !found.unrecorded.contains(k))
    {
        return Err(refuse(format!(
            "--unrecorded-error={k}:... needs --unrecorded={k}"
        )));
    }
    Ok((found, configs))
}

/// Refuses `found`, the kind that a readings file states
/// (`PoolReadings.kind`, or of the hot carrier check's file
/// `HotCarriersReadings.kind`), unless it is `expected`, the readings that
/// the program reads, its tool's `readings` (proposals/done/pdk_packages.md,
/// "Step 2's toolbox split", What is left to decide, 2): a file of another
/// check's readings, of the same message, would hold nothing that the
/// program reads, and it would pass with nothing checked, which no tool's
/// `readings` can stop where a wrapper of the program hides it; a file of
/// no kind, as one written before readings stated theirs, alike. A
/// ValueError, which fails the action.
pub fn held_kind(expected: &str, found: &str) -> Result<(), Raised> {
    if found == expected {
        return Ok(());
    }
    let words = if found.is_empty() {
        format!(
            "the readings state no kind: the program reads the {} check's readings, \
             which the pools' readings program writes of that kind",
            quoted(expected)
        )
    } else {
        format!(
            "the readings are the {} check's, not the {} check's that the program reads",
            quoted(found),
            quoted(expected)
        )
    };
    Err(Raised::new(Class::ValueError, words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_a_readings_files_kind_to_the_programs() {
        assert_eq!(held_kind("voltages", "voltages"), Ok(()));
        let missing = held_kind("voltages", "").unwrap_err();
        assert_eq!(missing.class, Class::ValueError);
        assert_eq!(
            missing.words,
            "the readings state no kind: the program reads the 'voltages' check's readings, \
             which the pools' readings program writes of that kind"
        );
        let other = held_kind("hot_carriers", "electromigration").unwrap_err();
        assert_eq!(other.class, Class::ValueError);
        assert_eq!(
            other.words,
            "the readings are the 'electromigration' check's, not the 'hot_carriers' check's \
             that the program reads"
        );
    }

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    const ONE: Takes = Takes {
        signoff: false,
        answers: false,
        cells: false,
        channels: false,
        records: true,
        limits: false,
        periods: true,
    };

    #[test]
    fn parses_single_config_and_rejects_missing_or_duplicate() {
        let (args, configs) = arguments_with_config(
            "voltages_report",
            &os(&[
                "report",
                "--block=//t:b",
                "--circuit=c.binpb",
                "--pdk=pdk_a",
                "--descriptor=d.binpb",
                "--readings=r.binpb",
                "--pool-answers=p.binpb",
                "--config=v.binpb",
                "--report=out.binpb",
            ]),
            ONE,
            1,
        )
        .expect("single config parses");
        assert_eq!(args.block, "//t:b");
        assert_eq!(configs, vec![PathBuf::from("v.binpb")]);

        let err = arguments_with_config(
            "voltages_report",
            &os(&[
                "report",
                "--block=//t:b",
                "--circuit=c.binpb",
                "--pdk=pdk_a",
                "--descriptor=d.binpb",
                "--readings=r.binpb",
                "--pool-answers=p.binpb",
                "--report=out.binpb",
            ]),
            ONE,
            1,
        )
        .unwrap_err();
        assert!(err.to_string().contains("missing --config"), "{err}");

        let dup = arguments_with_config(
            "voltages_report",
            &os(&[
                "report",
                "--block=//t:b",
                "--circuit=c.binpb",
                "--pdk=pdk_a",
                "--descriptor=d.binpb",
                "--readings=r.binpb",
                "--pool-answers=p.binpb",
                "--config=a.binpb",
                "--config=b.binpb",
                "--report=out.binpb",
            ]),
            ONE,
            1,
        )
        .unwrap_err();
        assert!(dup.to_string().contains("--config given twice"), "{dup}");
    }

    #[test]
    fn parses_two_configs_in_order_and_rejects_wrong_count() {
        let (_, configs) = arguments_with_config(
            "diode_bias_report",
            &os(&[
                "report",
                "--block=//t:b",
                "--circuit=c.binpb",
                "--pdk=pdk_b",
                "--descriptor=d.binpb",
                "--readings=r.binpb",
                "--pool-answers=p.binpb",
                "--config=diode.binpb",
                "--config=voltages.binpb",
                "--report=out.binpb",
            ]),
            ONE,
            2,
        )
        .expect("two configs parse");
        assert_eq!(
            configs,
            vec![
                PathBuf::from("diode.binpb"),
                PathBuf::from("voltages.binpb")
            ]
        );

        let err = arguments_with_config(
            "diode_bias_report",
            &os(&[
                "report",
                "--block=//t:b",
                "--circuit=c.binpb",
                "--pdk=pdk_b",
                "--descriptor=d.binpb",
                "--readings=r.binpb",
                "--pool-answers=p.binpb",
                "--config=diode.binpb",
                "--report=out.binpb",
            ]),
            ONE,
            2,
        )
        .unwrap_err();
        assert!(
            err.to_string()
                .contains("expected 2 --config arguments, got 1"),
            "{err}"
        );
    }
}
