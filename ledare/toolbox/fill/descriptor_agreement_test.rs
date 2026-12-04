// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds the `FillConfig` selected by each built-in PDK's `PdkInfo.fill` tool
//! (`PdkLayoutToolInfo.config`) equal to the PDK descriptor's still-retained
//! `Verification.fill` generator (`klayout` or `magic`), validates its path as
//! relative to `PDK_ROOT`, and checks that the referenced generator file is
//! present under `PDK_ROOT` in `PdkInfo.fill.files`.

use buffa::Message;
use config_rust_proto::ledare::toolbox::fill::{FillConfig, fill_config};
use pdk_manifest::LoadedManifest;
use pdk_rust_proto::ledare::{Pdk, fill as pdk_fill};

fn rlocated(rf: &runfiles::Runfiles, env_var: &str) -> std::path::PathBuf {
    let key = std::env::var(env_var).unwrap_or_else(|e| panic!("{env_var} not set: {e}"));
    rf.rlocation(&key)
        .unwrap_or_else(|| panic!("{key} (from {env_var}) is not in runfiles"))
}

#[test]
fn fill_config_matches_descriptor_and_files_exist() {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let pdks = std::env::var("PDKS").expect("PDKS env var");
    let names: Vec<&str> = pdks.split(',').filter(|s| !s.is_empty()).collect();
    assert!(!names.is_empty(), "expected at least one PDK");
    for pdk in names {
        let prefix = pdk.to_uppercase();
        let descriptor_path = rlocated(&rf, &format!("{prefix}_DESCRIPTOR"));
        let config_path = rlocated(&rf, &format!("{prefix}_FILL_CONFIG"));
        let manifest_path = rlocated(&rf, &format!("{prefix}_MANIFEST"));

        let descriptor_bytes = std::fs::read(&descriptor_path).expect("read descriptor");
        let descriptor = Pdk::decode_from_slice(&descriptor_bytes).expect("decode Pdk");
        let config_bytes = std::fs::read(&config_path).expect("read FillConfig");
        let config = FillConfig::decode_from_slice(&config_bytes).expect("decode FillConfig");

        fill::validate_config(&config).unwrap_or_else(|err| {
            panic!("{pdk} ({}): {err}", config_path.display());
        });

        let manifest = LoadedManifest::load(&manifest_path).expect("load runfiles manifest");
        let pdk_root = manifest.root_dir().expect("resolve PDK_ROOT");

        match (&config.generator, &descriptor.verification.fill.generator) {
            (
                Some(fill_config::Generator::Klayout(cfg)),
                Some(pdk_fill::Generator::Klayout(desc)),
            ) => {
                assert_eq!(
                    cfg, desc,
                    "{pdk}: FillConfig.klayout differs from Pdk.verification.fill.klayout"
                );
                let script = pdk_root.join(&cfg.script);
                assert!(
                    script.is_file(),
                    "{pdk}: klayout.script {} missing from PdkInfo.fill.files",
                    script.display()
                );
            }
            (Some(fill_config::Generator::Magic(cfg)), Some(pdk_fill::Generator::Magic(desc))) => {
                assert_eq!(
                    cfg, desc,
                    "{pdk}: FillConfig.magic differs from Pdk.verification.fill.magic"
                );
                let tech = pdk_root.join(&cfg.tech);
                assert!(
                    tech.is_file(),
                    "{pdk}: magic.tech {} missing from PdkInfo.fill.files",
                    tech.display()
                );
            }
            (cfg, desc) => {
                panic!(
                    "{pdk}: FillConfig.generator ({cfg:?}) does not match \
                     Pdk.verification.fill.generator ({desc:?})"
                );
            }
        }
    }
}
