// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds the `LvsConfig` selected by each built-in PDK's `PdkInfo.lvs` tool
//! (`PdkLayoutToolInfo.config`) equal to the PDK descriptor's still-retained
//! `Verification` LVS fields (`magicrc` and `netgen_setup`), validates both
//! paths as relative to `PDK_ROOT`, and checks that both referenced files are
//! present under `PDK_ROOT` in the tool's `files`.

use buffa::Message;
use config_rust_proto::ledare::toolbox::lvs::LvsConfig;
use pdk_manifest::LoadedManifest;
use pdk_rust_proto::ledare::Pdk;

fn rlocated(rf: &runfiles::Runfiles, env_var: &str) -> std::path::PathBuf {
    let key = std::env::var(env_var).unwrap_or_else(|e| panic!("{env_var} not set: {e}"));
    rf.rlocation(&key)
        .unwrap_or_else(|| panic!("{key} (from {env_var}) is not in runfiles"))
}

#[test]
fn lvs_config_matches_descriptor_and_files_exist() {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let pdks = std::env::var("PDKS").expect("PDKS env var");
    let names: Vec<&str> = pdks.split(',').filter(|s| !s.is_empty()).collect();
    assert!(!names.is_empty(), "expected at least one PDK");
    for pdk in names {
        let prefix = pdk.to_uppercase();
        let descriptor_path = rlocated(&rf, &format!("{prefix}_DESCRIPTOR"));
        let config_path = rlocated(&rf, &format!("{prefix}_LVS_CONFIG"));
        let manifest_path = rlocated(&rf, &format!("{prefix}_MANIFEST"));

        let descriptor_bytes = std::fs::read(&descriptor_path).expect("read descriptor");
        let descriptor = Pdk::decode_from_slice(&descriptor_bytes).expect("decode Pdk");
        let config_bytes = std::fs::read(&config_path).expect("read LvsConfig");
        let config = LvsConfig::decode_from_slice(&config_bytes).expect("decode LvsConfig");

        lvs::relative_pdk_path("magicrc", &config.magicrc).unwrap_or_else(|err| {
            panic!("{pdk} ({}): {err}", config_path.display());
        });
        lvs::relative_pdk_path("netgen_setup", &config.netgen_setup).unwrap_or_else(|err| {
            panic!("{pdk} ({}): {err}", config_path.display());
        });
        assert_eq!(
            config.magicrc, descriptor.verification.magicrc,
            "{pdk}: LvsConfig.magicrc differs from Pdk.verification.magicrc"
        );
        assert_eq!(
            config.netgen_setup, descriptor.verification.netgen_setup,
            "{pdk}: LvsConfig.netgen_setup differs from Pdk.verification.netgen_setup"
        );

        let manifest = LoadedManifest::load(&manifest_path).expect("load runfiles manifest");
        let pdk_root = manifest.root_dir().expect("resolve PDK_ROOT");
        let magicrc = pdk_root.join(&config.magicrc);
        assert!(
            magicrc.is_file(),
            "{pdk}: magicrc {} missing from PdkInfo.lvs.files",
            magicrc.display()
        );
        let netgen_setup = pdk_root.join(&config.netgen_setup);
        assert!(
            netgen_setup.is_file(),
            "{pdk}: netgen_setup {} missing from PdkInfo.lvs.files",
            netgen_setup.display()
        );
    }
}
