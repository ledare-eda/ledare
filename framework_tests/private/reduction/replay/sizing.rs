// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A private replacement for the DUT action in the comparison pool only.
//! Always run the real action first, including its checks and annotations.
//! The regular extraction, block, spec pool and sign-off reports are inputs
//! or independent targets. None takes a file from this experiment.

use std::{env, fs, process::Command};

use buffa::Message;
use dut_rust_proto::ledare::dut::BlockUnderTest;
use simulations_rust_proto::ledare::sim::StageSimulations;

fn plan(path: impl AsRef<std::path::Path>) -> StageSimulations {
    build_decode::decode(&fs::read(path).unwrap()).unwrap()
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if let [option, original, reduced] = args.as_slice()
        && option == "--verify-observations"
    {
        // The extracted plans are authoritative. Recheck the measurement
        // locations here even if their paths differ from the schematic's.
        let held = observations::locate(&plan(original), None);
        assert_eq!(held, observations::locate(&plan(reduced), None));
        println!("{} observed wire nodes verified", held.nodes.len());
        return;
    }
    let mut paths = args.iter().filter_map(|s| s.strip_prefix("--out="));
    let out = paths.next().unwrap();
    assert!(paths.next().is_none());
    assert!(args.iter().any(|a| a.starts_with("--extraction=")));
    let files = runfiles::Runfiles::create().unwrap();
    let binary = runfiles::rlocation!(files, env!("ORIGINAL_DUT")).unwrap();
    assert!(Command::new(binary).args(&args).status().unwrap().success());
    let mut block: BlockUnderTest = build_decode::decode(&fs::read(out).unwrap()).unwrap();

    let coupling = !args.iter().any(|a| a == "--no-coupling");
    let level = if option_env!("AGGRESSIVE").is_some() {
        trial::Level::Aggressive
    } else {
        trial::Level::Default
    };
    if let Some(name) = option_env!("SCHEMATIC_PLAN") {
        let schematic = plan(runfiles::rlocation!(files, name).unwrap());
        let before = observations::locate(&schematic, block.dut.as_option());
        trial::reduce(&mut block, coupling, level, &before.nodes);
        assert_eq!(
            before,
            observations::locate(&schematic, block.dut.as_option())
        );
    } else {
        trial::reduce(&mut block, coupling, level, &Default::default());
    }
    fs::write(out, block.encode_to_vec()).unwrap();
}
