// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! identity.rs's tests: a pool's identity is the SHA-256 of its inputs'
//! message, every input of which, an empty pool's too, changes it, and the
//! order of its declined and overridden estimates doesn't.

use buffa::EnumValue;

use super::{PoolIdentity, digest, pool_identity};

/// An electromigration pool of everything that one can be of, a symmetry
/// pool's inputs too, each field its own.
fn whole() -> PoolIdentity {
    PoolIdentity {
        kind: EnumValue::from(pool_identity::Kind::ELECTROMIGRATION),
        block: "//blocks/ota:ota".to_string(),
        pdk: b"pdk".to_vec(),
        circuit: b"circuit".to_vec(),
        spec: Some(b"spec".to_vec()),
        parameters: b"parameters".to_vec(),
        requirements: Some(b"requirements".to_vec()),
        answers: Some(b"answers".to_vec()),
        estimates: vec![b"first".to_vec(), b"second".to_vec()],
        declined: vec!["a".to_string(), "b".to_string()],
        overrides: vec![
            pool_identity::Override {
                name: "a".to_string(),
                figure: 1.5,
                ..Default::default()
            },
            pool_identity::Override {
                name: "c".to_string(),
                figure: 2.5,
                ..Default::default()
            },
        ],
        extraction: Some(b"cards".to_vec()),
        cells_sha256: Some(b"cells".to_vec()),
        ..Default::default()
    }
}

/// The digest of a pool's identity is the SHA-256 of its encoding, in
/// lower-case hex: of the bytes 08 01 12 05 "//b:b" 1a 01 "p" 22 01 "c",
/// written out apart from buffa, which Python's hashlib gives as here.
#[test]
fn an_identity_is_the_sha256_of_its_encoding() {
    let found = PoolIdentity {
        kind: EnumValue::from(pool_identity::Kind::ELECTROMIGRATION),
        block: "//b:b".to_string(),
        pdk: b"p".to_vec(),
        circuit: b"c".to_vec(),
        ..Default::default()
    };
    assert_eq!(
        digest(&found),
        "910be046dbd737b2ae9528f19af76e3a81b3fd1803a477d52a42010ba354717d"
    );
}

/// Each input changes the identity, each apart from every other: an empty
/// pool's, which plans nothing, stays bound to its PDK and its circuit; a
/// spec or requirements given empty are given, not absent; and an
/// estimate's place, by which a sample deals it.
/// A change of an identity, named.
type Change = (&'static str, Box<dyn Fn(&mut PoolIdentity)>);

#[test]
fn every_input_changes_the_identity() {
    let changes: Vec<Change> = vec![
        (
            "kind",
            Box::new(|i| i.kind = EnumValue::from(pool_identity::Kind::CHANNELS)),
        ),
        ("block", Box::new(|i| i.block.push('x'))),
        ("pdk", Box::new(|i| i.pdk.push(0))),
        ("circuit", Box::new(|i| i.circuit.push(0))),
        ("spec absent", Box::new(|i| i.spec = None)),
        ("spec empty", Box::new(|i| i.spec = Some(Vec::new()))),
        ("parameters", Box::new(|i| i.parameters.clear())),
        ("requirements absent", Box::new(|i| i.requirements = None)),
        (
            "requirements empty",
            Box::new(|i| i.requirements = Some(Vec::new())),
        ),
        ("answers", Box::new(|i| i.answers = None)),
        ("estimates' order", Box::new(|i| i.estimates.reverse())),
        (
            "an estimate",
            Box::new(|i| i.estimates.pop().map(drop).unwrap_or(())),
        ),
        ("declined", Box::new(|i| i.declined.push("z".to_string()))),
        (
            "an override's figure",
            Box::new(|i| i.overrides[0].figure = -1.5),
        ),
        (
            "an override's name",
            Box::new(|i| i.overrides[1].name = "d".to_string()),
        ),
        (
            "extraction",
            Box::new(|i| i.extraction = Some(b"other cards".to_vec())),
        ),
        ("extraction absent", Box::new(|i| i.extraction = None)),
        (
            "cells",
            Box::new(|i| i.cells_sha256 = Some(b"other cells".to_vec())),
        ),
        ("cells absent", Box::new(|i| i.cells_sha256 = None)),
    ];
    let base = digest(&whole());
    let mut seen = vec![base.clone()];
    for (what, change) in &changes {
        let mut changed = whole();
        change(&mut changed);
        let found = digest(&changed);
        assert!(
            !seen.contains(&found),
            "{what} leaves the identity as another's"
        );
        seen.push(found);
    }
    // Two empty pools of other PDKs or circuits are two pools.
    let empty = |pdk: &[u8], circuit: &[u8]| PoolIdentity {
        kind: EnumValue::from(pool_identity::Kind::SYMMETRY),
        pdk: pdk.to_vec(),
        circuit: circuit.to_vec(),
        ..Default::default()
    };
    let pools = [
        digest(&empty(b"a", b"x")),
        digest(&empty(b"b", b"x")),
        digest(&empty(b"a", b"y")),
    ];
    assert_ne!(pools[0], pools[1]);
    assert_ne!(pools[0], pools[2]);
}

/// The declined names and the overrides are sets of the block's choices,
/// whose order nothing that the pool plans reads, and a name declined twice
/// is declined once; the overrides' figures stay apart.
#[test]
fn the_order_of_the_blocks_choices_leaves_the_identity() {
    let mut reordered = whole();
    reordered.declined = vec!["b".to_string(), "a".to_string(), "b".to_string()];
    reordered.overrides.reverse();
    assert_eq!(digest(&reordered), digest(&whole()));
    let mut figures = whole();
    figures.overrides[0].figure = -0.0;
    let mut zero = whole();
    zero.overrides[0].figure = 0.0;
    assert_ne!(digest(&figures), digest(&zero));
}
