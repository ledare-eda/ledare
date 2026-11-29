// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI binary that collects compiled binary parameter/requirement protos,
//! schema descriptors, `.proto` docstrings, provenance, and variant diffs into
//! binary `ledare.view.parameters.ParametersViewData` without invoking Python.
//!
//! ```text
//! collect_data --manifest=<manifest.binpb> --out=<data.binpb>
//!     [--protoc=<protoc>] [--descriptor-set=<set.binpb> ...]
//!     [--proto-root=<dir> ...] [--proto-file=<file.proto> ...]
//! ```

use std::path::Path;
use std::process::ExitCode;

use buffa::Message as _;
use collect_manifest_rust_proto::ledare::view::parameters::CollectManifest;
use parameters_collect::{USAGE, build_view_data, parse_args, schema::decode_options};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("collect_data: {why}");
            ExitCode::FAILURE
        }
    }
}

fn write_output(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
}

fn run() -> Result<(), String> {
    let args = parse_args(std::env::args().skip(1)).map_err(|error| format!("{error}\n{USAGE}"))?;

    let manifest_bytes = std::fs::read(&args.manifest)
        .map_err(|error| format!("{}: {error}", args.manifest.display()))?;
    let manifest = decode_options()
        .decode_from_slice::<CollectManifest>(&manifest_bytes)
        .map_err(|error| format!("{}: {error}", args.manifest.display()))?;

    let data = build_view_data(
        &manifest,
        &args.descriptor_sets,
        args.protoc.as_deref(),
        &args.proto_roots,
        &args.proto_files,
    )?;
    write_output(&args.out, &data.encode_to_vec())
}
