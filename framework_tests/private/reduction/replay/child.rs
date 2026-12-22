// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Private adapter for the ordinary splice action. Replace only selected
//! children, before the parent is assembled, hashed and checked. Each
//! change stays in a disposable copy of that child's BlockUnderTest.

use std::{collections::BTreeSet, env, fs, path::PathBuf, process::Command};

use buffa::Message;
use dut_rust_proto::ledare::dut::BlockUnderTest;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn main() {
    let runfiles = runfiles::Runfiles::create().unwrap();
    let binary = runfiles::rlocation!(runfiles, env!("ORIGINAL_SPLICE")).unwrap();
    let mut fields: BTreeSet<_> = env!("RC_FIELDS").split(',').collect();
    let dir = Scratch(sim_driver::temporary_in(&env::temp_dir()).unwrap());
    let mut command = Command::new(binary);
    for (i, arg) in env::args().skip(1).enumerate() {
        if let Some(value) = arg.strip_prefix("--child=") {
            let mut parts = value.splitn(4, '|');
            let field = parts.next().unwrap();
            if fields.remove(field) {
                assert_eq!(parts.next(), Some("extracted"));
                let target = parts.next().unwrap();
                let input = parts.next().unwrap();
                let mut block: BlockUnderTest =
                    build_decode::decode(&fs::read(input).unwrap()).unwrap();
                assert!(block.report.lvs.is_set());
                // Splice keeps the parent's table and ignores child coupling tables.
                trial::reduce(&mut block, false, trial::Level::Default, &BTreeSet::new());
                let path = dir.0.join(format!("{i}.binpb"));
                fs::write(&path, block.encode_to_vec()).unwrap();
                command.arg(format!(
                    "--child={field}|extracted|{target}|{}",
                    path.to_str().unwrap()
                ));
                continue;
            }
        }
        command.arg(arg);
    }
    assert!(fields.is_empty(), "no such child input: {fields:?}");
    assert!(command.status().unwrap().success());
}
