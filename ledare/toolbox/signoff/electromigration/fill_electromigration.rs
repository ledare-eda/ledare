// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a block's electromigration check configuration: the PDK's own
//! limits, its package's `ledare.Electromigration` file of the tool, filled
//! from the estimates that the pool's planning reads as the block takes
//! them, and then from the tool's own estimates, each a
//! `ledare.EstimatePart` read part, writing a `ledare.ElectromigrationConfig`
//! binary proto (proposals/done/pdk_packages.md, "Step 2's toolbox split",
//! 2.16). A block's sign-off reports run it once a block, as the tool's
//! `block_filler`, in place of the `electromigration` answers set's action.
//!
//! Usage:
//!
//!     fill_electromigration --pdk=<name> --config=<path> --out=<path>
//!         [--planned=<path> ...] [--estimate=<path> ...]
//!         [--taken-estimates=<path>]
//!
//! Shares its filling, derating and taken-estimates reading with
//! `//ledare/pdk:answers_tool` through `//ledare/pdk:planned_estimates_rust`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::PathBuf;

use buffa::{Message, MessageField};
use electromigration_config_rust_proto::ledare::ElectromigrationConfig;
use estimate_part_rust_proto::ledare::EstimatePart;
use pdk_rust_proto::ledare::Electromigration;
pub use planned_estimates::taken_of;
#[cfg(test)]
use planned_estimates::{celsius, columns_of};
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table};

const PROGRAM: &str = "fill_electromigration";

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--pdk", true).nonempty(),
        Option_::stored("--config", true).path(),
        Option_::appended("--planned").path(),
        Option_::appended("--estimate").path(),
        Option_::stored("--taken-estimates", false).path(),
        Option_::stored("--out", true).path(),
    ]
}

/// The block's configuration: `own`, the PDK's limits, filled from
/// `planned`, the estimates that the pool's planning reads, as the block
/// takes them (`declined`, `overrides`), then from `checked`, the tool's own
/// (`planned_estimates::take_electromigration`), with `own` beside them.
pub fn take(
    pdk: &str,
    own: &Electromigration,
    planned: &[EstimatePart],
    checked: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<ElectromigrationConfig, String> {
    let taken =
        planned_estimates::take_electromigration(pdk, own, planned, checked, declined, overrides)?;
    Ok(ElectromigrationConfig {
        own: MessageField::some(own.clone()),
        answers: MessageField::some(taken.answers),
        fills: taken.fills,
        planned: taken.planned,
        ..Default::default()
    })
}

fn run(argv: &[OsString]) -> Result<(), String> {
    let table = Table {
        commands: &[],
        options: &options,
    };
    let parsed = match parse_table(PROGRAM, table, STYLE, argv) {
        Ok(parsed) => parsed,
        Err(refused) => {
            eprint!("{}", refused.printed());
            std::process::exit(2);
        }
    };
    let pdk = parsed.one("--pdk");
    let own_path = PathBuf::from(parsed.path("--config").expect("required --config"));
    let out_path = PathBuf::from(parsed.path("--out").expect("required --out"));
    let paths = |name: &str| -> Vec<PathBuf> {
        parsed.paths(name).into_iter().map(PathBuf::from).collect()
    };
    let own: Electromigration = planned_estimates::decode_strict(
        &own_path,
        &planned_estimates::read_bytes(&own_path)?,
        "Electromigration",
    )?;
    let planned = planned_estimates::parts(pdk, &paths("--planned"))?;
    let checked = planned_estimates::parts(pdk, &paths("--estimate"))?;
    let taken_path = parsed.path("--taken-estimates").map(PathBuf::from);
    let taken_bytes = match &taken_path {
        Some(path) => Some(planned_estimates::read_bytes(path)?),
        None => None,
    };
    let (declined, overrides) = taken_of(taken_path.as_deref(), taken_bytes.as_deref())?;
    let found = take(pdk, &own, &planned, &checked, &declined, &overrides)?;
    std::fs::write(&out_path, found.encode_to_vec())
        .map_err(|e| format!("{}: {e}", out_path.display()))
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let Err(err) = run(&argv) {
        eprintln!("{PROGRAM}: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[path = "fill_electromigration_tests.rs"]
mod tests;
