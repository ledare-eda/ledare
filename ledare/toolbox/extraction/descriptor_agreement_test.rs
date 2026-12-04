// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each PDK's descriptor's Magic rc file of the parasitic extraction,
//! `Verification.extraction_magicrc`, else `magicrc`, which no program reads
//! for the extraction since it reads its tool's configuration, is its
//! extraction tool's configuration's, until the descriptor loses the fields
//! (proposals/pdk_packages.md, step 3).

use buffa::Message;
use config_rust_proto::ledare::toolbox::extraction::ExtractionConfig;
use pdk_rust_proto::ledare::Pdk;

/// The bytes of the file that the variable `<PDK>_<what>` names.
fn read(pdk: &str, what: &str) -> Vec<u8> {
    let variable = format!("{}_{what}", pdk.to_uppercase());
    let path = std::env::var_os(&variable).unwrap_or_else(|| panic!("{variable} is unset"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.to_string_lossy()))
}

#[test]
fn each_descriptor_s_extraction_rc_file_is_its_extraction_tool_s() {
    let pdks = std::env::var("PDKS").expect("PDKS is set");
    let pdks: Vec<&str> = pdks.split(' ').filter(|pdk| !pdk.is_empty()).collect();
    assert!(!pdks.is_empty(), "no PDK to hold");
    for pdk in pdks {
        let descriptor = Pdk::decode_from_slice(&read(pdk, "DESCRIPTOR")).expect("a descriptor");
        let config = ExtractionConfig::decode_from_slice(&read(pdk, "EXTRACTION"))
            .expect("an extraction tool's configuration");
        let verification = &descriptor.verification;
        let named = if verification.extraction_magicrc.is_empty() {
            &verification.magicrc
        } else {
            &verification.extraction_magicrc
        };
        assert!(
            !config.magicrc.is_empty(),
            "{pdk}'s configuration names no magicrc"
        );
        assert_eq!(
            &config.magicrc, named,
            "{pdk}'s extraction tool starts Magic with another rc file than its descriptor names"
        );
    }
}
