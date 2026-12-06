// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What `PdkLayers` reads of each PDK's descriptor against what the rows
//! and the lowering read of it through `Tech`: the expansion's bound for
//! two facing joins' vias counts a matched device's pad by the figure that
//! the lowering draws it by (expansion/facing.rs).

use std::collections::BTreeSet;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use pdk_rust_proto::ledare::Pdk;
use stick_frontend::PdkLayers;
use tech::Tech;

/// The bytes of the runfile whose rlocation path the variable `name` holds.
fn runfile(name: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name).unwrap_or_else(|_| panic!("{name} is set"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn the_matched_enclosures_are_the_rows_and_the_lowerings() {
    let pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).expect("pdk.proto"));
    for name in ["GF180MCUD", "SKY130A"] {
        let bytes = runfile(name);
        let layers = PdkLayers::decode(&pool, &bytes).expect("the PDK's layers");
        let pdk = Pdk::decode_from_slice(&bytes).expect("the descriptor decodes");
        let tech = Tech::new(pdk.clone()).expect("the descriptor has layout rules");
        let conductors: BTreeSet<&str> = (pdk.layout.layers.iter().map(|l| l.name.as_str()))
            .chain(pdk.layout.metals.iter().map(String::as_str))
            .collect();
        let mut given = 0;
        for cut in &pdk.layout.cuts {
            for conductor in &conductors {
                let figure = tech
                    .matched_enclosure(conductor, &cut.name)
                    .expect("the descriptor answers the matched cuts by figures");
                given += usize::from(figure != 0);
                assert_eq!(
                    layers.matched_enclosure(conductor, &cut.name),
                    figure,
                    "{name}: {conductor} around {}",
                    cut.name
                );
            }
        }
        // Each figure that the descriptor gives is of a cut and a
        // conductor that it names, so none is left unasked above.
        assert_eq!(given, layers.matched.len(), "{name}: {:?}", layers.matched);
        assert!(given > 0, "{name} gives figures of a matched device's cuts");
    }
}
