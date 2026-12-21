// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI binary for Ledare's interactive layout viewer.

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use pdk_rust_proto::ledare::Pdk;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("layout_view: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = layout_view::parse(env::args().skip(1))
        .map_err(|error| format!("{error}\n{}", layout_view::USAGE))?;

    let read_bytes = |path: &Path| -> Result<Vec<u8>, String> {
        fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let read_text = |path: &Path| -> Result<String, String> {
        fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
    };

    let read_source = |path: &Path| -> Result<(String, String), String> {
        let resolved = if path.is_dir() {
            let mut entries: Vec<_> = fs::read_dir(path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("{}: {e}", path.display()))?
                .into_iter()
                .map(|entry| entry.path())
                .collect();
            entries.sort();
            if entries.len() != 1 {
                return Err(format!(
                    "{}: expected one derived source file, found {}",
                    path.display(),
                    entries.len()
                ));
            }
            entries.remove(0)
        } else {
            path.to_path_buf()
        };
        let name = resolved
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = read_text(&resolved)?;
        Ok((name, text))
    };

    let expanded = args.expanded.as_deref().map(read_bytes).transpose()?;
    let rows_initial = args.rows.as_deref().map(read_bytes).transpose()?;
    let rows_lowered = args.lowered_rows.as_deref().map(read_bytes).transpose()?;
    let drawn = args.drawn.as_deref().map(read_bytes).transpose()?;
    let declarations = args.declarations.as_deref().map(read_bytes).transpose()?;
    let rows_statements = args
        .rows_statements
        .as_deref()
        .map(read_bytes)
        .transpose()?;
    let circuit = args.circuit.as_deref().map(read_bytes).transpose()?;
    let cells = args.cells.as_deref().map(read_bytes).transpose()?;
    let gds = args.gds.as_deref().map(read_bytes).transpose()?;
    let pdk_descriptor = args.pdk_descriptor.as_deref().map(read_bytes).transpose()?;
    let physical_interface = args
        .physical_interface
        .as_deref()
        .map(read_bytes)
        .transpose()?;
    let drawing_bindings = args
        .drawing_bindings
        .as_deref()
        .map(read_bytes)
        .transpose()?;
    let interface_report = args
        .interface_report
        .as_deref()
        .map(read_bytes)
        .transpose()?;
    let mut child_interface_bufs: Vec<(String, Vec<u8>)> =
        Vec::with_capacity(args.child_interfaces.len());
    for (name, path) in &args.child_interfaces {
        child_interface_bufs.push((name.clone(), read_bytes(path)?));
    }
    let child_interface_slices: Vec<(&str, &[u8])> = child_interface_bufs
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let source = args.source.as_deref().map(read_source).transpose()?;
    let (source_name, source_text) = match source {
        Some((name, text)) => (name, Some(text)),
        None => (String::new(), None),
    };

    let layer_properties = args
        .layer_properties
        .as_deref()
        .map(read_text)
        .transpose()?;

    let pdk_name = args.pdk_name.clone().unwrap_or_else(|| {
        pdk_descriptor
            .as_deref()
            .and_then(|b| build_decode::decode::<Pdk>(b).ok())
            .map(|p| p.name)
            .unwrap_or_default()
    });
    let path_hint = args
        .expanded
        .as_deref()
        .or(args.gds.as_deref())
        .or(args.physical_interface.as_deref())
        .or(args.interface_report.as_deref())
        .unwrap_or_else(|| Path::new("layout"));
    let title = args.title.clone().unwrap_or_else(|| {
        path_hint
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "layout".to_owned())
    });

    let rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: &title,
            pdk_name: &pdk_name,
            probe_group: args.probe_group.as_deref(),
            expanded: expanded.as_deref(),
            rows_initial: rows_initial.as_deref(),
            rows_lowered: rows_lowered.as_deref(),
            drawn: drawn.as_deref(),
            declarations: declarations.as_deref(),
            rows_statements: rows_statements.as_deref(),
            circuit: circuit.as_deref(),
            cells: cells.as_deref(),
            gds: gds.as_deref(),
            gds_style: "",
            mask_only: args.mask_only,
            source_name: &source_name,
            source_text: source_text.as_deref(),
            pdk_descriptor: pdk_descriptor.as_deref(),
            layer_properties: layer_properties.as_deref(),
            physical_interface: physical_interface.as_deref(),
            drawing_bindings: drawing_bindings.as_deref(),
            interface_report: interface_report.as_deref(),
            child_interfaces: &child_interface_slices,
            private_subcell: args.private_subcell.as_deref(),
            enclosing_wiring_check: args.enclosing_wiring_check.as_deref(),
        },
        path_hint,
        args.fragment,
        &args.options,
    )?;

    let write_out = |path: &Path, text: &str| -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    };

    if let Some(path) = &args.output {
        write_out(path, &rendered.html)?;
    }
    if let Some(path) = &args.summary {
        write_out(path, &rendered.summary)?;
    }
    if let Some(path) = &args.svg {
        let svg_text = layout_view::svg::render(&rendered.scene, args.svg_proportional, 960, 640)?;
        write_out(path, &svg_text)?;
    }
    Ok(())
}
