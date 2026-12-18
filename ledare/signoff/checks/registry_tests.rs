// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Exhaustive invariants for `signoff_checks::registry`.

use std::collections::BTreeSet;

use buffa::Message;
use list_rust_proto::ledare::{PdkList, check_entry::Kind as CheckKind};
use signoff_checks::{
    BUILTIN_CHECKS, CountedKind, INVARIANT_CHECK_KEYS, INVARIANT_CHECKS, INVARIANT_UNFINISHING,
    builtin, check_reads_fill, counted, finding_counted, finding_counted_nouns,
};

#[test]
fn builtin_checks_are_sorted_and_unique() {
    for pair in BUILTIN_CHECKS.windows(2) {
        assert!(
            pair[0].key < pair[1].key,
            "BUILTIN_CHECKS not strictly sorted: {} >= {}",
            pair[0].key,
            pair[1].key
        );
    }
    for entry in BUILTIN_CHECKS {
        assert_eq!(builtin(entry.key), Some(entry));
    }
}

#[test]
fn invariant_tables_agree() {
    let keys: Vec<&str> = INVARIANT_CHECKS.iter().map(|c| c.key).collect();
    assert_eq!(keys.as_slice(), INVARIANT_CHECK_KEYS.as_slice());
    let unfinished: Vec<&str> = INVARIANT_CHECKS
        .iter()
        .filter(|c| c.unfinished)
        .map(|c| c.key)
        .collect();
    assert_eq!(unfinished.as_slice(), INVARIANT_UNFINISHING.as_slice());
    for key in INVARIANT_CHECK_KEYS {
        assert!(
            builtin(key).is_some(),
            "invariant {key} missing from BUILTIN_CHECKS"
        );
    }
}

#[test]
fn every_implemented_pdk_check_is_in_builtin_registry() {
    let pdks = std::env::var("PDKS").expect("PDKS");
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let mut seen: BTreeSet<String> = INVARIANT_CHECK_KEYS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    for pdk in pdks.split(' ').filter(|s| !s.is_empty()) {
        let var = format!("{}_LIST", pdk.to_uppercase());
        let rloc = std::env::var(&var).unwrap_or_else(|_| panic!("{var} not set"));
        let path = runfiles
            .rlocation(&rloc)
            .unwrap_or_else(|| panic!("{rloc} not in runfiles"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{rloc}: {e}"));
        let list = PdkList::decode_from_slice(&bytes)
            .unwrap_or_else(|e| panic!("{pdk}'s list doesn't decode: {e}"));
        for entry in &list.checks {
            if matches!(entry.kind, Some(CheckKind::Tool(_))) {
                assert!(
                    builtin(&entry.key).is_some(),
                    "{pdk} tool check `{}` missing from BUILTIN_CHECKS",
                    entry.key
                );
                seen.insert(entry.key.clone());
            }
        }
    }
    let builtin_keys: BTreeSet<String> = BUILTIN_CHECKS.iter().map(|c| c.key.to_string()).collect();
    assert_eq!(seen, builtin_keys);
}

#[test]
fn counted_and_fill_accessors_fail_closed_for_custom_checks() {
    assert_eq!(builtin("custom_pdk_check"), None);
    assert_eq!(counted("custom_pdk_check"), None);
    assert_eq!(finding_counted("custom_pdk_check"), None);
    assert!(check_reads_fill("custom_pdk_check"));

    let u = counted("u_shaped_diffusion").expect("u_shaped_diffusion");
    assert_eq!(u.kind, CountedKind::Finding);
    assert_eq!((u.singular, u.plural), ("U", "Us"));
    assert_eq!(finding_counted("u_shaped_diffusion"), Some(u));

    let rc = counted("redundant_cuts").expect("redundant_cuts");
    assert_eq!(rc.kind, CountedKind::StatedCuts);
    assert_eq!(
        (rc.singular, rc.plural),
        ("stated single cut", "stated single cuts")
    );
    assert_eq!(finding_counted("redundant_cuts"), None);

    assert_eq!(finding_counted_nouns().collect::<Vec<_>>(), vec!["U"]);

    for non_fill in [
        "redundant_cuts",
        "well_bias",
        "matched_cuts",
        "tap_contacts",
        "contact_coverage",
        "routing_over_resistors",
        "mos_capacitor_area",
        "speed_critical_fanout",
    ] {
        assert!(!check_reads_fill(non_fill), "{non_fill} reads no fill");
    }
    assert!(check_reads_fill("drc"));
    assert!(check_reads_fill("tap_distance"));
}
