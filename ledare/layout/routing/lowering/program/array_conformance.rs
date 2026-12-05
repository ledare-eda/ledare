// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Test-only protobuf transport to the existing array readers. No rule lives here.

use std::io::{Read, Write};

use array_conformance_rust_proto::ledare::lowering::testing::{ArrayRequest, ArrayResponse};
use buffa::Message;
use messages::rows_messages::shape_of_message;
use shapes::Shape;
use tech::Tech;

fn main() {
    let mut bytes = Vec::new();
    std::io::stdin()
        .read_to_end(&mut bytes)
        .expect("request bytes");
    let request = build_decode::decode::<ArrayRequest>(&bytes).expect("a test request");
    let tech = Tech::new(request.rules.as_option().expect("rules").clone()).expect("rules");
    let routed: Vec<Shape> = request
        .routed
        .iter()
        .map(|s| shape_of_message(s, "routed").expect("a routed shape"))
        .collect();
    let previous: Vec<Shape> = request
        .previous
        .iter()
        .map(|s| shape_of_message(s, "previous").expect("a previous shape"))
        .collect();
    let problems =
        array_rule::unspaced_arrays(&tech, &routed, &previous).expect("the decks' reading");
    // The conformance clouds give every cut a separate owner. Any under-space
    // pair therefore causes the final checker to report the stricter rule's
    // fault, including thin arrays that neither deck holds. Other errors must
    // fail the adapter rather than masquerade as an empty reading.
    let named: Vec<_> = routed
        .into_iter()
        .enumerate()
        .map(|(i, s)| (format!("v{i}"), s))
        .collect();
    let rule_under_space = match array_rule::check_clusters(&tech, &named, &previous) {
        Ok(()) => false,
        Err(array_rule::Error::Metric(metric::Error::Fault(_))) => true,
        Err(error) => panic!("the stricter reading failed: {error:?}"),
    };
    let response = ArrayResponse {
        problems,
        rule_under_space,
        ..Default::default()
    };
    std::io::stdout()
        .write_all(&response.encode_to_vec())
        .expect("response bytes");
}
