// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds that the `FillConfig` example in `docs/pdks.md` compiles with
//! `binary_proto`, decodes as a `FillConfig`, and passes `fill::validate_config`.

use buffa::Message;
use config_rust_proto::ledare::toolbox::fill::FillConfig;
use runfiles::Runfiles;

#[test]
fn pdks_doc_fill_config_example_compiles_and_validates() {
    let runfiles = Runfiles::create().expect("runfiles");
    let rlocation = std::env::var("DOC_EXAMPLE_BINPB").expect("DOC_EXAMPLE_BINPB");
    let path = runfiles::rlocation!(runfiles, &rlocation).expect("resolve DOC_EXAMPLE_BINPB");
    let bytes = std::fs::read(&path).expect("read compiled doc example binpb");
    let config = FillConfig::decode_from_slice(&bytes).expect("decode doc example FillConfig");
    fill::validate_config(&config).expect("docs/pdks.md FillConfig example must validate");
}
