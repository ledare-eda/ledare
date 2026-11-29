// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the crate's tests share: the fixtures' inputs, the parameters of
//! fixtures/parameters.txtpb and the children `left` and `right`, and a
//! script's outcome with them, as the fixtures' golden file holds one.

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;

use crate::{Inputs, declare, describe};

/// The name that the tests' scripts are given.
pub(crate) const NAME: &str = "test.schi.star";

/// The bytes of the runfile that the environment variable `variable` names.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is in the runfiles"));
    std::fs::read(file).expect("a runfile")
}

/// The fixtures' parameters.
pub(crate) fn parameters() -> DynamicMessage {
    let pool =
        DescriptorPool::decode(&runfile("PROCEDURAL_TEST_DESCRIPTORS")).expect("a descriptor set");
    let mut message = DynamicMessage::new_by_name(
        Arc::new(pool),
        "ledare.procedural_test.ProceduralTestParameters",
    )
    .expect("the fixtures' message");
    message
        .merge(&runfile("PARAMETERS"))
        .expect("the fixtures' parameters");
    message
}

/// The fixtures' children, `left` and `right`.
pub(crate) fn children() -> BTreeMap<String, Package> {
    [("left", "LEFT"), ("right", "RIGHT")]
        .into_iter()
        .map(|(field, variable)| {
            let package = Package::decode_from_slice(&runfile(variable)).expect("a package");
            (field.to_string(), package)
        })
        .collect()
}

/// The inputs of `text` with the fixtures' parameters and children.
pub(crate) fn inputs(text: &str) -> Inputs {
    Inputs::new(NAME, text.to_string(), parameters(), &children()).expect("the inputs")
}

/// What `text` gives with the fixtures' inputs: its declarations as
/// `describe` writes them, or each error rendered at its place.
pub(crate) fn outcome(text: &str) -> String {
    match declare(&inputs(text)) {
        Ok(declarations) => describe(&declarations),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(NAME, text))
            .collect(),
    }
}

/// The first line of what `text` gives: an error's place and message.
pub(crate) fn error(text: &str) -> String {
    outcome(text).lines().next().unwrap_or_default().to_string()
}
