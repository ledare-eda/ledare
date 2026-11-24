//! Writes a view of a GDS file, one HTML page, or with `--fragment` the
//! view alone, for another page to embed (ledare/layout/view).
//!
//! Usage: gds_view <file.gds> --output=<page.html>
//! [--layer-properties=<file.lyp>] [--pdk-descriptor=<pdk.binpb>
//! [--pdk-root=<dir>]] [--fragment] [--id=<id>] [--height=<px>]
//! [--style=klayout]
//!
//! Relative paths are relative to where `bazel run` was invoked.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `path` where `bazel run` was invoked, if it is relative and the program
/// runs under it.
fn resolve(path: &Path) -> PathBuf {
    match std::env::var_os("BUILD_WORKING_DIRECTORY") {
        Some(directory) if path.is_relative() => Path::new(&directory).join(path),
        _ => path.to_path_buf(),
    }
}

fn main() -> ExitCode {
    let arguments = match gds_view::parse(std::env::args().skip(1)) {
        Ok(arguments) => arguments,
        Err(error) => {
            eprintln!("gds_view: {error}\n{}", gds_view::USAGE);
            return ExitCode::from(2);
        }
    };
    let input = resolve(&arguments.input);
    let output = resolve(&arguments.output);
    let bytes = match std::fs::read(&input) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("gds_view: {}: {error}", input.display());
            return ExitCode::FAILURE;
        }
    };
    let pdk = match arguments.pdk_descriptor.as_deref().map(resolve) {
        None => None,
        Some(path) => match std::fs::read(&path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| gds_view::PdkLayers::read(&bytes))
        {
            Ok(pdk) => Some(pdk),
            Err(error) => {
                eprintln!("gds_view: {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        },
    };
    // The .lyp given, or the one that the descriptor names under the
    // PDK's root, as the render reads it.
    let lyp_path = arguments
        .layer_properties
        .as_deref()
        .map(resolve)
        .or_else(|| {
            let root = arguments.pdk_root.as_deref()?;
            let pdk = pdk.as_ref()?;
            Some(resolve(root).join(&pdk.layer_properties))
        });
    let layer_properties = match lyp_path {
        None => None,
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(error) => {
                eprintln!("gds_view: {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        },
    };
    let view = match gds_view::view(
        &bytes,
        &input,
        layer_properties.as_deref(),
        pdk.as_ref(),
        arguments.fragment,
        &arguments.options,
    ) {
        Ok(view) => view,
        Err(error) => {
            eprintln!("gds_view: {}: {error}", input.display());
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = std::fs::write(&output, &view) {
        eprintln!("gds_view: {}: {error}", output.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
