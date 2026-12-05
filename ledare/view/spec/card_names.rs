// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the card by which the spec view names each device of a circuit
//! (fill.rs, `card`): a line `<module> <device> <card>` of each device of
//! each module of `--circuit`, a binary `ledare.Package`, on `--pdk`, a
//! binary `ledare.Pdk`; `-` of a device that it names none of.
//!
//! ```text
//! card_names --circuit=<package.binpb> --pdk=<pdk.binpb>
//! ```
//!
//! card_names_test.py holds them to the cards that the netlister writes.

use std::process::ExitCode;

use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk;
use simulation_rust_proto::ledare::Simulation;

fn run() -> Result<String, String> {
    let mut circuit = None;
    let mut pdk = None;
    let mut simulation = None;
    for argument in std::env::args().skip(1) {
        match argument.split_once('=') {
            Some(("--circuit", path)) => circuit = Some(path.to_string()),
            Some(("--pdk", path)) => pdk = Some(path.to_string()),
            Some(("--simulation", path)) => simulation = Some(path.to_string()),
            _ => return Err(format!("{argument}: unknown argument")),
        }
    }
    let read = |path: Option<String>, flag: &str| -> Result<Vec<u8>, String> {
        let path = path.ok_or_else(|| format!("{flag} is required"))?;
        std::fs::read(&path).map_err(|error| format!("{path}: {error}"))
    };
    let circuit = build_decode::decode::<Package>(&read(circuit, "--circuit")?)
        .map_err(|error| format!("--circuit: {error}"))?;
    let pdk = build_decode::decode::<Pdk>(&read(pdk, "--pdk")?)
        .map_err(|error| format!("--pdk: {error}"))?;
    let simulation = build_decode::decode::<Simulation>(&read(simulation, "--simulation")?)
        .map_err(|error| format!("--simulation: {error}"))?;
    let mut out = String::new();
    for module in &circuit.modules {
        let devices = match &module.body {
            Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => {
                netlist.devices.as_slice()
            }
            _ => &[],
        };
        for device in devices {
            let card = bench_view::fill::card(device, &pdk, &simulation)
                .unwrap_or_else(|| "-".to_string());
            out.push_str(&format!("{} {} {card}\n", module.name, device.name));
        }
    }
    Ok(out)
}

fn main() -> ExitCode {
    match run() {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("card_names: {why}");
            ExitCode::FAILURE
        }
    }
}
