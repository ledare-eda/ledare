// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI binary for Ledare's interactive Parameters & Requirements view.
//!
//! ```text
//! parameters_view --data=<parameters_view_data.binpb> --output=<page.html>
//!     [--pdk-descriptor=<pdk.binpb>] [--circuit=<schematic_circuit.binpb>]
//!     [--schematic=<block.schi>]
//!     [--child=<field>=<key> ...]
//!     [--module=<key> [--module-circuit=<circuit.binpb>]
//!      [--module-schematic=<block.schi>] [--module-child=<field>=<key> ...] ...]
//!     [--fragment] [--id=<id>] [--height=<px>] [--probe-group=<group>]
//! ```

use std::path::Path;
use std::process::ExitCode;

use buffa::Message;
use parameters_view::USAGE;
use parameters_view::enrich::Enrichment;
use parameters_view_rust_proto::ledare::view::parameters::ParametersViewData;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("parameters_view: {why}");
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
    let args = parameters_view::parse(std::env::args().skip(1))
        .map_err(|error| format!("{error}\n{USAGE}"))?;

    let bytes =
        std::fs::read(&args.data).map_err(|error| format!("{}: {error}", args.data.display()))?;
    let data = ParametersViewData::decode_from_slice(&bytes)
        .map_err(|error| format!("{}: {error}", args.data.display()))?;

    let mut enrichment = Enrichment::default();
    if let Some(pdk_path) = &args.pdk_descriptor {
        let pdk_bytes =
            std::fs::read(pdk_path).map_err(|error| format!("{}: {error}", pdk_path.display()))?;
        enrichment.load_pdk_bytes(&pdk_bytes, &pdk_path.to_string_lossy())?;
    }
    if let Some(circuit_path) = &args.circuit {
        let circuit_bytes = std::fs::read(circuit_path)
            .map_err(|error| format!("{}: {error}", circuit_path.display()))?;
        enrichment.load_circuit_bytes(&circuit_bytes, &circuit_path.to_string_lossy())?;
    }
    if let Some(sch_path) = &args.schematic {
        let text = std::fs::read_to_string(sch_path)
            .map_err(|error| format!("{}: {error}", sch_path.display()))?;
        enrichment.load_schematic(&sch_path.to_string_lossy(), &text);
    }
    for (field, target) in &args.children {
        enrichment.add_root_child(field, target);
    }
    for module in &args.modules {
        if let Some(circuit_path) = &module.circuit {
            let circuit_bytes = std::fs::read(circuit_path)
                .map_err(|error| format!("{}: {error}", circuit_path.display()))?;
            enrichment.load_module_circuit_bytes(
                &module.key,
                &circuit_bytes,
                &circuit_path.to_string_lossy(),
            )?;
        }
        if let Some(sch_path) = &module.schematic {
            let text = std::fs::read_to_string(sch_path)
                .map_err(|error| format!("{}: {error}", sch_path.display()))?;
            enrichment.load_module_schematic(&module.key, &sch_path.to_string_lossy(), &text);
        }
        for (field, target) in &module.children {
            enrichment.add_module_child(&module.key, field, target);
        }
    }

    let rendered = parameters_view::render(&data, &enrichment, &args.options, args.fragment)?;
    write_output(&args.output, rendered.as_bytes())
}
