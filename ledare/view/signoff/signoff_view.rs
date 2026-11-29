// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI binary for Ledare's interactive sign-off view.
//!
//! ```text
//! signoff_view --table=<signoff_data.binpb> --pdk=<pdk> --output=<page.html>
//!     [--layout=<gds_view_fragment.html>] [--fragment]
//!     [--id=<id>] [--height=<px>] [--probe-group=<group>]
//! ```

use std::path::Path;
use std::process::ExitCode;

use buffa::Message;
use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;
use signoff_view::USAGE;
use signoff_view::html::Options;

const VALUED: &[&str] = &[
    "--table",
    "--pdk",
    "--output",
    "--layout",
    "--id",
    "--height",
    "--probe-group",
];

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("signoff_view: {why}");
            ExitCode::FAILURE
        }
    }
}

fn write(path: &str, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| format!("{path}: {error}"))?;
    }
    std::fs::write(path, bytes).map_err(|error| format!("{path}: {error}"))
}

fn run() -> Result<(), String> {
    let mut given: Vec<(String, String)> = Vec::new();
    let mut fragment = false;
    for argument in std::env::args().skip(1) {
        if argument == "--fragment" {
            fragment = true;
            continue;
        }
        match argument.split_once('=') {
            Some((flag, value)) if VALUED.contains(&flag) => {
                given.push((flag.to_owned(), value.to_owned()));
            }
            _ => return Err(format!("{argument}: unknown argument\n{USAGE}")),
        }
    }
    let optional = |flag: &str| -> Result<Option<&str>, String> {
        let matched: Vec<&str> = given
            .iter()
            .filter(|(name, _)| name == flag)
            .map(|(_, value)| value.as_str())
            .collect();
        match matched.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(one)),
            _ => Err(format!("{flag} is given twice")),
        }
    };
    let one = |flag: &str| -> Result<&str, String> {
        optional(flag)?.ok_or_else(|| format!("{flag} is required\n{USAGE}"))
    };

    let table_path = one("--table")?;
    let pdk = one("--pdk")?;
    let output_path = one("--output")?;

    let mut options = Options::default();
    if let Some(layout_path) = optional("--layout")? {
        let layout = std::fs::read_to_string(layout_path)
            .map_err(|error| format!("{layout_path}: {error}"))?;
        options.layout = Some(layout);
    }
    if let Some(id) = optional("--id")? {
        options.id = Some(id.to_owned());
    }
    if let Some(height) = optional("--height")? {
        options.height = Some(
            height
                .parse()
                .ok()
                .filter(|&h: &u32| h > 0)
                .ok_or_else(|| format!("--height={height}: a height is a positive integer"))?,
        );
    }
    if let Some(group) = optional("--probe-group")? {
        options.probe_group = Some(group.to_owned());
    }

    let bytes = std::fs::read(table_path).map_err(|error| format!("{table_path}: {error}"))?;
    let table = SignoffTable::decode_from_slice(&bytes)
        .map_err(|error| format!("{table_path}: {error}"))?;
    let rendered = signoff_view::render(&table, pdk, &options, fragment)?;
    write(output_path, rendered.as_bytes())
}
