// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The top-level tab view CLI: composes titled HTML view fragments into a
//! single self-contained HTML page (with Alpine supplied once) or, with
//! `--fragment`, the tab view fragment alone (`tab_view::USAGE`).
//!
//! Relative paths resolve against `BUILD_WORKING_DIRECTORY` when invoked via
//! `bazel run`.

use std::env;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tab_view::Tab;

struct OpenedInput {
    title: String,
    path: PathBuf,
    meta: fs::Metadata,
    _file: fs::File,
    contents: String,
}

/// Resolves `path` against `BUILD_WORKING_DIRECTORY` when relative and running
/// under `bazel run`.
fn resolve(path: &Path) -> PathBuf {
    match env::var_os("BUILD_WORKING_DIRECTORY") {
        Some(directory) if !directory.is_empty() && path.is_relative() => {
            Path::new(&directory).join(path)
        }
        _ => path.to_path_buf(),
    }
}

fn same_file(input: &OpenedInput, output: &Path, out_meta: &fs::Metadata) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = output;
        Ok(input.meta.dev() == out_meta.dev() && input.meta.ino() == out_meta.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = out_meta;
        Ok(fs::canonicalize(&input.path)? == fs::canonicalize(output)?)
    }
}

fn reject_same_output(
    inputs: &[OpenedInput],
    output: &Path,
    out_meta: &fs::Metadata,
) -> Result<(), String> {
    for input in inputs {
        if same_file(input, output, out_meta)
            .map_err(|error| format!("{}: {error}", output.display()))?
        {
            return Err(format!(
                "{}: refusing to overwrite input fragment {}",
                output.display(),
                input.path.display()
            ));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("tab_view: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let arguments = tab_view::parse(env::args_os().skip(1))
        .map_err(|error| format!("{error}\n{}", tab_view::USAGE))?;
    let output = resolve(&arguments.output);

    let mut opened = Vec::with_capacity(arguments.tabs.len());
    for tab in &arguments.tabs {
        let path = resolve(&tab.path);
        let mut file =
            fs::File::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let meta = file
            .metadata()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let mut contents = String::new();
        file.read_to_string(&mut contents)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        opened.push(OpenedInput {
            title: tab.title.clone(),
            path,
            meta,
            _file: file,
            contents,
        });
    }

    let tabs: Vec<Tab<'_>> = opened
        .iter()
        .map(|input| Tab {
            title: &input.title,
            fragment: &input.contents,
        })
        .collect();
    let html = tab_view::render(
        &tabs,
        arguments.title.as_deref(),
        arguments.fragment,
        &arguments.options,
    )?;

    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }

    // Open without truncating, verify the opened handle's identity against all
    // still-open input handles, then truncate and write through that same
    // handle to avoid a path-to-write TOCTOU window.
    let mut out_file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&output)
        .map_err(|error| format!("{}: {error}", output.display()))?;
    let out_meta = out_file
        .metadata()
        .map_err(|error| format!("{}: {error}", output.display()))?;
    reject_same_output(&opened, &output, &out_meta)?;
    out_file
        .set_len(0)
        .map_err(|error| format!("{}: {error}", output.display()))?;
    out_file
        .write_all(html.as_bytes())
        .map_err(|error| format!("{}: {error}", output.display()))
}
