// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Helper binary for `mim_array_scaling_test` that runs under `exec_program`
//! (optimized) to report exact emitted mesh cell counts and final electrical
//! node counts per net for a compiled cell library, circuit package, and PDK
//! descriptor.

use std::path::PathBuf;

use buffa::{DecodeOptions, Message};
use cell_tree::Tree;
use circuit_rust_proto::ledare::Package;
use em_network::{MESH_ASPECT, MESH_SIZE, network_cell_counts};
use pdk_rust_proto::ledare::Pdk;
use signoff_electromigration::{Flat, cell_of, rules};
use tech::Tech;

fn arg_value(args: &[String], flag: &str) -> PathBuf {
    let prefix = format!("{flag}=");
    args.iter()
        .find_map(|a| a.strip_prefix(&prefix))
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("missing required flag {flag}"))
}

fn decode<M: Message>(path: &std::path::Path) -> M {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    DecodeOptions::new()
        .with_unknown_field_limit(usize::MAX)
        .decode_from_slice(&bytes)
        .unwrap_or_else(|e| panic!("decode {}: {e}", path.display()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let descriptor_path = arg_value(&args, "--descriptor");
    let cells_path = arg_value(&args, "--cells");
    let circuit_path = arg_value(&args, "--circuit");

    let pdk: Pdk = decode(&descriptor_path);
    let tech = Tech::new(pdk.clone()).expect("valid PDK tech");
    let package: Package = decode(&circuit_path);
    let cell_bytes = std::fs::read(&cells_path).expect("read cells");
    let library = Tree::decoded(&cell_bytes).expect("decode cell library");
    let tree = Tree::of(library, cell_bytes).expect("build cell tree");

    let flat = Flat::of(&tree, &package).expect("flatten cell");
    let cell = cell_of(&flat, &pdk, &[]).expect("build electromigration cell");
    let net_rules = rules(&tech, &cell.shapes, false).expect("build rules");
    let counts = network_cell_counts(&cell, &net_rules, MESH_SIZE, MESH_ASPECT, None)
        .expect("build networks");
    for (net, emitted_cells, final_nodes) in counts {
        println!("{net}\t{emitted_cells}\t{final_nodes}");
    }
}
