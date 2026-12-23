// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Comprehensive test suite ported 1:1 from `ledare/exceptions_test.py`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use buffa::Message;
use exceptions_rust_proto::ledare::{
    CheckExceptions, EffectiveInputs, EstimateReasons, ExceptionEntry, ExceptionItem, Exceptions,
    GuidelineDeclines, TakenEstimates, TransientFigureEntry, TransientFigures, exception_entry,
};
use list_rust_proto::ledare::{
    CheckBasis, CheckEntry, CheckTool, CheckToolShape, EstimateEntry, EstimateFills, PdkList,
    PoolEntry, PoolKind, SpecHeldCheck, UnimplementedCheck, check_entry::Kind as CheckKind,
};

use crate::{
    CheckBasisSpec, CheckSpec, EstimateSpec, Estimates, Extracted, INVARIANT_CHECKS, ITEM_CHECKS,
    ItemValidator, PdkCheckEntry, PdkChecks, TargetSpec, ValidationContext, cli,
    inheritable_effective_inputs, opt_out_message, parse_and_extract, parse_problems,
    validate_message,
};

const WHY: &str = "a test of the exceptions file";
const SOURCE: &str = "blocks/example/example_exceptions.txtpb";
const KNOWN_PDKS: &[&str] = &["gf180mcuD", "sky130A"];

struct ListingMetadata {
    pdk_checks: BTreeMap<String, PdkChecks>,
    list_paths: BTreeMap<String, PathBuf>,
}

fn runfile_path(env_key: &str) -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("Bazel runfiles available in test");
    let rlocation = std::env::var(env_key).expect("the test supplies the runfiles path");
    rf.rlocation(&rlocation)
        .unwrap_or_else(|| panic!("runfile {rlocation} not found"))
}

fn read_runfile(env_key: &str) -> String {
    let path = runfile_path(env_key);
    fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()))
}

fn listing_metadata() -> &'static ListingMetadata {
    static META: OnceLock<ListingMetadata> = OnceLock::new();
    META.get_or_init(|| {
        let mut pdk_checks = BTreeMap::new();
        let mut list_paths = BTreeMap::new();
        for (pdk, env_key) in [("gf180mcuD", "GF180MCUD_LIST"), ("sky130A", "SKY130A_LIST")] {
            let path = runfile_path(env_key);
            let bytes = fs::read(&path)
                .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
            let list = PdkList::decode_from_slice(&bytes)
                .unwrap_or_else(|err| panic!("failed to decode {}: {err}", path.display()));
            assert_eq!(list.name, pdk, "PdkList.name mismatch for {env_key}");
            let checks = PdkChecks::from_pdk_list(&list)
                .unwrap_or_else(|err| panic!("invalid PdkList for {pdk}: {err}"));
            pdk_checks.insert(pdk.to_string(), checks);
            list_paths.insert(pdk.to_string(), path);
        }
        ListingMetadata {
            pdk_checks,
            list_paths,
        }
    })
}

fn known_pdks_set() -> BTreeSet<String> {
    KNOWN_PDKS.iter().map(|s| (*s).to_string()).collect()
}

struct TestOpts<'a> {
    target: &'a str,
    processes: &'a [&'a str],
    readers: Option<BTreeMap<String, TargetSpec>>,
    pdk_checks: Option<BTreeMap<String, PdkChecks>>,
    known_pdks: Option<BTreeSet<String>>,
    layout: bool,
    spec: bool,
    unfinished_pdks: &'a [&'a str],
    item_checks: Option<BTreeMap<String, ItemValidator>>,
    estimates: Option<&'a Estimates>,
}

impl Default for TestOpts<'_> {
    fn default() -> Self {
        Self {
            target: "t",
            processes: KNOWN_PDKS,
            readers: None,
            pdk_checks: None,
            known_pdks: Some(known_pdks_set()),
            layout: true,
            spec: true,
            unfinished_pdks: &[],
            item_checks: None,
            estimates: None,
        }
    }
}

fn problems_with(text: &str, opts: TestOpts<'_>) -> Vec<String> {
    let meta = listing_metadata();
    let readers = opts.readers.unwrap_or_else(|| {
        BTreeMap::from([(
            opts.target.to_string(),
            TargetSpec {
                processes: opts.processes.iter().map(|s| (*s).to_string()).collect(),
                layout: opts.layout,
                spec: opts.spec,
                pdk_checks: None,
                pdk_estimates: None,
            },
        )])
    });
    let pdk_checks = opts.pdk_checks.as_ref().unwrap_or(&meta.pdk_checks);
    let unfinished: BTreeSet<String> = opts
        .unfinished_pdks
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let ctx = ValidationContext {
        source: SOURCE,
        target: opts.target,
        readers: &readers,
        pdk_checks,
        known_pdks: opts.known_pdks.as_ref(),
        unfinished_pdks: &unfinished,
        item_checks: opts.item_checks.as_ref(),
        estimates: opts.estimates,
    };
    parse_problems(text, &ctx).expect("valid caller target")
}

fn problems(text: &str) -> Vec<String> {
    problems_with(text, TestOpts::default())
}

fn ab_readers() -> BTreeMap<String, TargetSpec> {
    BTreeMap::from([
        ("a".to_string(), TargetSpec::new(KNOWN_PDKS)),
        ("b".to_string(), TargetSpec::new(KNOWN_PDKS)),
    ])
}

fn ab_readers_custom(
    a_procs: &[&str],
    b_procs: &[&str],
    a_layout: bool,
    a_spec: bool,
    b_layout: bool,
    b_spec: bool,
) -> BTreeMap<String, TargetSpec> {
    BTreeMap::from([
        (
            "a".to_string(),
            TargetSpec {
                processes: a_procs.iter().map(|s| (*s).to_string()).collect(),
                layout: a_layout,
                spec: a_spec,
                pdk_checks: None,
                pdk_estimates: None,
            },
        ),
        (
            "b".to_string(),
            TargetSpec {
                processes: b_procs.iter().map(|s| (*s).to_string()).collect(),
                layout: b_layout,
                spec: b_spec,
                pdk_checks: None,
                pdk_estimates: None,
            },
        ),
    ])
}

fn entry_text(
    kind: &str,
    check: &str,
    pdk: &str,
    item: &str,
    at_most: Option<&str>,
    why: &str,
) -> String {
    let at_most_part = match at_most {
        Some(v) => format!(" at_most: {v}"),
        None => String::new(),
    };
    format!(
        "target: \"t\"\n{kind} {{\n  check: \"{check}\"\n  pdk: \"{pdk}\"\n  why: \"{why}\"\n  item {{ name: \"{item}\"{at_most_part} }}\n}}\n"
    )
}

/// That `check`, which follows the electromigration check's opt-out, refuses
/// an `unchecked` entry of its own, with or without a layout, on the PDKs that
/// implement it.
fn assert_follows(check: &str) {
    let meta = listing_metadata();
    let pdks: Vec<&str> = KNOWN_PDKS
        .iter()
        .copied()
        .filter(|pdk| meta.pdk_checks[*pdk].implemented(check).is_some())
        .collect();
    assert!(!pdks.is_empty(), "{check} is implemented on no known PDK");
    let text = format!("target: \"t\"\nunchecked {{ check: \"{check}\" why: \"w\" }}\n");
    for layout in [true, false] {
        assert_one(
            &problems_with(
                &text,
                TestOpts {
                    processes: &pdks,
                    layout,
                    ..Default::default()
                },
            ),
            &[
                &format!("{SOURCE}:2:"),
                &format!(
                    "unchecked: {check} follows electromigration's opt-out, which says that {check} has nothing to read too"
                ),
                "remove this entry, and only where a target that it names needs that opt-out and has none, add an unchecked entry for electromigration with that target",
            ],
        );
    }
}

fn assert_one(found: &[String], parts: &[&str]) {
    assert_eq!(found.len(), 1, "expected 1 problem, got {found:?}");
    let prefix = format!("{SOURCE}:");
    assert!(
        found[0].starts_with(&prefix),
        "missing <path>:<line>: prefix in {:?}",
        found[0]
    );
    let rest = &found[0][prefix.len()..];
    let (line_part, after) = rest
        .split_once(": ")
        .unwrap_or_else(|| panic!("missing ': ' after line in {:?}", found[0]));
    let line_num: usize = line_part
        .parse()
        .unwrap_or_else(|_| panic!("non-numeric line in {:?}", found[0]));
    assert!(line_num >= 1, "line must be >= 1 in {:?}", found[0]);
    let _ = after;
    for part in parts {
        assert!(
            found[0].contains(part),
            "expected {:?} in {:?}",
            part,
            found[0]
        );
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::var_os("TEST_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!(
            "ledare_exceptions_{tag}_{}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// =========================================================================
// ParityTest
// =========================================================================

#[test]
fn item_checks_matches_pdk_lists_and_invariants_exactly() {
    let meta = listing_metadata();
    let rust_keys: BTreeSet<&str> = ITEM_CHECKS.iter().map(|&(k, _)| k).collect();
    let mut list_keys: BTreeSet<&str> = INVARIANT_CHECKS.iter().map(|inv| inv.key).collect();
    for pc in meta.pdk_checks.values() {
        for (key, _) in pc.implemented_entries() {
            list_keys.insert(key);
        }
    }
    assert_eq!(rust_keys, list_keys);
    let registry_keys: BTreeSet<&str> = signoff_checks::BUILTIN_CHECKS
        .iter()
        .map(|entry| entry.key)
        .collect();
    assert_eq!(rust_keys, registry_keys);
    assert_eq!(
        ITEM_CHECKS.len(),
        rust_keys.len(),
        "duplicate keys in ITEM_CHECKS"
    );
}

#[test]
fn symmetry_formatted_items_round_trip_through_validator() {
    use signoff_checks::symmetry_items::{
        SUBSTRATE, format_capacitance, format_resistance, format_resistance_terminal, with_paths,
    };

    let validate = crate::items::builtin_item_validator("symmetry").expect("symmetry validator");
    let pin = format_resistance_terminal::<&str>(&[]);
    let multi = format_resistance_terminal(&["X1/X3/M1a.d", "X1/X3/M1b.d"]);
    let plain_res = format_resistance("vss", "M1.s", &pin, None);
    let samples = [
        format_capacitance(&["M1.d", "vss"]),
        format_capacitance(&[SUBSTRATE, "outn"]),
        format_capacitance(&["X1/mid"]),
        plain_res.clone(),
        with_paths(&plain_res, 2),
        format_resistance("X1/X3/n", &multi, &pin, Some(3)),
    ];
    for sample in &samples {
        assert_eq!(validate(sample), None, "validator rejected `{sample}`");
    }
}

// =========================================================================
// ItemFormsTest
// =========================================================================

#[test]
fn well_formed_entries() {
    let text = r#"target: "t"
known_violation {
  check: "electromigration"
  pdk: "gf180mcuD"
  why: "a test of the exceptions file"
  item { name: "X1/mid: via1" at_most: 2 }
  item { name: "vdd: m3" at_most: 1.3 }
}
known_violation {
  check: "drops"
  pdk: "sky130A"
  why: "a test of the exceptions file"
  item { name: "M10+M9" }
}
known_violation {
  check: "matching"
  pdk: "sky130A"
  why: "a test of the exceptions file"
  item { name: "M2+M1: equal_diffusion_lengths" }
  item { name: "X1/X3/M1+M2: no_unrelated_conductors" }
}
known_violation {
  check: "symmetry"
  pdk: "sky130A"
  why: "a test of the exceptions file"
  item { name: "M1+M2: equal_coupling_per_unit" }
  item { name: "capacitance between M1.d and vss" }
  item { name: "resistance on vss between M1.s and the pin (2 paths)" }
}
"#;
    assert_eq!(problems(text), Vec::<String>::new());
}

#[test]
fn unfinished_checks_well_formed_and_mismatches() {
    let text = r#"target: "t"
known_violation {
  check: "antenna"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "ANT.16_i_ANT.2" }
}
known_violation {
  check: "drc"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "M1.1" }
}
known_violation {
  check: "postlayout"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "delay: energy" }
}
known_violation {
  check: "antenna"
  pdk: "sky130A"
  why: "w"
  item { name: "Antenna violation detected at plane metal1" }
}
known_violation {
  check: "drc"
  pdk: "sky130A"
  why: "w"
  item { name: "Metal1 width < 0.14um (met1.1)" }
}
known_violation {
  check: "postlayout"
  pdk: "sky130A"
  why: "w"
  item { name: "offset: offset_3sigma" }
  item { name: "slewing: slew rate: rising" }
}
"#;
    assert_eq!(
        problems_with(
            text,
            TestOpts {
                unfinished_pdks: &["gf180mcuD", "sky130A"],
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );
    assert_one(
        &problems_with(
            text,
            TestOpts {
                unfinished_pdks: &["sky130A"],
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:6:"), "gf180mcuD", "unfinished"],
    );
    assert_one(
        &problems_with(
            &entry_text(
                "known_violation",
                "electromigration",
                "gf180mcuD",
                "vdd: m3",
                Some("1.3"),
                WHY,
            ),
            TestOpts {
                unfinished_pdks: &["gf180mcuD"],
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:1:"), "declares unfinished on gf180mcuD"],
    );
}

#[test]
fn unfinished_narrowed_to_other_target_does_not_mark_this_target() {
    let text = r#"target: "a"
target: "b"
known_violation {
  check: "drc"
  pdk: "gf180mcuD"
  target: "b"
  why: "w"
  item { name: "M1.1" }
}
"#;
    assert_eq!(
        problems_with(
            text,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                unfinished_pdks: &[],
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        problems_with(
            text,
            TestOpts {
                target: "b",
                readers: Some(ab_readers()),
                unfinished_pdks: &["gf180mcuD"],
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "b",
                readers: Some(ab_readers()),
                unfinished_pdks: &[],
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:8:"), "unfinished"],
    );
}

#[test]
fn unknown_and_opt_out_checks() {
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "mismatches",
            "sky130A",
            "M1+M2: end_dummies",
            None,
            WHY,
        )),
        &[
            &format!("{SOURCE}:3:"),
            "'mismatches' is no check",
            "antenna, butted_taps",
        ],
    );
    assert_one(
        &problems("target: \"t\"\nunchecked { check: \"lvs\" why: \"w\" }\n"),
        &[&format!("{SOURCE}:2:"), "'lvs' is no check"],
    );
    for check in [
        "matching",
        "symmetry",
        "antenna",
        "drc",
        "postlayout",
        "tap_distance",
        "well_bias",
        "device_sizes",
    ] {
        assert_one(
            &problems(&format!(
                "target: \"t\"\nunchecked {{ check: \"{check}\" why: \"w\" }}\n"
            )),
            &[
                &format!("{SOURCE}:2:"),
                &format!("{check} can't be unchecked"),
            ],
        );
    }
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "aging",
            "sky130A",
            "vdd: via1",
            None,
            WHY,
        )),
        &["on sky130A lists aging, which is unimplemented"],
    );
}

#[test]
fn tap_contacts_and_contact_coverage() {
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "tap_contacts",
            "gf180mcuD",
            "M1",
            Some("1.2"),
            WHY,
        )),
        &["the tap_contacts item 'M1' isn't a region as the check names it"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "tap_contacts",
            "gf180mcuD",
            "n-well of X1.M1",
            Some("1.2"),
            WHY,
        )),
        &["isn't a region as the check names it"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "contact_coverage",
            "sky130A",
            "vdd",
            Some("1.2"),
            WHY,
        )),
        &["isn't a net and a layer"],
    );
    for (check, item) in [
        ("tap_contacts", "substrate"),
        ("tap_contacts", "n-well of X1/M7"),
        ("tap_contacts", "n-well of M7 (1 of 2)"),
        ("tap_contacts", "n-well of X1/M7 (2 of 2)"),
        ("contact_coverage", "vdd: diff"),
    ] {
        assert_eq!(
            problems(&entry_text(
                "guideline_decline",
                check,
                "sky130A",
                item,
                Some("1.2"),
                WHY,
            )),
            Vec::<String>::new()
        );
    }
    for bad in [
        "n-well of M7 (1 of 1)",
        "n-well of M7 (0 of 2)",
        "n-well of M7 (3 of 2)",
    ] {
        assert_one(
            &problems(&entry_text(
                "guideline_decline",
                "tap_contacts",
                "gf180mcuD",
                bad,
                Some("1.2"),
                WHY,
            )),
            &["isn't a region as the check names it"],
        );
    }
}

#[test]
fn mos_capacitor_area_and_speed_critical_fanout() {
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "mos_capacitor_area",
            "gf180mcuD",
            "M1",
            Some("1.2"),
            WHY,
        )),
        &["the mos_capacitor_area item 'M1' isn't the item as the check names it"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "mos_capacitor_area",
            "gf180mcuD",
            "MOS capacitors",
            None,
            WHY,
        )),
        &["has no at_most"],
    );
    assert_eq!(
        problems(&entry_text(
            "guideline_decline",
            "mos_capacitor_area",
            "gf180mcuD",
            "MOS capacitors",
            Some("1.2"),
            WHY,
        )),
        Vec::<String>::new()
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "speed_critical_fanout",
            "gf180mcuD",
            "X1:clk",
            Some("1.2"),
            WHY,
        )),
        &[
            "the speed_critical_fanout item 'X1:clk' isn't a net as the check names it",
            "'X1:clk' is of no form",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "speed_critical_fanout",
            "gf180mcuD",
            "clk",
            None,
            WHY,
        )),
        &["has no at_most"],
    );
    for item in ["clk", "X1/clk"] {
        assert_eq!(
            problems(&entry_text(
                "guideline_decline",
                "speed_critical_fanout",
                "gf180mcuD",
                item,
                Some("1.2"),
                WHY,
            )),
            Vec::<String>::new()
        );
    }
}

#[test]
fn routing_over_resistors_butted_and_source_taps() {
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "routing_over_resistors",
            "sky130A",
            "XX1.R1",
            None,
            WHY,
        )),
        &["isn't a device as the check names it"],
    );
    assert_eq!(
        problems(&entry_text(
            "guideline_decline",
            "routing_over_resistors",
            "sky130A",
            "X1/R1",
            None,
            WHY,
        )),
        Vec::<String>::new()
    );
    for check in ["butted_taps", "source_tap_distance"] {
        assert_eq!(
            problems(&entry_text(
                "guideline_decline",
                check,
                "gf180mcuD",
                "M3",
                None,
                WHY,
            )),
            Vec::<String>::new()
        );
        assert_one(
            &problems(&entry_text(
                "guideline_decline",
                check,
                "gf180mcuD",
                "X1:M3",
                None,
                WHY,
            )),
            &[
                "isn't a device as the check names it",
                "'X1:M3' is of no form",
            ],
        );
    }
}

#[test]
fn guard_rings() {
    for item in [
        "pair_ring: metal",
        "pair_ring: left contacts",
        "pair_ring: top width",
        "pair_ring: bottom room",
        "pair_ring: right contacts",
    ] {
        assert_eq!(
            problems(&entry_text(
                "guideline_decline",
                "guard_rings",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            Vec::<String>::new()
        );
    }
    for item in [
        "pair_ring",
        "pair_ring: north contacts",
        "pair_ring: top spacing",
        "pair ring: metal",
        "X1:pair_ring: metal",
    ] {
        assert_one(
            &problems(&entry_text(
                "guideline_decline",
                "guard_rings",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            &["isn't a ring and what falls short"],
        );
    }
}

#[test]
fn counted_checks_redundant_cuts_and_u_shaped_diffusion() {
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "redundant_cuts",
            "sky130A",
            "vdd",
            Some("2"),
            WHY,
        )),
        &["isn't a net and a layer"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "redundant_cuts",
            "sky130A",
            "vdd: mcon",
            None,
            WHY,
        )),
        &["needs at_most as the positive exact count of its stated single cuts"],
    );
    for bad_count in [
        "0",
        "-2",
        "1.5",
        "1.0",
        "2.0",
        "1e1",
        "inf",
        "nan",
        "9007199254740993",
    ] {
        assert_one(
            &problems(&entry_text(
                "guideline_decline",
                "redundant_cuts",
                "sky130A",
                "vdd: mcon",
                Some(bad_count),
                WHY,
            )),
            &[
                &format!("{SOURCE}:6:"),
                "needs at_most as the positive exact count of its stated single cuts",
            ],
        );
    }
    // 2^53 is the largest consecutive exact integer in IEEE 754 double.
    assert_eq!(
        problems(&entry_text(
            "guideline_decline",
            "redundant_cuts",
            "sky130A",
            "vdd: mcon",
            Some("9007199254740992"),
            WHY,
        )),
        Vec::<String>::new()
    );
    assert_eq!(
        problems(&entry_text(
            "guideline_decline",
            "redundant_cuts",
            "sky130A",
            "vdd: mcon",
            Some("2"),
            WHY,
        )),
        Vec::<String>::new()
    );

    // u_shaped_diffusion
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "u_shaped_diffusion",
            "gf180mcuD",
            "M7+MD7",
            None,
            WHY,
        )),
        &["needs at_most as the positive exact count of its Us"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "u_shaped_diffusion",
            "gf180mcuD",
            "MD7+M7",
            Some("1"),
            WHY,
        )),
        &["in order of their names"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "u_shaped_diffusion",
            "gf180mcuD",
            "M7+M7",
            Some("1"),
            WHY,
        )),
        &["in order of their names"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "u_shaped_diffusion",
            "gf180mcuD",
            "X1/M7",
            Some("1"),
            WHY,
        )),
        &["of the block's own cell", "of no placed block's path"],
    );
    // A former spelling, the members joined by "/", is of no form of a U.
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "u_shaped_diffusion",
            "gf180mcuD",
            "M7/MD7",
            Some("1"),
            WHY,
        )),
        &["isn't a U as the check names it", "\"M7+MD7\""],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "u_shaped_diffusion",
            "gf180mcuD",
            "M7+MD7",
            Some("2.0"),
            WHY,
        )),
        &["needs at_most as the positive exact count of its Us"],
    );
    for item in ["M7+MD7", "vss", "M1.d"] {
        assert_eq!(
            problems(&entry_text(
                "guideline_decline",
                "u_shaped_diffusion",
                "gf180mcuD",
                item,
                Some("2"),
                WHY,
            )),
            Vec::<String>::new()
        );
    }
}

#[test]
fn matched_cuts() {
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "matched_cuts",
            "sky130A",
            "M1",
            Some("2.0"),
            WHY,
        )),
        &["isn't a device and a cut's layer"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "matched_cuts",
            "sky130A",
            "X1:M3: contact",
            Some("2.0"),
            WHY,
        )),
        &[
            "isn't a device as the check names it",
            "'X1:M3' is of no form",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "matched_cuts",
            "sky130A",
            "M1: contact",
            None,
            WHY,
        )),
        &["at_most"],
    );
    for item in ["M1: contact", "X1/M3: via1", "X1/X3/R2: contact"] {
        assert_eq!(
            problems(&entry_text(
                "guideline_decline",
                "matched_cuts",
                "sky130A",
                item,
                Some("6.0"),
                WHY,
            )),
            Vec::<String>::new()
        );
    }
}

#[test]
fn figure_at_most_and_custom_rules() {
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "electromigration",
            "gf180mcuD",
            "vdd: m3",
            None,
            WHY,
        )),
        &["has no at_most", "which electromigration holds"],
    );
    for bad in ["1", "1.0", "0.5", "-1.2", "inf", "-inf", "nan"] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "electromigration",
                "gf180mcuD",
                "vdd: m3",
                Some(bad),
                WHY,
            )),
            &[&format!("{SOURCE}:6:"), "not a finite number above 1"],
        );
    }

    let custom_checks = || {
        let pc = PdkChecks {
            entries: BTreeMap::from([
                (
                    "circuit".to_string(),
                    PdkCheckEntry::Implemented {
                        spec: CheckSpec {
                            figure: false,
                            layout: false,
                            opt_out: true,
                            spec: false,
                            unfinished: false,
                            opt_out_follows: None,
                            circuit: false,
                        },
                        basis: CheckBasisSpec::Rule,
                        item_basis: BTreeMap::new(),
                    },
                ),
                (
                    "rules".to_string(),
                    PdkCheckEntry::Implemented {
                        spec: CheckSpec {
                            figure: false,
                            layout: true,
                            opt_out: false,
                            spec: false,
                            unfinished: false,
                            opt_out_follows: None,
                            circuit: false,
                        },
                        basis: CheckBasisSpec::Rule,
                        item_basis: BTreeMap::new(),
                    },
                ),
            ]),
            pool_opt_outs: BTreeSet::new(),
            circuit_pool_opt_outs: BTreeSet::new(),
            guideline_matching_rules: BTreeSet::new(),
        };
        KNOWN_PDKS
            .iter()
            .map(|p| ((*p).to_string(), pc.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    fn accept_all(_: &str) -> Option<String> {
        None
    }
    fn require_colon_space(item: &str) -> Option<String> {
        if item.contains(": ") {
            None
        } else {
            Some("isn't a group and a rule".to_string())
        }
    }
    let custom_validators = || {
        BTreeMap::from([
            ("circuit".to_string(), accept_all as ItemValidator),
            ("rules".to_string(), require_colon_space as ItemValidator),
        ])
    };

    assert_eq!(
        problems_with(
            &entry_text(
                "known_violation",
                "rules",
                "gf180mcuD",
                "M1+M2: end_dummies",
                None,
                WHY,
            ),
            TestOpts {
                pdk_checks: Some(custom_checks()),
                item_checks: Some(custom_validators()),
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );
    assert_one(
        &problems_with(
            &entry_text(
                "known_violation",
                "rules",
                "gf180mcuD",
                "M1+M2: end_dummies",
                Some("1.3"),
                WHY,
            ),
            TestOpts {
                pdk_checks: Some(custom_checks()),
                item_checks: Some(custom_validators()),
                ..Default::default()
            },
        ),
        &["has at_most, but rules holds no PDK's figure"],
    );
    assert_one(
        &problems_with(
            &entry_text("known_violation", "rules", "gf180mcuD", "M1+M2", None, WHY),
            TestOpts {
                pdk_checks: Some(custom_checks()),
                item_checks: Some(custom_validators()),
                ..Default::default()
            },
        ),
        &["'M1+M2' isn't a group and a rule"],
    );
    assert_one(
        &problems_with(
            "target: \"t\"\nunchecked { check: \"rules\" why: \"w\" }\n",
            TestOpts {
                pdk_checks: Some(custom_checks()),
                item_checks: Some(custom_validators()),
                ..Default::default()
            },
        ),
        &["rules can't be unchecked: the check always has something to read"],
    );
    assert_eq!(
        problems_with(
            &entry_text(
                "known_violation",
                "circuit",
                "gf180mcuD",
                "M1: V_GS",
                None,
                WHY,
            ),
            TestOpts {
                pdk_checks: Some(custom_checks()),
                item_checks: Some(custom_validators()),
                estimates: None,
                layout: false,
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        problems_with(
            "target: \"t\"\nunchecked { check: \"circuit\" why: \"w\" }\n",
            TestOpts {
                pdk_checks: Some(custom_checks()),
                item_checks: Some(custom_validators()),
                estimates: None,
                layout: false,
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );
}

#[test]
fn net_and_layer_forms_and_pipe_allowed() {
    for item in [
        "vdd", "vdd m3", "vdd:m3", ": m3", "vdd: ", "vdd : m3", "vdd:  m3", "vdd: m 3",
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "electromigration",
                "gf180mcuD",
                item,
                Some("1.3"),
                WHY,
            )),
            &["isn't a net and a layer", "\"vdd: m3\""],
        );
    }
    assert_eq!(
        problems(&entry_text(
            "known_violation",
            "electromigration",
            "gf180mcuD",
            "v|dd: m3",
            Some("1.3"),
            "line1 | ok\\nline2",
        )),
        Vec::<String>::new()
    );
}

#[test]
fn whitespace_parity_with_listing_bzl_and_multiline_drc_item() {
    type ParityCase<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, &'a [&'a str]);
    let cases: &[ParityCase<'_>] = &[
        (
            "electromigration",
            "gf180mcuD",
            r"vdd: m\t3",
            Some("1.3"),
            &[],
        ),
        (
            "postlayout",
            "gf180mcuD",
            r"delay\t1: energy",
            None,
            &["gf180mcuD"],
        ),
    ];
    for &(check, pdk, item, at_most, unfinished) in cases {
        assert_eq!(
            problems_with(
                &entry_text("known_violation", check, pdk, item, at_most, WHY),
                TestOpts {
                    unfinished_pdks: unfinished,
                    ..Default::default()
                },
            ),
            Vec::<String>::new(),
            "expected internal tab parity for {check} item {item:?}"
        );
    }
    // A net, a device or a group is a reference, whose names hold no tab.
    let references: &[ParityCase<'_>] = &[
        ("high_voltage_wells", "sky130A", r"v\tdd", None, &[]),
        ("device_sizes", "gf180mcuD", r"M1\tA", None, &["gf180mcuD"]),
        ("matching", "gf180mcuD", r"M1\tA+M2: end_dummies", None, &[]),
    ];
    for &(check, pdk, item, at_most, unfinished) in references {
        assert_one(
            &problems_with(
                &entry_text("known_violation", check, pdk, item, at_most, WHY),
                TestOpts {
                    unfinished_pdks: unfinished,
                    ..Default::default()
                },
            ),
            &["is of no form"],
        );
    }

    let multiline_drc = "target: \"t\"\nknown_violation {\n  check: \"drc\"\n  pdk: \"sky130A\"\n  why: \"multiline deck description\"\n  item { name: \"Metal1 width\\nrule (met1.1)\" }\n}\n";
    let meta = listing_metadata();
    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(KNOWN_PDKS))]);
    let known = known_pdks_set();
    let unfinished = BTreeSet::from(["sky130A".to_string()]);
    let ctx = ValidationContext {
        source: SOURCE,
        target: "t",
        readers: &readers,
        pdk_checks: &meta.pdk_checks,
        known_pdks: Some(&known),
        unfinished_pdks: &unfinished,
        item_checks: None,
        estimates: None,
    };
    let extracted = parse_and_extract(multiline_drc, &ctx).expect("multiline drc extracts");
    let drc_items = &extracted.checks[&("sky130A".to_string(), "drc".to_string())].items;
    assert_eq!(drc_items.len(), 1);
    assert_eq!(drc_items[0].name, "Metal1 width\nrule (met1.1)");
}

#[test]
fn voltages() {
    for item in [
        "fn: overshoot",
        "M1.d: PMOS forward bias",
        "X1/mid: overshoot",
        "X1/X3/mid: NMOS forward bias",
        "X1/M1.d: overshoot",
        "M3: V_GS",
        "X1/M3: reverse V_DB",
        "X1/X3/M3: V_DS",
        "R1: V_AB",
        "D1: V_AC",
        "core: supply",
    ] {
        assert_eq!(
            problems(&entry_text(
                "known_violation",
                "voltages",
                "sky130A",
                item,
                Some("1.02"),
                WHY,
            )),
            Vec::<String>::new()
        );
    }
    for item in [
        "M3: V_BS",
        "M3: v_gs",
        "M 3: V_GS",
        ": V_GS",
        "M3: reverse",
        "fn: forward",
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "voltages",
                "sky130A",
                item,
                Some("1.02"),
                WHY,
            )),
            &[
                "isn't a device and a quantity",
                "\"M3: V_GS\"",
                "\"core: supply\"",
                "\"fn: overshoot\"",
            ],
        );
    }
    for item in ["fn: forward bias", "fn: pmos forward bias"] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "voltages",
                "sky130A",
                item,
                Some("1.02"),
                WHY,
            )),
            &["the causes NMOS forward bias, PMOS forward bias, overshoot"],
        );
    }
    for item in [
        "XX1.M3: V_GS",
        "X1:M3: V_GS",
        "X1/: V_GS",
        "/X1/M3: V_GS",
        "X1//X3/M3: V_GS",
        "X1/X3:M3: V_GS",
        "X1/M1+M2: V_GS",
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "voltages",
                "sky130A",
                item,
                Some("1.02"),
                WHY,
            )),
            &["which isn't a device as the check names it", "\"X1/M3\""],
        );
    }
    for item in [
        "X1:mid: overshoot",
        "X1/: overshoot",
        "/X1/mid: overshoot",
        "X1//X3/mid: overshoot",
        "X1/X3:mid: overshoot",
        "XX1.X3/mid: PMOS forward bias",
        "M1+M2: overshoot",
        "f n: overshoot",
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "voltages",
                "sky130A",
                item,
                Some("1.02"),
                WHY,
            )),
            &["isn't a node as the check names it", "\"X1/mid\""],
        );
    }
    for item in ["fn", "M3", "X1/mid"] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "voltages",
                "sky130A",
                item,
                Some("1.02"),
                WHY,
            )),
            &[
                "isn't a node and a cause",
                "\"fn: overshoot\"",
                "NMOS forward bias, PMOS forward bias, overshoot",
            ],
        );
    }
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "voltages",
            "sky130A",
            "M3: V_GS",
            None,
            WHY,
        )),
        &["has no at_most", "which voltages holds"],
    );
    assert_follows("voltages");
}

#[test]
fn resistor_and_poly_and_high_voltage_and_hot_carriers() {
    for (check, kind) in [
        ("resistor_currents", "known_violation"),
        ("preferred_resistor_currents", "guideline_decline"),
    ] {
        for item in ["R1", "X1/R1", "X1/X3/R1"] {
            assert_eq!(
                problems(&entry_text(kind, check, "sky130A", item, Some("1.2"), WHY)),
                Vec::<String>::new()
            );
        }
        for item in [
            "R1: V_AB",
            "R 1",
            "XX1.R1",
            "X1:R1",
            "X1/",
            "/X1/R1",
            "X1//X3/R1",
            "X1/X3:R1",
        ] {
            assert_one(
                &problems(&entry_text(kind, check, "sky130A", item, Some("1.2"), WHY)),
                &["isn't a device as the check names it", "\"X1/M3\""],
            );
        }
        assert_one(
            &problems(&entry_text(kind, check, "sky130A", "R1", None, WHY)),
            &["has no at_most", &format!("which {check} holds")],
        );
        assert_follows(check);
    }

    for (check, kind, wrong_kind) in [
        ("poly_currents", "known_violation", "guideline_decline"),
        ("narrow_poly", "guideline_decline", "known_violation"),
    ] {
        for pdk in ["gf180mcuD", "sky130A"] {
            for item in ["vdd", "X1/mid", "X1/X3/mid"] {
                assert_eq!(
                    problems(&entry_text(kind, check, pdk, item, Some("1.2"), WHY)),
                    Vec::<String>::new(),
                    "{check} ({kind}) on {pdk} should accept {item}"
                );
            }
            let expected_wrong = if kind == "guideline_decline" {
                "lists guideline"
            } else {
                "lists rule"
            };
            assert_one(
                &problems(&entry_text(wrong_kind, check, pdk, "vdd", Some("1.2"), WHY)),
                &[expected_wrong, &format!("use {kind}")],
            );
        }
        for item in ["vdd: poly", "X1:mid", "v dd", "/vdd", "M1+M2"] {
            assert_one(
                &problems(&entry_text(
                    kind,
                    check,
                    "gf180mcuD",
                    item,
                    Some("1.2"),
                    WHY,
                )),
                &["isn't a net as the check names it", "\"X1/mid\""],
            );
        }
        assert_one(
            &problems(&entry_text(kind, check, "gf180mcuD", "vdd", None, WHY)),
            &["has no at_most", &format!("which {check} holds")],
        );
        assert_follows(check);
    }

    // high_voltage_wells
    for item in ["vdd", "X1/mid", "X1/X3/mid"] {
        assert_eq!(
            problems(&entry_text(
                "known_violation",
                "high_voltage_wells",
                "sky130A",
                item,
                None,
                WHY,
            )),
            Vec::<String>::new()
        );
    }
    for item in [
        "vdd: nwell",
        "X1:mid",
        "v dd",
        "/vdd",
        "X1//mid",
        "X1/M1+M2",
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "high_voltage_wells",
                "sky130A",
                item,
                None,
                WHY,
            )),
            &["isn't a net as the check names it"],
        );
    }
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "high_voltage_wells",
            "sky130A",
            "vdd",
            Some("1.2"),
            WHY,
        )),
        &["has at_most, but high_voltage_wells holds no PDK's figure"],
    );
    assert_follows("high_voltage_wells");

    // hot_carriers
    for item in [
        "M3: V_DS",
        "X1/M3: bidirectional",
        "X1/X3/M3: V_DS",
        "M3: aging-critical",
    ] {
        assert_eq!(
            problems(&entry_text(
                "guideline_decline",
                "hot_carriers",
                "gf180mcuD",
                item,
                Some("2.1"),
                WHY,
            )),
            Vec::<String>::new()
        );
    }
    for item in ["M3", "M3: V_GS", "M3: forward"] {
        assert_one(
            &problems(&entry_text(
                "guideline_decline",
                "hot_carriers",
                "gf180mcuD",
                item,
                Some("2.1"),
                WHY,
            )),
            &[
                "isn't a device and a finding",
                "the findings are V_DS, bidirectional, aging-critical",
            ],
        );
    }
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "hot_carriers",
            "gf180mcuD",
            "XX1.M3: V_DS",
            Some("2.1"),
            WHY,
        )),
        &["names XX1.M3, which isn't a device as the check names it"],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "hot_carriers",
            "gf180mcuD",
            "M3: V_DS",
            None,
            WHY,
        )),
        &["has no at_most", "which hot_carriers holds"],
    );
    assert_follows("hot_carriers");
}

#[test]
fn diode_bias_undeclinable() {
    let meta = listing_metadata();
    for item in ["D1", "X1/D1"] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "diode_bias",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            &[
                "is a diode that its rule",
                "which no block accepts",
                "an estimate_override entry",
            ],
        );
    }
    assert!(!meta.pdk_checks["gf180mcuD"].is_guideline_item("diode_bias", "D1"));
    assert!(!meta.pdk_checks["sky130A"].is_guideline_item("diode_bias", "D1"));
    assert_follows("diode_bias");
}

#[test]
fn the_pool_checks_follow_the_electromigration_opt_out() {
    // Each implemented check that reads the electromigration check's pool
    // follows its opt-out, and no other check does.
    let meta = listing_metadata();
    let followers_of = |pdk: &str| -> BTreeSet<&str> {
        meta.pdk_checks[pdk]
            .implemented_entries()
            .filter_map(|(name, spec)| {
                let followed = spec.opt_out_follows.as_deref()?;
                assert_eq!(
                    followed, "electromigration",
                    "{pdk}: {name} follows {followed}"
                );
                Some(name)
            })
            .collect()
    };
    assert_eq!(
        followers_of("gf180mcuD"),
        BTreeSet::from([
            "diode_bias",
            "hot_carriers",
            "narrow_poly",
            "poly_currents",
            "resistor_currents",
            "voltages",
        ])
    );
    assert_eq!(
        followers_of("sky130A"),
        BTreeSet::from([
            "diode_bias",
            "high_voltage_wells",
            "hot_carriers",
            "narrow_poly",
            "poly_currents",
            "preferred_resistor_currents",
            "resistor_currents",
            "voltages",
        ])
    );
    for pc in meta.pdk_checks.values() {
        assert!(pc.validate_opt_out_follows().is_ok());
    }

    // Each follower's file gets the electromigration entry's reason, on
    // every process where it is implemented; the drops keep their own, and a
    // check without an opt-out none.
    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(KNOWN_PDKS))]);
    let known = known_pdks_set();
    let empty_unfinished = BTreeSet::new();
    let ctx = ValidationContext {
        source: SOURCE,
        target: "t",
        readers: &readers,
        pdk_checks: &meta.pdk_checks,
        known_pdks: Some(&known),
        unfinished_pdks: &empty_unfinished,
        item_checks: None,
        estimates: None,
    };
    let drops = "unchecked { check: \"drops\" why: \"clocked\" }\n";
    let opted = parse_and_extract(
        &format!(
            "target: \"t\"\nunchecked {{ check: \"electromigration\" why: \"no DC state\" }}\n{drops}"
        ),
        &ctx,
    )
    .expect("extracts with the opt-out");
    let plain =
        parse_and_extract(&format!("target: \"t\"\n{drops}"), &ctx).expect("extracts without");
    let why = |extracted: &Extracted, pdk: &str, check: &str| {
        extracted.checks[&(pdk.to_string(), check.to_string())]
            .unchecked_why
            .clone()
    };
    for pdk in KNOWN_PDKS {
        let followers = followers_of(pdk);
        for check in followers.iter().copied().chain(["electromigration"]) {
            assert_eq!(why(&opted, pdk, check).as_deref(), Some("no DC state"));
            assert_eq!(why(&plain, pdk, check), None);
        }
        assert_eq!(why(&opted, pdk, "drops").as_deref(), Some("clocked"));
        assert_eq!(why(&opted, pdk, "matching"), None);
    }

    // The opt-out leaves a follower nothing to list.
    assert_one(
        &problems(
            "target: \"t\"\nunchecked { check: \"electromigration\" why: \"w\" }\nknown_violation {\n  check: \"voltages\"\n  pdk: \"sky130A\"\n  why: \"w\"\n  item { name: \"fn: overshoot\" at_most: 1.2 }\n}\n",
        ),
        &[
            &format!("{SOURCE}:4:"),
            "unchecked says, by electromigration's opt-out, which voltages follows, that voltages has nothing to read for t",
        ],
    );

    // What `PdkChecks::validate_opt_out_follows` refuses of a PDK's list.
    let impl_entry = |opt_out: bool, follows: Option<&str>| PdkCheckEntry::Implemented {
        spec: CheckSpec {
            figure: false,
            layout: true,
            opt_out,
            spec: false,
            unfinished: false,
            opt_out_follows: follows.map(str::to_string),
            circuit: false,
        },
        basis: CheckBasisSpec::Rule,
        item_basis: BTreeMap::new(),
    };
    for (checks, problem) in [
        (
            vec![("a", impl_entry(true, Some("b")))],
            "check a follows b's opt-out, which no check or pool names",
        ),
        (
            vec![
                ("a", impl_entry(false, Some("b"))),
                ("b", impl_entry(true, None)),
            ],
            "check a follows b's opt-out, but has no opt_out",
        ),
        (
            vec![
                ("a", impl_entry(true, Some("b"))),
                ("b", impl_entry(true, Some("c"))),
                ("c", impl_entry(true, None)),
            ],
            "check a follows b's opt-out, which isn't an opt-out of its own",
        ),
        (
            vec![
                ("a", impl_entry(true, Some("b"))),
                ("b", impl_entry(false, None)),
            ],
            "check a follows b's opt-out, which isn't an opt-out of its own",
        ),
    ] {
        let pc = PdkChecks {
            entries: checks
                .into_iter()
                .map(|(name, entry)| (name.to_string(), entry))
                .collect(),
            pool_opt_outs: BTreeSet::new(),
            circuit_pool_opt_outs: BTreeSet::new(),
            guideline_matching_rules: BTreeSet::new(),
        };
        assert_eq!(pc.validate_opt_out_follows(), Err(problem.to_string()));
    }
}

/// `text` extracted for `target`, one of `a` and `b` (`ab_readers`), with
/// the real PDKs' lists.
fn extract_ab(text: &str, target: &str) -> Result<Extracted, crate::ExceptionsError> {
    let meta = listing_metadata();
    let readers = ab_readers();
    let known = known_pdks_set();
    let empty_unfinished = BTreeSet::new();
    parse_and_extract(
        text,
        &ValidationContext {
            source: SOURCE,
            target,
            readers: &readers,
            pdk_checks: &meta.pdk_checks,
            known_pdks: Some(&known),
            unfinished_pdks: &empty_unfinished,
            item_checks: None,
            estimates: None,
        },
    )
}

#[test]
fn a_followed_opt_out_scoped_to_one_target_leaves_its_siblings() {
    // A file that two targets share, whose electromigration opt-out is a's
    // alone, and which lists a shortfall of the voltage check, which
    // follows that opt-out, for b alone, which never opted out.
    let opt_out =
        "unchecked {\n  check: \"electromigration\"\n  target: \"a\"\n  why: \"no DC state\"\n}\n";
    let listing = |target: &str| {
        format!(
            "known_violation {{\n  check: \"voltages\"\n  pdk: \"sky130A\"\n  target: \"{target}\"\n  why: \"kicked\"\n  item {{ name: \"fn: overshoot\" at_most: 1.2 }}\n}}\n"
        )
    };
    let head = "target: \"a\"\ntarget: \"b\"\n";
    let shared = format!("{head}{opt_out}{}", listing("b"));
    let baseline = format!("{head}{}", listing("b"));

    // a's voltage file gets the reason, on every process.
    let a = extract_ab(&shared, "a").expect("a extracts");
    for pdk in KNOWN_PDKS {
        let voltages = &a.checks[&(pdk.to_string(), "voltages".to_string())];
        assert_eq!(voltages.unchecked_why.as_deref(), Some("no DC state"));
        assert!(voltages.items.is_empty());
    }

    // b's files are what they would be without a's opt-out: its listing,
    // and no reason inherited.
    let b = extract_ab(&shared, "b").expect("b extracts");
    let b_alone = extract_ab(&baseline, "b").expect("the baseline extracts");
    assert_eq!(b.checks.len(), b_alone.checks.len());
    for (key, message) in &b.checks {
        assert_eq!(
            message.encode_to_vec(),
            b_alone.checks[key].encode_to_vec(),
            "{key:?}"
        );
    }
    let b_voltages = &b.checks[&("sky130A".to_string(), "voltages".to_string())];
    assert_eq!(b_voltages.unchecked_why, None);
    assert_eq!(
        b_voltages
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        vec!["fn: overshoot"]
    );

    // The listing scoped to a, beside the opt-out that its check follows,
    // fails the extraction for either target.
    let refused = format!("{head}{opt_out}{}", listing("a"));
    for target in ["a", "b"] {
        let error = extract_ab(&refused, target).expect_err("a's listing is refused");
        assert_one(
            &error.problems,
            &[
                "by electromigration's opt-out, which voltages follows, that voltages has nothing to read for a",
            ],
        );
    }
}

#[test]
fn cli_refuses_malformed_opt_out_follows_and_list_flags() {
    // A PDK list whose follower names a missing opt-out fails with exit code 2.
    let tmp = TempDir::new("cli_follows");
    let root = tmp.path();
    let src = root.join("t_exceptions.txtpb");
    fs::write(&src, "target: \"t\"\n").unwrap();

    let meta = listing_metadata();
    let mut bad_list =
        PdkList::decode_from_slice(&fs::read(&meta.list_paths["gf180mcuD"]).unwrap()).unwrap();
    let voltages = bad_list
        .checks
        .iter_mut()
        .find(|c| c.key == "voltages")
        .expect("voltages entry in gf180mcuD list");
    voltages.opt_out_follows = "nowhere".to_string();
    let bad_list_path = root.join("bad_follows.binpb");
    fs::write(&bad_list_path, bad_list.encode_to_vec()).unwrap();

    let args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
        "--known-pdk=gf180mcuD".to_string(),
        format!("--list=t|gf180mcuD|{}", bad_list_path.display()),
    ];
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&args, &mut stderr), 2);
    let printed = String::from_utf8_lossy(&stderr);
    assert!(
        printed.contains("check voltages follows nowhere's opt-out, which no check or pool names"),
        "stderr={printed}"
    );

    // Malformed --list syntax, missing --list, duplicate --list, wrong reader/pdk,
    // and mismatched PdkList.name all exit 2.
    let wrong_name_list = PdkList {
        name: "other_pdk".to_string(),
        ..Default::default()
    };
    let wrong_name_path = root.join("wrong_name.binpb");
    fs::write(&wrong_name_path, wrong_name_list.encode_to_vec()).unwrap();

    let gf_list = meta.list_paths["gf180mcuD"].display().to_string();
    for (extra, expected) in [
        (
            vec!["--list=gf180mcuD|x.binpb".to_string()],
            "<reader>|<pdk>|<path>",
        ),
        (vec![], "missing --list for ('t', 'gf180mcuD')"),
        (
            vec![
                format!("--list=t|gf180mcuD|{gf_list}"),
                format!("--list=t|gf180mcuD|{gf_list}"),
            ],
            "--list names ('t', 'gf180mcuD') more than once",
        ),
        (
            vec![
                format!("--list=t|gf180mcuD|{gf_list}"),
                format!("--list=ghost|gf180mcuD|{gf_list}"),
            ],
            "reader 'ghost' is not among --reader targets",
        ),
        (
            vec![
                format!("--list=t|gf180mcuD|{gf_list}"),
                format!("--list=t|sky130A|{gf_list}"),
            ],
            "PDK 'sky130A' is not among 't''s processes",
        ),
        (
            vec![format!("--list=t|gf180mcuD|{}", wrong_name_path.display())],
            "PdkList names 'other_pdk', not 'gf180mcuD'",
        ),
    ] {
        let mut args = vec![
            format!("--file={}", src.display()),
            "--target=t".to_string(),
            "--reader=t|gf180mcuD|1|1".to_string(),
            "--known-pdk=gf180mcuD".to_string(),
        ];
        args.extend(extra);
        let mut stderr = Vec::new();
        assert_eq!(cli::run(&args, &mut stderr), 2);
        let printed = String::from_utf8_lossy(&stderr);
        assert!(
            printed.contains(expected),
            "expected {expected:?} in stderr={printed:?}"
        );
    }

    // Unreadable or corrupt --list file exits 1.
    let corrupt_path = root.join("corrupt.binpb");
    fs::write(&corrupt_path, b"\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff").unwrap();
    for bad_path in [root.join("missing.binpb"), corrupt_path] {
        let args = vec![
            format!("--file={}", src.display()),
            "--target=t".to_string(),
            "--reader=t|gf180mcuD|1|1".to_string(),
            "--known-pdk=gf180mcuD".to_string(),
            format!("--list=t|gf180mcuD|{}", bad_path.display()),
        ];
        let mut stderr = Vec::new();
        assert_eq!(cli::run(&args, &mut stderr), 1);
        assert!(
            String::from_utf8_lossy(&stderr).contains(&bad_path.display().to_string()),
            "stderr={}",
            String::from_utf8_lossy(&stderr)
        );
    }
}

#[test]
fn matching_symmetry_and_drops() {
    for item in [
        "M1+M2",
        "M1+M2 end_dummies",
        "M1+M2:end_dummies",
        "M1: end_dummies",
        "M1+M2: ",
        "M1 +M2: end_dummies",
        "M1++M2: end_dummies",
        "X1/: end_dummies",
        "M1/M2: end_dummies",
        "X1:M1/M2: end_dummies",
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "matching",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            &[
                &format!("the matching item '{item}' isn't a matched group and a rule"),
                "\"M1+M2: end_dummies\"",
            ],
        );
    }
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "matching",
            "gf180mcuD",
            "M1+M2: equal_coupling_per_unit",
            None,
            WHY,
        )),
        &[
            "lists `equal_coupling_per_unit`, which the symmetry check compares: list it under \
             symmetry",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "matching",
            "gf180mcuD",
            "M1+M2: wiring_drop_match",
            None,
            WHY,
        )),
        &[
            "lists `wiring_drop_match`, the drops, a check of their own: list the group, M1+M2, \
             under drops",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "symmetry",
            "gf180mcuD",
            "M1+M2: wiring_drop_match",
            None,
            WHY,
        )),
        &["list the group, M1+M2, under drops"],
    );
    // An electrical element's label, which the report gives a comparison
    // of a split bit, names no group, nor one with it.
    for item in [
        "M1",
        "M1+",
        "coupling between M1.d and vss",
        "M1+M2 equal_coupling_per_unit",
        "M1/M2: equal_coupling_per_unit",
        "{C7_0+C7_2}: equal_coupling_per_unit",
        "C6+{C7_0+C7_2}: equal_coupling_per_unit",
        "{C7_0+C7_2}",
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "symmetry",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            &[
                &format!("the symmetry item '{item}' isn't a parasitic as the report names it"),
                "a matched group and a rule, \"M1+M2: equal_coupling_per_unit\", nor a matched \
                 group that the check doesn't compare, \"M1+M2\"",
            ],
        );
    }
    // A rule's former name in a report is refused, naming its word, and
    // where its check isn't the item's, where it is listed; a placed block's
    // group's drops and coupling, as neither `drops` nor `symmetry` takes a
    // placed group, by its own block.
    let formers: [(&str, &str, &[&str]); 9] = [
        (
            "symmetry",
            "X1/M1+M2: same coupling",
            &[
                "`same coupling`, which is the symmetry report's former name for \
               `equal_coupling_per_unit`, and X1/M1+M2 is a placed block's group, which the \
               symmetry test compares in its own block, whose own test lists it",
            ],
        ),
        (
            "matching",
            "X1/M1+M2: same drops",
            &[
                "former name for `wiring_drop_match`, the drops, a check of their own, and \
               X1/M1+M2 is a placed block's group",
            ],
        ),
        (
            "matching",
            "M1+M2: dummies",
            &[
                "the matching item 'M1+M2: dummies' names `dummies`, which is the matching \
               report's former name for `end_dummies`: list \"M1+M2: end_dummies\"",
            ],
        ),
        (
            "matching",
            "X1/M1+M2: same metal",
            &[
                "`same metal`, which is the matching report's former name for \
               `equal_metal_coverage`: list \"X1/M1+M2: equal_metal_coverage\"",
            ],
        ),
        (
            "matching",
            "M1+M2: non-minimum size",
            &["former name for `non_minimum_size`: list \"M1+M2: non_minimum_size\""],
        ),
        (
            "symmetry",
            "M1+M2: same coupling",
            &[
                "`same coupling`, which is the symmetry report's former name for \
               `equal_coupling_per_unit`: list \"M1+M2: equal_coupling_per_unit\"",
            ],
        ),
        (
            "matching",
            "M1+M2: same coupling",
            &[
                "former name for `equal_coupling_per_unit`, which the symmetry check compares: \
               list it under symmetry",
            ],
        ),
        (
            "matching",
            "M1+M2: same drops",
            &[
                "`same drops`, which is the symmetry report's former name for \
               `wiring_drop_match`, the drops, a check of their own: list the group, M1+M2, \
               under drops",
            ],
        ),
        (
            "symmetry",
            "M1+M2: dummies",
            &[
                "former name for `end_dummies`, a geometric rule, which the matching test \
               measures: list it under matching",
            ],
        ),
    ];
    for (check, item, parts) in formers {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                check,
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            parts,
        );
    }
    // Another spelling of a word names the word, and where it is listed as
    // the word's item would be; a name of no rule, the check's rules.
    let spellings: [(&str, &str, &[&str]); 3] = [
        (
            "matching",
            "M1+M2: end dummies",
            &[
                "names `end dummies`, which is no rule's name: a rule is named by its intent's \
               word, `end_dummies`: list \"M1+M2: end_dummies\"",
            ],
        ),
        (
            "matching",
            "M1+M2: wiring drop match",
            &[
                "names `wiring drop match`, which is no rule's name: a rule is named by its \
               intent's word, `wiring_drop_match`, the drops, a check of their own: list the \
               group, M1+M2, under drops",
            ],
        ),
        (
            "symmetry",
            "X1/M1+M2: equal coupling per unit",
            &["`equal_coupling_per_unit`, and X1/M1+M2 is a placed block's group"],
        ),
    ];
    for (check, item, parts) in spellings {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                check,
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            parts,
        );
    }
    // A word's item routes a placed block's group's drops to its own block
    // too, not to this block's `drops`, which refuses it.
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "matching",
            "gf180mcuD",
            "X1/M1+M2: wiring_drop_match",
            None,
            WHY,
        )),
        &[
            "lists `wiring_drop_match`, the drops, a check of their own, and X1/M1+M2 is a placed \
           block's group",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "matching",
            "gf180mcuD",
            "M1+M2: No MIM above",
            None,
            WHY,
        )),
        &["\"M1+M2: no_mim_above\""],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "matching",
            "gf180mcuD",
            "M1+M2: closeness",
            None,
            WHY,
        )),
        &[
            "names `closeness`, which is no rule of the matching check's: a rule is named by \
             its intent's word, unit_devices, gate_direction, proximity, current_direction,",
            ", same_contact_positions",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "symmetry",
            "gf180mcuD",
            "M1+M2: coupling",
            None,
            WHY,
        )),
        &[
            "names `coupling`, which is no rule of the symmetry check's: a rule is named by its \
           intent's word, equal_coupling_per_unit",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "symmetry",
            "gf180mcuD",
            "M1+M2: common_centroid",
            None,
            WHY,
        )),
        &[
            "lists `common_centroid`, a geometric rule, which the matching test measures: list it \
           under matching",
        ],
    );
    for item in [
        "M1+M2: wiring_drop_match",
        "M1",
        "M1 + M2",
        "M1+M2/",
        "M1/M2",
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "drops",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            &[&format!(
                "the drops item '{item}' isn't a matched group as the check names it, its \
                 members joined by \"+\", \"M1+M2\""
            )],
        );
    }
    for (check, item) in [
        ("drops", "X1/M1+M2"),
        ("symmetry", "X1/X3/M1+M2: equal_coupling_per_unit"),
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                check,
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            &[&format!(
                "the {check} item '{item}' is a placed block's group, which the symmetry test compares in its own block"
            )],
        );
    }
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "drops",
            "gf180mcuD",
            "M1+M2",
            Some("1.5"),
            WHY,
        )),
        &["has at_most, but drops holds no PDK's figure, only rules"],
    );
}

/// A parasitic's words, as the symmetry report writes them, its nets and
/// terminals read as references: the report's words since step 2 of
/// proposals/done/names_and_terminals.md pass, and those of before, the flat
/// netlist's names, a card's devices joined by "+" and a key's ends by "/",
/// are of no form.
#[test]
fn symmetry_parasitics_are_read_as_references() {
    for item in [
        "capacitance between M1.d and vss",
        "capacitance between X1/X3/n and vss",
        "capacitance between 0 and outn",
        // A net's capacitance whose pair the report names by the net alone,
        // as folded_cascode_cut's `p1` and its image `p2`.
        "capacitance between p1",
        "capacitance between XC/M1.d",
        "resistance on vss between M1.s and the pin",
        "resistance on X1/X3/n between X1/X3/M1a.d or X1/X3/M1b.d and the pin",
        "resistance on x between R1.a or R2.b and the pin (2 paths)",
        "resistance on outp between M1.d or M1.s and M1.d or M1.s (0 paths)",
    ] {
        assert_eq!(
            problems(&entry_text(
                "known_violation",
                "symmetry",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            Vec::<String>::new(),
            "{item}"
        );
    }
    for (item, named) in [
        (
            "resistance on XX1.XX3.n between XX1.XX3.M1a+XX1.XX3.M1b.d and the pin",
            "'XX1.XX3.n' is of no form",
        ),
        (
            "resistance on X1/X3/n between XX1.XX3.M1a+XX1.XX3.M1b.d and the pin",
            "'XX1.XX3.M1a+XX1.XX3.M1b.d' is of no form",
        ),
        // A flat name one level down, `XX1.mid`, is of a net's form, a pin's,
        // which no syntax tells from a net that a pin names; two levels down
        // it is of none.
        (
            "capacitance between XX1.XX3.mid and vss",
            "'XX1.XX3.mid' is of no form",
        ),
        (
            "resistance on outp between M1.d/s and M1.d/s (0 paths)",
            "'M1.d/s' is of no form",
        ),
        (
            "resistance on vss between M1+M2.d and the pin",
            "'M1+M2.d' is of no form",
        ),
        (
            "resistance on vss between M1 and the pin",
            "M1 is no device's terminal",
        ),
        ("capacitance between M1+M2 and vss", "M1+M2 is no net"),
        (
            "capacitance between XX1.XX3.p1",
            "'XX1.XX3.p1' is of no form",
        ),
        ("resistance on vss", "it names no net and terminals"),
    ] {
        assert_one(
            &problems(&entry_text(
                "known_violation",
                "symmetry",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            &["isn't a parasitic as the report names it", named],
        );
    }
    // A coupling placement is a diagnostic, which no test judges, and no
    // shortfall to list.
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "symmetry",
            "gf180mcuD",
            "coupling placement of X1/n to vss at M1.d",
            None,
            WHY,
        )),
        &["nor a matched group that the check doesn't compare"],
    );
}

/// A matched group alone, which the symmetry test doesn't compare, listed
/// under `symmetry` by its members in any order, each once, of the block's
/// own module, with why and no bound, as every symmetry entry.
#[test]
fn a_group_alone_under_symmetry() {
    for item in ["M1+M2", "M2+M1", "C7_2+C6+C7_0"] {
        assert_eq!(
            problems(&entry_text(
                "known_violation",
                "symmetry",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            Vec::<String>::new(),
            "{item}"
        );
    }
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "symmetry",
            "gf180mcuD",
            "M1+M2+M1",
            None,
            WHY,
        )),
        &["the symmetry item 'M1+M2+M1' names M1 twice"],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "symmetry",
            "gf180mcuD",
            "X1/M1+M2",
            None,
            WHY,
        )),
        &["the symmetry item 'X1/M1+M2' is a placed block's group"],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "symmetry",
            "gf180mcuD",
            "M1+M2",
            Some("1.5"),
            WHY,
        )),
        &["has at_most, but symmetry holds no PDK's figure, only rules"],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "symmetry",
            "gf180mcuD",
            "M1+M2",
            None,
            " ",
        )),
        &["why that is blank"],
    );
}

/// The extraction's program writes a parasitic of the report's words, and
/// refuses one of the words of before, writing nothing.
#[test]
fn the_extraction_refuses_a_parasitic_of_the_former_words() {
    let tmp = TempDir::new("parasitic_words");
    let root = tmp.path();
    let run = |item: &str, out: &Path| -> (i32, String) {
        let src = root.join("parasitic_exceptions.txtpb");
        fs::write(
            &src,
            format!(
                "target: \"sample_block\"\nknown_violation {{\n  check: \"symmetry\"\n  \
                 pdk: \"sky130A\"\n  why: \"w\"\n  item {{ name: \"{item}\" }}\n}}\n"
            ),
        )
        .unwrap();
        let mut args = vec![
            format!("--file={}", src.display()),
            "--target=sample_block".to_string(),
            "--reader=sample_block|sky130A|1|1".to_string(),
        ];
        args.extend(cli_metadata_args_for(&[("sample_block", &["sky130A"])]));
        args.push(format!("--out-check=sky130A|symmetry|{}", out.display()));
        let mut stderr = Vec::new();
        let code = cli::run(&args, &mut stderr);
        (code, String::from_utf8_lossy(&stderr).into_owned())
    };
    for (k, new) in [
        "resistance on X1/X3/n between X1/X3/M1a.d or X1/X3/M1b.d and the pin",
        // A net's capacitance that the report names by the net alone, as
        // folded_cascode_cut's on gf180mcuD.
        "capacitance between p1",
    ]
    .into_iter()
    .enumerate()
    {
        let out = root.join(format!("new{k}/symmetry.binpb"));
        let (code, stderr) = run(new, &out);
        assert_eq!(code, 0, "{stderr}");
        let written =
            CheckExceptions::decode_from_slice(&fs::read(&out).unwrap()).expect("decode symmetry");
        assert_eq!(
            written
                .items
                .iter()
                .map(|it| it.name.as_str())
                .collect::<Vec<_>>(),
            [new]
        );
    }
    let former = "resistance on XX1.XX3.n between XX1.XX3.M1a+XX1.XX3.M1b.d and the pin";
    let out = root.join("former/symmetry.binpb");
    let (code, stderr) = run(former, &out);
    assert_eq!(code, 1);
    assert!(stderr.contains("'XX1.XX3.n' is of no form"), "{stderr}");
    assert!(!out.exists());
}

#[test]
fn devices_tap_distance_well_bias_device_sizes() {
    for item in ["M3", "X1/X3/M3", "XC/M3", "dummy1"] {
        assert_eq!(
            problems_with(
                &entry_text(
                    "known_violation",
                    "tap_distance",
                    "sky130A",
                    item,
                    Some("1.4"),
                    WHY,
                ),
                TestOpts {
                    unfinished_pdks: &["sky130A"],
                    ..Default::default()
                },
            ),
            Vec::<String>::new()
        );
    }
    for item in [
        "XC:M3",
        "X1/X3:M3",
        "XXC.M3",
        "XC/M3.d",
        "XC/M1+M2",
        "XC/d[3]",
        "M3 M4",
        "/M3",
        "XC/",
        "XC//X1/M3",
        "A:B/M3",
        "M3: diffusion",
    ] {
        assert_one(
            &problems_with(
                &entry_text(
                    "known_violation",
                    "tap_distance",
                    "sky130A",
                    item,
                    Some("1.4"),
                    WHY,
                ),
                TestOpts {
                    unfinished_pdks: &["sky130A"],
                    ..Default::default()
                },
            ),
            &[&format!(
                "the tap_distance item '{item}' isn't a device as the check names it"
            )],
        );
    }
    assert_one(
        &problems_with(
            &entry_text(
                "known_violation",
                "tap_distance",
                "sky130A",
                "M3",
                None,
                WHY,
            ),
            TestOpts {
                unfinished_pdks: &["sky130A"],
                ..Default::default()
            },
        ),
        &["has no at_most"],
    );
    // well_bias
    for item in ["M1", "X1/X3/M1"] {
        assert_eq!(
            problems(&entry_text(
                "guideline_decline",
                "well_bias",
                "gf180mcuD",
                item,
                None,
                WHY,
            )),
            Vec::<String>::new()
        );
    }
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "well_bias",
            "gf180mcuD",
            "M1",
            Some("1.4"),
            WHY,
        )),
        &["has at_most, but well_bias holds no PDK's figure, only rules"],
    );
    // device_sizes (unfinished rule)
    for item in ["C1", "X1/X3/M1"] {
        assert_eq!(
            problems_with(
                &entry_text(
                    "known_violation",
                    "device_sizes",
                    "sky130A",
                    item,
                    None,
                    WHY
                ),
                TestOpts {
                    unfinished_pdks: &["sky130A"],
                    ..Default::default()
                },
            ),
            Vec::<String>::new()
        );
    }
    assert_one(
        &problems_with(
            &entry_text(
                "known_violation",
                "device_sizes",
                "sky130A",
                "C1",
                Some("1.4"),
                WHY,
            ),
            TestOpts {
                unfinished_pdks: &["sky130A"],
                ..Default::default()
            },
        ),
        &["has at_most, but device_sizes holds no PDK's figure, only rules"],
    );
}

#[test]
fn drc_antenna_postlayout_forms_and_layout_spec_flags() {
    for check in ["drc", "antenna"] {
        for item in ["", " M1.1", "M1.1 "] {
            assert_one(
                &problems_with(
                    &entry_text("known_violation", check, "gf180mcuD", item, None, WHY),
                    TestOpts {
                        unfinished_pdks: &["gf180mcuD"],
                        ..Default::default()
                    },
                ),
                &[&format!(
                    "the {check} item '{item}' isn't a rule as the DRC test prints it"
                )],
            );
        }
    }
    for item in [
        "delay",
        "delay:energy",
        "test delay: energy",
        ": energy",
        "delay: ",
        "delay:  energy",
        "delay: energy ",
    ] {
        assert_one(
            &problems_with(
                &entry_text(
                    "known_violation",
                    "postlayout",
                    "gf180mcuD",
                    item,
                    None,
                    WHY,
                ),
                TestOpts {
                    unfinished_pdks: &["gf180mcuD"],
                    ..Default::default()
                },
            ),
            &[&format!(
                "the postlayout item '{item}' isn't a test of the spec and an expectation"
            )],
        );
    }
    assert_one(
        &problems_with(
            &entry_text("known_violation", "drc", "gf180mcuD", "M1.1", None, WHY),
            TestOpts {
                layout: false,
                unfinished_pdks: &["gf180mcuD"],
                ..Default::default()
            },
        ),
        &["t has no layout, which drc would read"],
    );
    assert_one(
        &problems_with(
            &entry_text(
                "known_violation",
                "postlayout",
                "gf180mcuD",
                "delay: energy",
                None,
                WHY,
            ),
            TestOpts {
                spec: false,
                unfinished_pdks: &["gf180mcuD"],
                ..Default::default()
            },
        ),
        &["t has no spec, whose reports postlayout would read"],
    );
    assert_eq!(
        problems_with(
            &entry_text("known_violation", "drc", "gf180mcuD", "M1.1", None, WHY),
            TestOpts {
                spec: false,
                unfinished_pdks: &["gf180mcuD"],
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );
}

// =========================================================================
// ValidationRulesTest
// =========================================================================

#[test]
fn top_level_target_rules() {
    assert_one(
        &problems(""),
        &[&format!("{SOURCE}:1:"), "no top-level target"],
    );
    assert_one(
        &problems_with(
            "target: \" \"\n",
            TestOpts {
                target: " ",
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:1:"), "blank or has spaces"],
    );
    assert_one(
        &problems("target: \"t\"\ntarget: \"t\"\n"),
        &[&format!("{SOURCE}:2:"), "duplicate top-level target 't'"],
    );
    assert_one(
        &problems_with(
            "target: \"a\"\n",
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:1:"),
            "target 'b' is not listed in top-level targets",
        ],
    );
    assert_one(
        &problems("target: \"t\"\ntarget: \"stale\"\n"),
        &[
            &format!("{SOURCE}:2:"),
            "top-level target 'stale' does not read this exceptions file",
        ],
    );
    let both = problems("target: \"other\"\n");
    assert_eq!(both.len(), 2);
    assert!(both[0].contains("top-level target 'other' does not read"));
    assert!(both[1].contains("target 't' is not listed in top-level targets"));
}

// A file that target `a` names directly, as a `.txtpb` file, while `b` and
// `c` name it through a `ledare_exceptions` target: `a`'s extraction has
// `a` alone as its reader, theirs `b` and `c`. Whatever the file's
// `target:` lines say, one of the extractions fails, so a file is read one
// way (decisions/signoff.md, "A check's accepted shortfalls and
// opt-outs live in the target's exceptions file; ...").
#[test]
fn file_named_directly_and_through_a_shared_target_fails() {
    let direct = || BTreeMap::from([("a".to_string(), TargetSpec::new(KNOWN_PDKS))]);
    let shared = || {
        BTreeMap::from([
            ("b".to_string(), TargetSpec::new(KNOWN_PDKS)),
            ("c".to_string(), TargetSpec::new(KNOWN_PDKS)),
        ])
    };
    let of = |text: &str, target: &str, readers: BTreeMap<String, TargetSpec>| {
        problems_with(
            text,
            TestOpts {
                target,
                readers: Some(readers),
                ..Default::default()
            },
        )
    };
    let every = "target: \"a\"\ntarget: \"b\"\ntarget: \"c\"\n";
    let a = of(every, "a", direct());
    assert_eq!(a.len(), 2, "{a:?}");
    assert!(a[0].contains("top-level target 'b' does not read this exceptions file"));
    assert!(a[1].contains("top-level target 'c' does not read this exceptions file"));
    for target in ["b", "c"] {
        assert_one(
            &of(every, target, shared()),
            &["top-level target 'a' does not read this exceptions file"],
        );
    }
    let shared_lines = "target: \"b\"\ntarget: \"c\"\n";
    assert_eq!(of(shared_lines, "b", shared()), Vec::<String>::new());
    let a = of(shared_lines, "a", direct());
    assert_eq!(a.len(), 3, "{a:?}");
    assert!(a[2].contains("target 'a' is not listed in top-level targets (b, c)"));
    let direct_line = "target: \"a\"\n";
    assert_eq!(of(direct_line, "a", direct()), Vec::<String>::new());
    let b = of(direct_line, "b", shared());
    assert_eq!(b.len(), 3, "{b:?}");
    assert!(b[0].contains("top-level target 'a' does not read this exceptions file"));
}

#[test]
fn entry_and_item_target_narrowing_and_dead_targets() {
    let text = r#"target: "a"
known_violation {
  check: "matching"
  target: "missing"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "a",
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:4:"),
            "names target 'missing', which is not in top-level targets",
        ],
    );

    let text = r#"target: "a"
known_violation {
  check: "matching"
  target: "a"
  target: "a"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "a",
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:5:"), "lists target 'a' more than once"],
    );

    let text = r#"target: "a"
known_violation {
  check: "matching"
  why: "w"
  item { name: "M1+M2: end_dummies" target: "a" }
  item { name: "M3+M4: end_dummies" target: "nope" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "a",
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:6:"),
            "names target 'nope', which is not in top-level targets",
        ],
    );

    let text = r#"target: "a"
known_violation {
  check: "matching"
  why: "w"
  item { name: "M1+M2: end_dummies" target: "a" target: "a" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "a",
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:5:"), "lists target 'a' more than once"],
    );

    let text = r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  target: "a"
  why: "w"
  item { name: "M1+M2: end_dummies" target: "a" }
  item { name: "M3+M4: end_dummies" target: "b" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:8:"), "not among its entry's targets (a)"],
    );

    let text = r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  why: "w"
  item { name: "M1+M2: end_dummies" target: "a" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:3:"),
            "applies to target 'b', which receives no items",
        ],
    );

    let text = r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  target: "a"
  target: "b"
  why: "w"
  item { name: "M1+M2: end_dummies" target: "a" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:6:"),
            "applies to target 'b', which receives no items",
        ],
    );
}

#[test]
fn pdk_validation_and_cross_target_pdks() {
    let text = r#"target: "t"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#;
    assert_one(
        &problems(text),
        &[
            &format!("{SOURCE}:5:"),
            "lists pdk 'gf180mcuD' more than once",
        ],
    );

    let text = r#"target: "t"
known_violation {
  check: "matching"
  pdk: "ihp-sg13g2"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#;
    assert_one(
        &problems(text),
        &[&format!("{SOURCE}:4:"), "unknown pdk 'ihp-sg13g2'"],
    );

    let text = r#"target: "t"
known_violation {
  check: "matching"
  pdk: "sky130A"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                processes: &["gf180mcuD"],
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:4:"),
            "t has no parameters on sky130A, only on gf180mcuD",
        ],
    );

    let disjoint_readers =
        || ab_readers_custom(&["gf180mcuD"], &["sky130A"], true, true, true, true);
    let text = r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "sky130A"
  target: "b"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#;
    assert_eq!(
        problems_with(
            text,
            TestOpts {
                target: "a",
                readers: Some(disjoint_readers()),
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );

    let shared_disjoint = r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  pdk: "sky130A"
  why: "shared across disjoint PDKs"
  item { name: "M1+M2: end_dummies" }
}
"#;
    let meta = listing_metadata();
    let readers = disjoint_readers();
    let known = known_pdks_set();
    let empty_unfinished = BTreeSet::new();
    let ext_a = parse_and_extract(
        shared_disjoint,
        &ValidationContext {
            source: SOURCE,
            target: "a",
            readers: &readers,
            pdk_checks: &meta.pdk_checks,
            known_pdks: Some(&known),
            unfinished_pdks: &empty_unfinished,
            item_checks: None,
            estimates: None,
        },
    )
    .expect("ext_a extracts");
    let ext_b = parse_and_extract(
        shared_disjoint,
        &ValidationContext {
            source: SOURCE,
            target: "b",
            readers: &readers,
            pdk_checks: &meta.pdk_checks,
            known_pdks: Some(&known),
            unfinished_pdks: &empty_unfinished,
            item_checks: None,
            estimates: None,
        },
    )
    .expect("ext_b extracts");
    assert_eq!(
        ext_a.checks[&("gf180mcuD".to_string(), "matching".to_string())]
            .items
            .iter()
            .map(|it| it.name.as_str())
            .collect::<Vec<_>>(),
        vec!["M1+M2: end_dummies"]
    );
    assert!(
        !ext_a
            .checks
            .contains_key(&("sky130A".to_string(), "matching".to_string()))
    );
    assert_eq!(
        ext_b.checks[&("sky130A".to_string(), "matching".to_string())]
            .items
            .iter()
            .map(|it| it.name.as_str())
            .collect::<Vec<_>>(),
        vec!["M1+M2: end_dummies"]
    );
    assert!(
        !ext_b
            .checks
            .contains_key(&("gf180mcuD".to_string(), "matching".to_string()))
    );

    let neither_supports_sky =
        ab_readers_custom(&["gf180mcuD"], &["gf180mcuD"], true, true, true, true);
    assert_one(
        &problems_with(
            shared_disjoint,
            TestOpts {
                target: "a",
                readers: Some(neither_supports_sky),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:6:"),
            "none of targets (a, b) has parameters on sky130A",
        ],
    );

    let only_gf_entry = r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#;
    assert_one(
        &problems_with(
            only_gf_entry,
            TestOpts {
                target: "a",
                readers: Some(disjoint_readers()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:3:"),
            "target 'b' supports none of the entry's PDKs (gf180mcuD)",
        ],
    );

    assert_one(
        &problems_with(
            r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  target: "b"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#,
            TestOpts {
                target: "a",
                readers: Some(ab_readers_custom(
                    KNOWN_PDKS, KNOWN_PDKS, true, true, false, true,
                )),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:4:"),
            "b has no layout, which matching would read",
        ],
    );

    assert_one(
        &problems_with(
            r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  target: "b"
  why: "w1"
  item { name: "M1+M2: end_dummies" }
}
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  target: "b"
  why: "w2"
  item { name: "M1+M2: end_dummies" }
}
"#,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:15:"),
            "b on gf180mcuD lists matching's 'M1+M2: end_dummies' more than once (first at line 8)",
        ],
    );

    assert_one(
        &problems_with(
            r#"target: "a"
target: "b"
unchecked {
  check: "drops"
  target: "b"
  why: "no DC"
}
known_violation {
  check: "drops"
  pdk: "gf180mcuD"
  target: "b"
  why: "w"
  item { name: "M1+M2" }
}
"#,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:9:"),
            "unchecked says that drops has nothing to read for b",
        ],
    );

    assert_one(
        &problems_with(
            r#"target: "a"
target: "b"
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  target: "b"
  why: "first"
  output { name: "DFM.2_Metal3" count: 1 }
}
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  target: "b"
  why: "second"
  output { name: "DFM.2_Metal2" count: 1 }
}
"#,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:11:"),
            "b on gf180mcuD lists guideline 'DFM.2' more than once (first at line 4)",
        ],
    );

    // Caller bug: target not in readers -> Err
    let readers = ab_readers();
    let err = parse_problems(
        "target: \"a\"\n",
        &ValidationContext {
            source: SOURCE,
            target: "missing",
            readers: &readers,
            pdk_checks: &meta.pdk_checks,
            known_pdks: Some(&known),
            unfinished_pdks: &empty_unfinished,
            item_checks: None,
            estimates: None,
        },
    )
    .expect_err("target not in readers must return Err");
    assert!(err.contains("'missing' is not in readers"));

    assert_one(
        &problems_with(
            r#"target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "bogusPDK"
  target: "b"
  why: "w"
  item { name: "M1+M2: end_dummies" }
}
"#,
            TestOpts {
                target: "a",
                readers: Some(disjoint_readers()),
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:5:"), "unknown pdk 'bogusPDK'"],
    );
}

#[test]
fn rule_vs_guideline_separation() {
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "well_bias",
            "gf180mcuD",
            "M1",
            None,
            WHY,
        )),
        &[
            &format!("{SOURCE}:6:"),
            "known_violation on gf180mcuD lists guideline well_bias's 'M1'; use guideline_decline",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "electromigration",
            "gf180mcuD",
            "vdd: m3",
            Some("1.3"),
            WHY,
        )),
        &[
            &format!("{SOURCE}:6:"),
            "guideline_decline on gf180mcuD lists rule electromigration's 'vdd: m3'; use known_violation",
        ],
    );
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "matching",
            "sky130A",
            "M1+M2: non_minimum_size",
            None,
            WHY,
        )),
        &[
            "known_violation on sky130A lists guideline matching's 'M1+M2: non_minimum_size'; use guideline_decline",
        ],
    );
    assert_eq!(
        problems(&entry_text(
            "guideline_decline",
            "matching",
            "gf180mcuD",
            "M1+M2: same_well",
            None,
            WHY,
        )),
        Vec::<String>::new()
    );
    assert_eq!(
        problems(&entry_text(
            "known_violation",
            "matching",
            "sky130A",
            "M1+M2: same_well",
            None,
            WHY,
        )),
        Vec::<String>::new()
    );
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "matching",
            "sky130A",
            "M1+M2: same_well",
            None,
            WHY,
        )),
        &[
            "guideline_decline on sky130A lists rule matching's 'M1+M2: same_well'; use known_violation",
        ],
    );

    let text = r#"target: "a"
target: "b"
known_violation {
  check: "well_bias"
  pdk: "gf180mcuD"
  target: "b"
  why: "w"
  item { name: "M1" }
}
"#;
    assert_one(
        &problems_with(
            text,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:8:"),
            "known_violation on gf180mcuD lists guideline well_bias's 'M1'; use guideline_decline",
        ],
    );
}

#[test]
fn package_deck_guideline_and_output_rules() {
    let valid = r#"target: "t"
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  why: "w"
  output { name: "DFM.2_Metal3" count: 2 }
  output { name: "DFM.2_Metal2" count: 1 }
}
"#;
    assert_eq!(problems(valid), Vec::<String>::new());

    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline {\n  check: \"well_bias\"\n  guideline: \"DFM.2\"\n  why: \"w\"\n}\n",
        ),
        &[&format!("{SOURCE}:4:"), "subject"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline {\n  check: \"\"\n  guideline: \"DFM.2\"\n  why: \"w\"\n  output { name: \"DFM.2_Metal3\" count: 1 }\n}\n",
        ),
        &[&format!("{SOURCE}:4:"), "subject"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline {\n  guideline: \"DFM.2\"\n  pdk: \"gf180mcuD\"\n  why: \"w\"\n  output {\n    name: \"DFM.2_Metal3\"\n    count: 0\n    count: 2\n  }\n}\n",
        ),
        &[&format!("{SOURCE}:9:"), "count"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nknown_violation {\n  check: \"matching\"\n  why: \"\"\n  why: \"real\"\n  item { name: \"M1+M2: end_dummies\" }\n}\n",
        ),
        &[&format!("{SOURCE}:5:"), "why"],
    );
    assert_one(
        &problems("target: \"t\"\nguideline_decline { why: \"w\" }\n"),
        &["must set either check or guideline"],
    );
    assert_one(
        &problems("target: \"t\"\nknown_violation {\n  guideline: \"DFM.2\"\n  why: \"w\"\n}\n"),
        &[
            &format!("{SOURCE}:3:"),
            "known_violation may not set guideline",
        ],
    );
    assert_one(
        &problems(
            "target: \"t\"\nknown_violation { check: \"matching\" why: \"w\" item { name: \"M1+M2: end_dummies\" } output { name: \"X_1\" count: 1 } }\n",
        ),
        &["known_violation may not set output"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline { check: \"well_bias\" pdk: \"gf180mcuD\" why: \"w\" item { name: \"M1\" } output { name: \"X_1\" count: 1 } }\n",
        ),
        &["guideline_decline with check may not set output"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline { guideline: \"well_bias\" pdk: \"gf180mcuD\" why: \"w\" output { name: \"well_bias_1\" count: 1 } }\n",
        ),
        &["names check 'well_bias' in guideline; use check instead"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline { guideline: \" DFM.2\" pdk: \"gf180mcuD\" why: \"w\" output { name: \" DFM.2_M3\" count: 1 } }\n",
        ),
        &["is blank or has spaces at its ends"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline { guideline: \"DFM.2\" pdk: \"gf180mcuD\" why: \"w\" item { name: \"M1\" } output { name: \"DFM.2_M3\" count: 1 } }\n",
        ),
        &["guideline_decline with guideline may not set item; use output"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline { guideline: \"DFM.2\" pdk: \"gf180mcuD\" why: \"w\" }\n",
        ),
        &["needs at least one output"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline { guideline: \"DFM.2\" pdk: \"gf180mcuD\" why: \"w\" output { name: \"DFM.3_M3\" count: 1 } }\n",
        ),
        &["must start with 'DFM.2_'"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline {\n  guideline: \"DFM.2\"\n  pdk: \"gf180mcuD\"\n  why: \"w\"\n  output { name: \"DFM.2_M3\" count: 1 }\n  output { name: \"DFM.2_M3\" count: 2 }\n}\n",
        ),
        &[&format!("{SOURCE}:7:"), "duplicate output 'DFM.2_M3'"],
    );
    assert_one(
        &problems(
            "target: \"t\"\nguideline_decline { guideline: \"DFM.2\" pdk: \"gf180mcuD\" why: \"w\" output { name: \"DFM.2_M3\" count: 0 } }\n",
        ),
        &["needs a positive count, got 0"],
    );
    assert_one(
        &problems_with(
            valid,
            TestOpts {
                layout: false,
                ..Default::default()
            },
        ),
        &["t has no layout, which guideline 'DFM.2' would read"],
    );

    let dup_g = r#"target: "t"
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  why: "first"
  output { name: "DFM.2_Metal3" count: 2 }
}
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  why: "second"
  output { name: "DFM.2_Metal2" count: 1 }
}
"#;
    assert_one(
        &problems(dup_g),
        &[
            &format!("{SOURCE}:9:"),
            "lists guideline 'DFM.2' more than once (first at line 3)",
        ],
    );
}

#[test]
fn duplicates_unchecked_conflicts_and_blank_why() {
    let both = r#"target: "t"
unchecked {
  check: "drops"
  why: "no DC"
}
known_violation {
  check: "drops"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "M1+M2" }
}
"#;
    assert_one(
        &problems(both),
        &[
            &format!("{SOURCE}:7:"),
            "unchecked says that drops has nothing to read",
        ],
    );

    let dup_u = "target: \"t\"\nunchecked { check: \"drops\" why: \"a\" }\nunchecked { check: \"drops\" why: \"b\" }\n";
    assert_one(
        &problems(dup_u),
        &[
            &format!("{SOURCE}:3:"),
            "lists drops more than once (first at line 2)",
        ],
    );

    let dup_i = r#"target: "t"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  why: "a"
  item { name: "M1+M2: end_dummies" }
}
known_violation {
  check: "matching"
  why: "b"
  item { name: "M1+M2: end_dummies" }
}
"#;
    assert_one(
        &problems(dup_i),
        &[
            &format!("{SOURCE}:11:"),
            "t on gf180mcuD lists matching's 'M1+M2: end_dummies' more than once (first at line 6)",
        ],
    );

    let dup_cross_kind = r#"target: "t"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  why: "a"
  item { name: "M1+M2: end_dummies" }
}
guideline_decline {
  check: "matching"
  pdk: "gf180mcuD"
  why: "b"
  item { name: "M1+M2: end_dummies" }
}
"#;
    let cross_problems = problems(dup_cross_kind);
    assert!(
        cross_problems.iter().any(|p| {
            p.contains(&format!("{SOURCE}:12:"))
                && p.contains(
                    "lists matching's 'M1+M2: end_dummies' more than once (first at line 6)",
                )
        }),
        "expected duplicate error across known_violation and guideline_decline, got {cross_problems:?}"
    );

    assert_one(
        &problems(&entry_text(
            "known_violation",
            "electromigration",
            "gf180mcuD",
            "vdd: m3",
            Some("1.3"),
            "   ",
        )),
        &[&format!("{SOURCE}:5:"), "why that is blank"],
    );
    assert_one(
        &problems("target: \"t\"\nunchecked {\n  check: \"drops\"\n  why: \"\"\n}\n"),
        &[&format!("{SOURCE}:4:"), "why that is blank"],
    );
    assert_one(
        &problems("target: \"t\"\nknown_violation {\n  check: \"matching\"\n  why: \"w\"\n}\n"),
        &[&format!("{SOURCE}:2:"), "lists no items"],
    );
}

#[test]
fn syntax_errors_and_textproto_shorthand_line_numbers() {
    let bad_syntax = "target: \"t\"\nknown_violation {\n  unknown_field: \"x\"\n}\n";
    assert_one(&problems(bad_syntax), &[&format!("{SOURCE}:3:")]);

    let shorthand = r#"target: [
  "a",
  "b"
]
known_violation <
  check: "electromigration"
  pdk: [
    "gf180mcuD",
    "sky130A"
  ]
  why:
    "multi-line reason\n"
    "with | pipe"
  item: [
    < name: "vdd: m3" at_most: 1.5 >,
    < name: "bad_net" at_most: 1.5 >
  ]
>
"#;
    assert_one(
        &problems_with(
            shorthand,
            TestOpts {
                target: "a",
                readers: Some(ab_readers()),
                ..Default::default()
            },
        ),
        &[&format!("{SOURCE}:16:"), "isn't a net and a layer"],
    );

    let single_quoted = r#"# leading comment
target: 't' # inline comment
known_violation {
  check: 'electromigration'
  pdk: 'gf180mcuD'
  why:
    'first \'quoted\' fragment # not a comment ' # real trailing comment
    'second \'fragment\' '
    # comment between string fragments
    "third fragment"
  item { name: 'vdd: m3' at_most: 1.5 }
  item { name: 'not_a_layer' at_most: 1.5 }
}
"#;
    assert_one(
        &problems(single_quoted),
        &[&format!("{SOURCE}:12:"), "isn't a net and a layer"],
    );
}

#[test]
fn validate_message_in_memory() {
    let msg = Exceptions {
        target: vec!["t".to_string()],
        known_violation: vec![ExceptionEntry {
            subject: Some(exception_entry::Subject::Check(
                "electromigration".to_string(),
            )),
            pdk: vec!["gf180mcuD".to_string()],
            why: Some("in memory".to_string()),
            item: vec![ExceptionItem {
                name: Some("vdd: m3".to_string()),
                at_most: Some(1.4),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let meta = listing_metadata();
    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(KNOWN_PDKS))]);
    let known = known_pdks_set();
    let empty_unfinished = BTreeSet::new();
    let found = validate_message(
        &msg,
        &ValidationContext {
            source: SOURCE,
            target: "t",
            readers: &readers,
            pdk_checks: &meta.pdk_checks,
            known_pdks: Some(&known),
            unfinished_pdks: &empty_unfinished,
            item_checks: None,
            estimates: None,
        },
    )
    .expect("in-memory validation succeeds");
    assert_eq!(found, Vec::<String>::new());
}

// =========================================================================
// FixtureAndCliTest
// =========================================================================

fn fixture_text() -> String {
    read_runfile("EXCEPTIONS_TEST_FIXTURE")
}

fn fixture_readers() -> BTreeMap<String, TargetSpec> {
    BTreeMap::from([
        ("sample_block".to_string(), TargetSpec::new(KNOWN_PDKS)),
        ("sample_block_alt".to_string(), TargetSpec::new(KNOWN_PDKS)),
    ])
}

fn cli_metadata_args_for(readers: &[(&str, &[&str])]) -> Vec<String> {
    let meta = listing_metadata();
    let mut args = Vec::new();
    for pdk in KNOWN_PDKS {
        args.push(format!("--known-pdk={pdk}"));
    }
    for (reader, pdks) in readers {
        for pdk in *pdks {
            let path = &meta.list_paths[*pdk];
            args.push(format!("--list={reader}|{pdk}|{}", path.display()));
        }
    }
    args
}

#[test]
fn fixture_validates_and_extracts_for_both_targets() {
    let text = fixture_text();
    let readers = fixture_readers();
    let meta = listing_metadata();
    let known = known_pdks_set();
    let empty_unfinished = BTreeSet::new();
    let src = "ledare/exceptions/exceptions_test_fixture.txtpb";

    let primary = parse_and_extract(
        &text,
        &ValidationContext {
            source: src,
            target: "sample_block",
            readers: &readers,
            pdk_checks: &meta.pdk_checks,
            known_pdks: Some(&known),
            unfinished_pdks: &empty_unfinished,
            item_checks: None,
            estimates: None,
        },
    )
    .expect("primary extracts");

    let alt = parse_and_extract(
        &text,
        &ValidationContext {
            source: src,
            target: "sample_block_alt",
            readers: &readers,
            pdk_checks: &meta.pdk_checks,
            known_pdks: Some(&known),
            unfinished_pdks: &empty_unfinished,
            item_checks: None,
            estimates: None,
        },
    )
    .expect("alt extracts");

    let pri_rc = &primary.checks[&("gf180mcuD".to_string(), "redundant_cuts".to_string())];
    assert_eq!(pri_rc.check, "redundant_cuts");
    assert!(pri_rc.unchecked_why.is_none());
    assert_eq!(
        pri_rc
            .items
            .iter()
            .map(|it| (it.name.as_str(), it.at_most))
            .collect::<Vec<_>>(),
        vec![
            ("q_a: contact", Some(2.0)),
            ("q_a: via1", Some(3.0)),
            ("q_a: via2", Some(3.0)),
            ("q_b: contact", Some(2.0)),
            ("q_b: via1", Some(3.0)),
            ("q_b: via2", Some(3.0)),
        ]
    );

    let alt_rc = &alt.checks[&("gf180mcuD".to_string(), "redundant_cuts".to_string())];
    assert_eq!(
        alt_rc
            .items
            .iter()
            .map(|it| (it.name.as_str(), it.at_most))
            .collect::<Vec<_>>(),
        vec![
            ("q_a: contact", Some(2.0)),
            ("q_a: via1", Some(3.0)),
            ("q_a: via2", Some(5.0)),
            ("q_b: contact", Some(2.0)),
            ("q_b: via1", Some(3.0)),
            ("q_b: via2", Some(5.0)),
        ]
    );
    assert!(
        primary.checks[&("sky130A".to_string(), "redundant_cuts".to_string())]
            .items
            .is_empty()
    );

    for pdk in KNOWN_PDKS {
        let m = &primary.checks[&(pdk.to_string(), "matching".to_string())];
        assert_eq!(
            m.items
                .iter()
                .map(|it| it.name.as_str())
                .collect::<Vec<_>>(),
            vec!["M1+M2: interdigitation", "M7+M8: interdigitation"]
        );
        assert!(m.items.iter().all(|it| it.at_most.is_none()));
    }

    let pri_v = &primary.checks[&("sky130A".to_string(), "voltages".to_string())];
    assert_eq!(pri_v.items.len(), 1);
    assert_eq!(pri_v.items[0].name, "mid_node: overshoot");
    assert!((pri_v.items[0].at_most.unwrap() - 1.12).abs() < 1e-12);
    assert!(pri_v.items[0].why.contains("|V_GD|"));
    assert!(pri_v.items[0].why.contains('\n'));
    assert!(
        alt.checks[&("sky130A".to_string(), "voltages".to_string())]
            .items
            .is_empty()
    );

    for extracted in [&primary, &alt] {
        for pdk in KNOWN_PDKS {
            let d = &extracted.checks[&(pdk.to_string(), "drops".to_string())];
            assert!(d.unchecked_why.is_some());
            assert!(
                d.unchecked_why
                    .as_deref()
                    .unwrap()
                    .contains("no DC operating point")
            );
        }
        let drops_opt = opt_out_message(extracted, "drops");
        assert_eq!(drops_opt.check, "drops");
        assert_eq!(drops_opt.unchecked_why.as_deref(), Some("unchecked"));
        assert!(drops_opt.items.is_empty());

        let em_opt = opt_out_message(extracted, "electromigration");
        assert_eq!(em_opt.check, "electromigration");
        assert!(em_opt.unchecked_why.is_none());
        assert!(em_opt.items.is_empty());
    }

    let gf_g = &primary.guidelines["gf180mcuD"];
    assert_eq!(gf_g.declines.len(), 1);
    assert_eq!(gf_g.declines[0].guideline, "SAMPLE.1");
    assert_eq!(
        gf_g.declines[0]
            .outputs
            .iter()
            .map(|o| (o.name.as_deref(), o.count))
            .collect::<Vec<_>>(),
        vec![(Some("SAMPLE.1_Metal2"), Some(3))]
    );
    assert!(primary.guidelines["sky130A"].declines.is_empty());
}

#[test]
fn editing_one_why_only_changes_that_checks_extracted_bytes() {
    let text = fixture_text();
    let edited = text.replace(
        "each pair has one finger per side of the axis",
        "each pair has a single finger on each side of the axis",
    );
    assert_ne!(text, edited);

    let readers = fixture_readers();
    let meta = listing_metadata();
    let known = known_pdks_set();
    let empty_unfinished = BTreeSet::new();
    let ctx = ValidationContext {
        source: "ledare/exceptions/exceptions_test_fixture.txtpb",
        target: "sample_block",
        readers: &readers,
        pdk_checks: &meta.pdk_checks,
        known_pdks: Some(&known),
        unfinished_pdks: &empty_unfinished,
        item_checks: None,
        estimates: None,
    };
    let before = parse_and_extract(&text, &ctx).expect("before extracts");
    let after = parse_and_extract(&edited, &ctx).expect("after extracts");

    let mut changed_checks = BTreeSet::new();
    for (key, before_msg) in &before.checks {
        if before_msg.encode_to_vec() != after.checks[key].encode_to_vec() {
            changed_checks.insert(key.1.as_str());
        }
    }
    assert_eq!(changed_checks, BTreeSet::from(["matching"]));

    for (pdk, before_g) in &before.guidelines {
        assert_eq!(
            before_g.encode_to_vec(),
            after.guidelines[pdk].encode_to_vec()
        );
    }
}

#[test]
fn cli_end_to_end_with_argfile_empty_outputs_and_error_exits() {
    let tmp = TempDir::new("cli_e2e");
    let root = tmp.path();
    let src = root.join("sample_block_exceptions.txtpb");
    fs::write(&src, fixture_text()).expect("write fixture");

    let out_rc = root.join("out/gf180mcuD/redundant_cuts.binpb");
    let out_drops = root.join("out/sky130A/drops.binpb");
    let out_empty_check = root.join("out/sky130A/electromigration.binpb");
    let out_guidelines = root.join("out/gf180mcuD/guidelines.binpb");
    let out_empty_guidelines = root.join("out/sky130A/guidelines.binpb");

    let mut arg_lines = vec![
        format!("--file={}", src.display()),
        "--target=sample_block".to_string(),
        "--reader=sample_block|gf180mcuD,sky130A|1|1".to_string(),
        "--reader=sample_block_alt|gf180mcuD,sky130A|1|1".to_string(),
    ];
    arg_lines.extend(cli_metadata_args_for(&[
        ("sample_block", KNOWN_PDKS),
        ("sample_block_alt", KNOWN_PDKS),
    ]));
    arg_lines.extend([
        format!("--out-check=gf180mcuD|redundant_cuts|{}", out_rc.display()),
        format!("--out-check=sky130A|drops|{}", out_drops.display()),
        format!(
            "--out-check=sky130A|electromigration|{}",
            out_empty_check.display()
        ),
        format!("--out-guidelines=gf180mcuD|{}", out_guidelines.display()),
        format!(
            "--out-guidelines=sky130A|{}",
            out_empty_guidelines.display()
        ),
    ]);

    let argfile = root.join("extract.args");
    fs::write(&argfile, format!("{}\n", arg_lines.join("\n"))).expect("write argfile");

    let mut stderr = Vec::new();
    let code = cli::run(&[format!("@{}", argfile.display())], &mut stderr);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&stderr));
    assert!(stderr.is_empty());

    let rc_proto =
        CheckExceptions::decode_from_slice(&fs::read(&out_rc).unwrap()).expect("decode rc");
    assert_eq!(rc_proto.check, "redundant_cuts");
    assert_eq!(rc_proto.items.len(), 6);

    let drops_proto =
        CheckExceptions::decode_from_slice(&fs::read(&out_drops).unwrap()).expect("decode drops");
    assert!(drops_proto.unchecked_why.is_some());

    assert!(out_empty_check.exists());
    let empty_check_proto =
        CheckExceptions::decode_from_slice(&fs::read(&out_empty_check).unwrap())
            .expect("decode empty check");
    assert_eq!(empty_check_proto.check, "electromigration");
    assert!(empty_check_proto.items.is_empty());
    assert!(empty_check_proto.unchecked_why.is_none());

    let g_proto = GuidelineDeclines::decode_from_slice(&fs::read(&out_guidelines).unwrap())
        .expect("decode guidelines");
    assert_eq!(g_proto.declines.len(), 1);
    assert_eq!(g_proto.declines[0].guideline, "SAMPLE.1");

    assert!(out_empty_guidelines.exists());
    let empty_g_proto =
        GuidelineDeclines::decode_from_slice(&fs::read(&out_empty_guidelines).unwrap())
            .expect("decode empty guidelines");
    assert!(empty_g_proto.declines.is_empty());

    // Deterministic output bytes on repeated invocation (direct args).
    let first_bytes = fs::read(&out_rc).unwrap();
    let mut stderr2 = Vec::new();
    let code2 = cli::run(&arg_lines, &mut stderr2);
    assert_eq!(code2, 0);
    assert_eq!(fs::read(&out_rc).unwrap(), first_bytes);

    // Invalid file exits 1 with <path>:<line>: on stderr and writes no output.
    let bad_src = root.join("bad_exceptions.txtpb");
    fs::write(
        &bad_src,
        "target: \"sample_block\"\nknown_violation {\n  check: \"drc\"\n  pdk: \"gf180mcuD\"\n  why: \"w\"\n  item { name: \"M1.1\" }\n}\n",
    )
    .unwrap();
    let bad_out = root.join("should_not_exist/drc.binpb");
    let mut bad_args = vec![
        format!("--file={}", bad_src.display()),
        "--target=sample_block".to_string(),
        "--reader=sample_block|gf180mcuD|1|1".to_string(),
    ];
    bad_args.extend(cli_metadata_args_for(&[("sample_block", &["gf180mcuD"])]));
    bad_args.push(format!("--out-check=gf180mcuD|drc|{}", bad_out.display()));
    let mut bad_stderr = Vec::new();
    let bad_code = cli::run(&bad_args, &mut bad_stderr);
    assert_eq!(bad_code, 1);
    let bad_err = String::from_utf8_lossy(&bad_stderr);
    assert!(
        bad_err.contains(&format!("{}:6:", bad_src.display())),
        "stderr={bad_err}"
    );
    assert!(!bad_out.exists());
}

#[test]
fn cli_reader_and_io_error_handling() {
    let tmp = TempDir::new("cli_io");
    let root = tmp.path();
    let valid_src = root.join("valid.txtpb");
    fs::write(&valid_src, "target: \"t\"\n").unwrap();

    // Missing @argfile -> exit code 2.
    let mut stderr = Vec::new();
    let code = cli::run(
        &[format!("@{}", root.join("does_not_exist.args").display())],
        &mut stderr,
    );
    assert_eq!(code, 2);
    assert!(String::from_utf8_lossy(&stderr).contains("does_not_exist.args"));

    // Bare `@` -> exit code 2.
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&["@".to_string()], &mut stderr), 2);
    assert!(String::from_utf8_lossy(&stderr).contains("@ names no file"));

    // Invalid UTF-8 @argfile -> exit code 2.
    let bad_argfile = root.join("bad_utf8.args");
    fs::write(&bad_argfile, b"\xff\xfe--file=x\n").unwrap();
    let mut stderr = Vec::new();
    assert_eq!(
        cli::run(&[format!("@{}", bad_argfile.display())], &mut stderr),
        2
    );

    // Invalid UTF-8 source file -> exit code 1, names path.
    let bad_utf8 = root.join("invalid_utf8.txtpb");
    fs::write(&bad_utf8, b"\xff\xfe\xfdtarget: \"t\"\n").unwrap();
    let mut args = vec![
        format!("--file={}", bad_utf8.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&args, &mut stderr), 1);
    assert!(String::from_utf8_lossy(&stderr).contains(&bad_utf8.display().to_string()));

    // Unwritable output path (parent is a regular file) -> exit code 1, names path.
    let blocker = root.join("not_a_dir");
    fs::write(&blocker, "file").unwrap();
    let unwritable = blocker.join("drc.binpb");
    let mut args = vec![
        format!("--file={}", valid_src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    args.push(format!(
        "--out-check=gf180mcuD|drc|{}",
        unwritable.display()
    ));
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&args, &mut stderr), 1);
    assert!(String::from_utf8_lossy(&stderr).contains(&unwritable.display().to_string()));

    // Malformed / duplicate / missing --reader -> exit code 2.
    let bad_reader_cases: &[&[&str]] = &[
        &[],
        &["--reader=other|gf180mcuD|1|1"],
        &["--reader=t|gf180mcuD|1|1", "--reader=t|sky130A|1|1"],
        &["--reader=t|gf180mcuD|yes|1"],
        &["--reader=t|gf180mcuD|1"],
        &["--reader=t|gf180mcuD,|1|1"],
    ];
    for &bad_readers in bad_reader_cases {
        let mut args = vec![
            format!("--file={}", valid_src.display()),
            "--target=t".to_string(),
        ];
        args.extend(bad_readers.iter().map(|s| (*s).to_string()));
        args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
        let mut stderr = Vec::new();
        let code = cli::run(&args, &mut stderr);
        assert_eq!(
            code, 2,
            "expected exit code 2 for {bad_readers:?}, got {code}"
        );
        assert!(!stderr.is_empty());
    }

    // Bad --out-check / --out-guidelines -> exit code 2.
    let mut bad_out_check = vec![
        format!("--file={}", valid_src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    bad_out_check.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    bad_out_check.push(format!(
        "--out-check=sky130A|drc|{}",
        root.join("x.binpb").display()
    ));
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&bad_out_check, &mut stderr), 2);

    let mut bad_out_guide = vec![
        format!("--file={}", valid_src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    bad_out_guide.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    bad_out_guide.push(format!(
        "--out-guidelines=sky130A|{}",
        root.join("g.binpb").display()
    ));
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&bad_out_guide, &mut stderr), 2);

    // Unknown flag, missing required flags, help forms, `--`, and strict
    // `--flag=value` enforcement.
    let assert_usage_err = |argv: &[&str], expected_err: &str| {
        let mut stderr = Vec::new();
        let strings: Vec<String> = argv.iter().map(|s| (*s).to_string()).collect();
        assert_eq!(cli::run(&strings, &mut stderr), 2, "argv={argv:?}");
        let printed = String::from_utf8_lossy(&stderr);
        let lines: Vec<&str> = printed.lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "expected two-line usage/error, got: {printed:?}"
        );
        assert!(
            lines[0].starts_with("usage: exceptions_extract "),
            "line 0: {:?}",
            lines[0]
        );
        assert_eq!(
            lines[1],
            format!("exceptions_extract: error: {expected_err}"),
            "argv={argv:?}"
        );
    };
    assert_usage_err(&["--bogus=1"], "unexpected option \"--bogus\"");
    assert_usage_err(&["-x"], "unexpected option \"-x\"");
    assert_usage_err(&["extra"], "unexpected argument \"extra\"");
    assert_usage_err(&["--"], "unexpected argument \"--\"");
    assert_usage_err(&["--file", "x"], "--file requires --file=<value>");
    assert_usage_err(&["--target"], "--target requires --target=<value>");
    assert_usage_err(&[], "missing --file, --target");
    assert_usage_err(&["--file=x"], "missing --target");
    assert_usage_err(&["--target=t"], "missing --file");
    for bad_help in ["-h=x", "--help=x", "-hx", "-hh"] {
        assert_usage_err(&[bad_help], "-h/--help does not take a value");
    }
    for help in ["-h", "--help"] {
        let mut stderr = Vec::new();
        assert_eq!(cli::run(&[help.to_string()], &mut stderr), 0, "help={help}");
        let printed = String::from_utf8_lossy(&stderr);
        assert!(
            printed.starts_with("usage: exceptions_extract "),
            "help={help}, stderr={printed:?}"
        );
    }
}

#[test]
fn cli_out_opt_out_isolation() {
    let tmp = TempDir::new("cli_opt_out");
    let root = tmp.path();
    let src = root.join("ex.txtpb");
    let out = root.join("em_opt_out.binpb");

    let run_case = |text: &str| -> Vec<u8> {
        fs::write(&src, text).unwrap();
        let mut args = vec![
            format!("--file={}", src.display()),
            "--target=t".to_string(),
            "--reader=t|gf180mcuD|1|1".to_string(),
        ];
        args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
        args.push(format!("--out-opt-out=electromigration|{}", out.display()));
        let mut stderr = Vec::new();
        let code = cli::run(&args, &mut stderr);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&stderr));
        fs::read(&out).unwrap()
    };

    let plain = run_case("target: \"t\"\n");
    let with_item_1 = run_case(
        "target: \"t\"\nknown_violation {\n  check: \"electromigration\"\n  pdk: \"gf180mcuD\"\n  why: \"reason one\"\n  item { name: \"vdd: m1\" at_most: 1.5 }\n}\n",
    );
    let with_item_2 = run_case(
        "target: \"t\"\nknown_violation {\n  check: \"electromigration\"\n  pdk: \"gf180mcuD\"\n  why: \"reason two\"\n  item { name: \"vdd: m1\" at_most: 2.0 }\n}\n",
    );
    assert_eq!(plain, with_item_1);
    assert_eq!(plain, with_item_2);
    let plain_msg = CheckExceptions::decode_from_slice(&plain).unwrap();
    assert_eq!(plain_msg.check, "electromigration");
    assert!(plain_msg.unchecked_why.is_none());
    assert!(plain_msg.items.is_empty());

    let opted_1 = run_case(
        "target: \"t\"\nunchecked {\n  check: \"electromigration\"\n  why: \"first reason\"\n}\n",
    );
    let opted_2 = run_case(
        "target: \"t\"\nunchecked {\n  check: \"electromigration\"\n  why: \"second reason\"\n}\n",
    );
    assert_ne!(plain, opted_1);
    assert_eq!(opted_1, opted_2);
    let opted_msg = CheckExceptions::decode_from_slice(&opted_1).unwrap();
    assert_eq!(opted_msg.check, "electromigration");
    assert_eq!(opted_msg.unchecked_why.as_deref(), Some("unchecked"));
    assert!(opted_msg.items.is_empty());

    // Non-opt-out check rejected with exit code 2.
    let mut bad_args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    bad_args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    bad_args.push(format!("--out-opt-out=drc|{}", out.display()));
    let mut stderr = Vec::new();
    let bad = cli::run(&bad_args, &mut stderr);
    assert_eq!(bad, 2);
    assert!(String::from_utf8_lossy(&stderr).contains("opt-out check"));
}

#[test]
fn rejects_leading_zero_and_comment_split_counts_and_cr_only_unknown_check() {
    // Leading-zero `at_most: 012` on a figure check must be rejected.
    let leading_zero_fig = "target: \"t\"\nknown_violation {\n  check: \"electromigration\"\n  pdk: \"gf180mcuD\"\n  why: \"w\"\n  item { name: \"vdd: m1\" at_most: 012 }\n}\n";
    assert!(!problems(leading_zero_fig).is_empty());

    // Leading-zero `at_most: 004` and comment/space-split `+ 4` on a counted
    // check must be rejected.
    for bad in ["004", "+ 4", "+ # comment\n    4"] {
        let text = format!(
            "target: \"t\"\nguideline_decline {{\n  check: \"redundant_cuts\"\n  pdk: \"gf180mcuD\"\n  why: \"w\"\n  item {{ name: \"vdd: via1\" at_most: {bad} }}\n}}\n"
        );
        let probs = problems(&text);
        assert!(
            !probs.is_empty(),
            "expected counted check refusal for at_most: {bad}"
        );
    }

    // Multiline negative ratio diagnostic must stay on a single line rather
    // than echoing embedded comments and newlines.
    let multiline_ratio = "target: \"t\"\nknown_violation {\n  check: \"electromigration\"\n  pdk: \"gf180mcuD\"\n  why: \"w\"\n  item { name: \"vdd: m1\" at_most: - # comment\n    2 }\n}\n";
    let ratio_probs = problems(multiline_ratio);
    assert_eq!(ratio_probs.len(), 1);
    assert!(
        !ratio_probs[0].contains('\n') && !ratio_probs[0].contains("# comment"),
        "expected single-line diagnostic, got: {:?}",
        ratio_probs[0]
    );
    assert!(
        ratio_probs[0].contains("has at_most -2.0"),
        "got: {:?}",
        ratio_probs[0]
    );

    // CR-only source file with a comment on line 1 and an unknown check on
    // line 2 must fail validation on line 2 (not silently swallow line 2).
    let cr_only =
        "# comment\rtarget: \"t\"\runchecked {\r  check: \"not_a_check\"\r  why: \"w\"\r}\r";
    let probs = problems(cr_only);
    assert!(!probs.is_empty());
    assert!(
        probs[0].contains("blocks/example/example_exceptions.txtpb:4:"),
        "expected line 4 error, got: {probs:?}"
    );
}

#[test]
fn cli_argfile_unicode_breaks_flag_value_guard_and_non_utf8_argv() {
    let tmp = TempDir::new("cli_edge_cases");
    let root = tmp.path();
    let src = root.join("ex.txtpb");
    fs::write(&src, "target: \"t\"\n").unwrap();

    // Standalone CR and Unicode line separator U+2028 inside an argfile must
    // split arguments so an invalid flag on the next line is never swallowed.
    for (label, sep) in [("cr", "\r"), ("ls", "\u{2028}"), ("vt", "\u{000b}")] {
        let argfile = root.join(format!("args_{label}.args"));
        let mut lines = vec![
            format!("--file={}", src.display()),
            "--target=t".to_string(),
            "--reader=t|gf180mcuD|1|1".to_string(),
        ];
        lines.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
        lines.push("--known-pdk=gf180mcuD".to_string());
        lines.push(format!(
            "--out-opt-out=drc|{}",
            root.join("x.binpb").display()
        ));
        fs::write(&argfile, lines.join(sep)).unwrap();
        let mut stderr = Vec::new();
        let code = cli::run(&[format!("@{}", argfile.display())], &mut stderr);
        assert_eq!(
            code,
            2,
            "separator {label} should expose bad --out-opt-out, stderr: {}",
            String::from_utf8_lossy(&stderr)
        );
    }

    // Space-separated `--file <next>` is always refused (exit 2), including
    // negative numbers like `-1` (no argparse negative-number heuristic).
    for next_tok in ["--target=t", "-x", "-h", "-1"] {
        let mut stderr = Vec::new();
        let code = cli::run(
            &[
                "--file".to_string(),
                next_tok.to_string(),
                "--target=t".to_string(),
                "--reader=t|gf180mcuD|1|1".to_string(),
            ],
            &mut stderr,
        );
        assert_eq!(
            code,
            2,
            "next_tok={next_tok}, stderr: {}",
            String::from_utf8_lossy(&stderr)
        );
        assert!(
            String::from_utf8_lossy(&stderr)
                .contains("exceptions_extract: error: --file requires --file=<value>"),
            "next_tok={next_tok}, stderr: {}",
            String::from_utf8_lossy(&stderr)
        );
    }

    // Values starting with `-` work when attached with `=`: `--file=-1` tries
    // to read file `-1` and fails with exit 1 naming `-1:`.
    let mut neg_args = vec![
        "--file=-1".to_string(),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    neg_args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    let mut stderr = Vec::new();
    let neg_code = cli::run(&neg_args, &mut stderr);
    assert_eq!(
        neg_code,
        1,
        "`--file=-1` should try to read `-1` (exit 1), stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    assert!(
        String::from_utf8_lossy(&stderr).contains("-1:"),
        "stderr: {}",
        String::from_utf8_lossy(&stderr)
    );

    // Runfile lookup resolves files under manifest-listed directories (tree
    // artifacts) with both canonical and apparent repo names, and stops at the
    // closest matching manifest prefix rather than falling through to a
    // broader prefix.
    let tree_dir = root.join("tree_artifact");
    fs::create_dir_all(tree_dir.join("sub")).unwrap();
    let tree_args = tree_dir.join("nested.args");
    fs::write(&tree_args, "--target=t\n").unwrap();
    let shadowed_in_outer = tree_dir.join("sub").join("only_outer.args");
    fs::write(&shadowed_in_outer, "--target=t\n").unwrap();
    let empty_sub_dir = root.join("empty_sub");
    fs::create_dir_all(&empty_sub_dir).unwrap();
    let manifest_content = format!(
        "canonical_repo/tree {}\ncanonical_repo/tree/sub {}\n",
        tree_dir.display(),
        empty_sub_dir.display()
    );
    let repo_mapping_content = ",apparent_repo,canonical_repo\n";
    let rf = runfiles::Runfiles::builder()
        .manifest(manifest_content)
        .repo_mapping(repo_mapping_content)
        .build()
        .unwrap();
    assert_eq!(
        cli::locate_runfile_for_test(&rf, "canonical_repo/tree/nested.args").as_deref(),
        Some(tree_args.as_path())
    );
    assert_eq!(
        cli::locate_runfile_for_test(&rf, "apparent_repo/tree/nested.args").as_deref(),
        Some(tree_args.as_path())
    );
    assert_eq!(
        cli::locate_runfile_for_test(&rf, "canonical_repo/tree/sub/only_outer.args"),
        None,
        "closest manifest prefix `canonical_repo/tree/sub` must not fall back to `canonical_repo/tree`"
    );
    assert_eq!(
        cli::locate_runfile_for_test(&rf, "apparent_repo/tree/sub/only_outer.args"),
        None,
        "closest manifest prefix via apparent repo must not fall back to broader prefix"
    );

    // Missing `@` argument files quote their path with `{:?}` so a literal
    // newline and a literal `\n` sequence print distinctly on two lines.
    {
        let mut stderr_nl = Vec::new();
        let mut stderr_bs = Vec::new();
        assert_eq!(cli::run(&["@missing\nfile".to_string()], &mut stderr_nl), 2);
        assert_eq!(
            cli::run(&["@missing\\nfile".to_string()], &mut stderr_bs),
            2
        );
        let nl = String::from_utf8_lossy(&stderr_nl);
        let bs = String::from_utf8_lossy(&stderr_bs);
        assert_eq!(nl.lines().count(), 2, "stderr_nl={nl:?}");
        assert_eq!(bs.lines().count(), 2, "stderr_bs={bs:?}");
        assert_ne!(
            nl, bs,
            "literal newline and literal \\n must not print alike"
        );
        assert!(nl.contains("\"missing\\nfile\""), "stderr_nl={nl:?}");
        assert!(bs.contains("\"missing\\\\nfile\""), "stderr_bs={bs:?}");
    }

    // Non-UTF-8 filesystem paths (`--file`, `@<argfile>`, `--out-check`,
    // `--out-guidelines`, `--out-opt-out`) work as raw `OsStr` paths, while
    // non-UTF-8 data fields and unexpected non-UTF-8 positionals exit 2.
    #[cfg(unix)]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        // macOS filesystems reject the raw filenames used by these I/O cases.
        #[cfg(not(target_os = "macos"))]
        {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;

            let os_with_prefix = |prefix: &[u8], suffix: &OsStr| -> OsString {
                let mut bytes = prefix.to_vec();
                bytes.extend_from_slice(suffix.as_bytes());
                OsString::from_vec(bytes)
            };

            let raw_src = root.join(OsStr::from_bytes(b"source\xff.txtpb"));
            fs::write(&raw_src, "target: \"t\"\n").unwrap();
            let raw_list = root.join(OsStr::from_bytes(b"list\xff.binpb"));
            fs::copy(&listing_metadata().list_paths["gf180mcuD"], &raw_list).unwrap();
            let raw_out_check = root.join(OsStr::from_bytes(b"drc\xff.binpb"));
            let raw_out_guide = root.join(OsStr::from_bytes(b"guide\xff.binpb"));
            let raw_out_opt = root.join(OsStr::from_bytes(b"opt\xff.binpb"));

            let mut args: Vec<OsString> = vec![
                os_with_prefix(b"--file=", raw_src.as_os_str()),
                OsString::from("--target=t"),
                OsString::from("--reader=t|gf180mcuD|1|1"),
                OsString::from("--known-pdk=gf180mcuD"),
                os_with_prefix(b"--list=t|gf180mcuD|", raw_list.as_os_str()),
            ];
            args.push(os_with_prefix(
                b"--out-check=gf180mcuD|drc|",
                raw_out_check.as_os_str(),
            ));
            args.push(os_with_prefix(
                b"--out-guidelines=gf180mcuD|",
                raw_out_guide.as_os_str(),
            ));
            args.push(os_with_prefix(
                b"--out-opt-out=electromigration|",
                raw_out_opt.as_os_str(),
            ));
            let mut stderr = Vec::new();
            assert_eq!(
                cli::run_os(&args, &mut stderr),
                0,
                "non-UTF-8 paths should succeed, stderr: {}",
                String::from_utf8_lossy(&stderr)
            );
            assert!(raw_out_check.exists());
            assert!(raw_out_guide.exists());
            assert!(raw_out_opt.exists());

            // Non-UTF-8 `@<argfile>` path opens and expands cleanly.
            let raw_argfile = root.join(OsStr::from_bytes(b"args\xff.args"));
            let mut argfile_lines = vec![
                format!("--file={}", src.display()),
                "--target=t".to_string(),
                "--reader=t|gf180mcuD|1|1".to_string(),
            ];
            argfile_lines.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
            fs::write(&raw_argfile, format!("{}\n", argfile_lines.join("\n"))).unwrap();
            let mut stderr = Vec::new();
            assert_eq!(
                cli::run_os(
                    &[os_with_prefix(b"@", raw_argfile.as_os_str())],
                    &mut stderr
                ),
                0,
                "non-UTF-8 @argfile path should succeed, stderr: {}",
                String::from_utf8_lossy(&stderr)
            );
        }

        // Non-UTF-8 data fields exit 2 with a "not UTF-8" error.
        let bad_data_cases: &[&[u8]] = &[
            b"--target=t\xff",
            b"--list=t\xff|gf180mcuD|list.binpb",
            b"--list=t|gf180\xff|list.binpb",
            b"--known-pdk=gf180\xff",
            b"--unfinished=gf180\xff",
            b"--reader=t\xff|gf180mcuD|1|1",
            b"--out-check=gf180\xff|drc|out.binpb",
            b"--out-check=gf180mcuD|drc\xff|out.binpb",
            b"--out-guidelines=gf180\xff|out.binpb",
            b"--out-transient-figures=gf180\xff|out.binpb",
            b"--out-opt-out=em\xff|out.binpb",
        ];
        for bad_arg in bad_data_cases {
            let mut argv: Vec<OsString> = vec![
                OsString::from(format!("--file={}", src.display())),
                OsString::from("--target=t"),
                OsString::from("--reader=t|gf180mcuD|1|1"),
            ];
            if !bad_arg.starts_with(b"--list=") {
                argv.extend(
                    cli_metadata_args_for(&[("t", &["gf180mcuD"])])
                        .into_iter()
                        .map(OsString::from),
                );
            }
            argv.push(OsString::from_vec(bad_arg.to_vec()));
            let mut stderr = Vec::new();
            let code = cli::run_os(&argv, &mut stderr);
            let printed = String::from_utf8_lossy(&stderr);
            assert_eq!(code, 2, "bad_arg={bad_arg:?}, stderr={printed:?}");
            assert_eq!(printed.lines().count(), 2, "stderr={printed:?}");
            assert!(
                printed.contains("not UTF-8"),
                "bad_arg={bad_arg:?}, stderr={printed:?}"
            );
        }

        // Unexpected non-UTF-8 positional argument exits 2 cleanly.
        let bad_os = vec![OsString::from_vec(vec![0xff, 0xfe])];
        let mut stderr = Vec::new();
        let code = cli::run_os(&bad_os, &mut stderr);
        let printed = String::from_utf8_lossy(&stderr);
        assert_eq!(code, 2, "stderr={printed:?}");
        assert_eq!(printed.lines().count(), 2, "stderr={printed:?}");
        assert!(
            printed.contains("unexpected argument"),
            "stderr={printed:?}"
        );
    }
}

#[test]
fn transient_figures_validation_and_extraction() {
    let meta = listing_metadata();
    let known: BTreeSet<String> = KNOWN_PDKS.iter().map(|s| (*s).to_string()).collect();

    // Valid figures across PDKs, including omitted `pdk` (all processes) and
    // multiple classes on one PDK, extracted sorted by device_class.
    let valid = format!(
        r#"
target: "t"
transient_figure {{
  pdk: "sky130A"
  device_class: "thick_oxide"
  peak: 1.05
  duty: 0.1
  why: "{WHY}"
}}
transient_figure {{
  pdk: "sky130A"
  device_class: "core"
  peak: 1.1
  duty: 0.05
  why: "why, with | and $ in it"
}}
transient_figure {{
  pdk: "gf180mcuD"
  device_class: "core"
  peak: 1.05
  duty: 0.05
  why: "{WHY}"
}}
"#
    );
    assert_eq!(problems(&valid), Vec::<String>::new());

    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(KNOWN_PDKS))]);
    let unfinished = BTreeSet::new();
    let ctx = ValidationContext {
        source: SOURCE,
        target: "t",
        readers: &readers,
        pdk_checks: &meta.pdk_checks,
        known_pdks: Some(&known),
        unfinished_pdks: &unfinished,
        item_checks: None,
        estimates: None,
    };
    let extracted = parse_and_extract(&valid, &ctx).expect("valid transient figures");
    let sky = &extracted.transient_figures["sky130A"].figures;
    assert_eq!(sky.len(), 2);
    assert_eq!(sky[0].device_class, "core");
    assert_eq!((sky[0].peak, sky[0].duty), (1.1, 0.05));
    assert_eq!(sky[0].why, "why, with | and $ in it");
    assert_eq!(sky[1].device_class, "thick_oxide");
    assert_eq!((sky[1].peak, sky[1].duty), (1.05, 0.1));
    let gf = &extracted.transient_figures["gf180mcuD"].figures;
    assert_eq!(gf.len(), 1);
    assert_eq!(gf[0].device_class, "core");

    // Omitting `pdk` applies to every process of the target.
    let all_pdks = format!(
        "target: \"t\"\ntransient_figure {{\n  device_class: \"core\"\n  peak: 1.05\n  duty: 0.05\n  why: \"{WHY}\"\n}}\n"
    );
    let extracted_all = parse_and_extract(&all_pdks, &ctx).expect("omitted pdk");
    for pdk in KNOWN_PDKS {
        assert_eq!(extracted_all.transient_figures[*pdk].figures.len(), 1);
        assert_eq!(
            extracted_all.transient_figures[*pdk].figures[0].device_class,
            "core"
        );
    }

    // A target without a layout states one where its voltage check runs on
    // a circuit alone, as both PDKs' does, in its circuit-only sign-off ...
    let layoutless =
        |text: &str, processes: &[&str], pdk_checks: Option<BTreeMap<String, PdkChecks>>| {
            problems_with(
                text,
                TestOpts {
                    readers: Some(BTreeMap::from([(
                        "t".to_string(),
                        TargetSpec {
                            processes: processes.iter().map(|p| (*p).to_string()).collect(),
                            layout: false,
                            spec: true,
                            pdk_checks: None,
                            pdk_estimates: None,
                        },
                    )])),
                    pdk_checks,
                    ..TestOpts::default()
                },
            )
        };
    for pdk in KNOWN_PDKS {
        assert!(
            meta.pdk_checks[*pdk]
                .implemented("voltages")
                .is_some_and(|rules| rules.circuit),
            "{pdk}'s voltage check runs on a circuit alone"
        );
    }
    assert_eq!(
        layoutless(&all_pdks, KNOWN_PDKS, None),
        Vec::<String>::new()
    );

    // ... and is refused one on each process where it runs only of a
    // layout's, of every process that the entry is of: here sky130A's.
    let layout_only_on = |only: &str| -> BTreeMap<String, PdkChecks> {
        meta.pdk_checks
            .iter()
            .map(|(pdk, checks)| {
                let mut checks = checks.clone();
                if pdk == only
                    && let Some(PdkCheckEntry::Implemented { spec, .. }) =
                        checks.entries.get_mut("voltages")
                {
                    spec.circuit = false;
                }
                (pdk.clone(), checks)
            })
            .collect()
    };
    let refused = [
        &format!("{SOURCE}:2:"),
        "t has no layout, whose voltage check alone holds a transient's figure",
    ];
    assert_one(
        &layoutless(&all_pdks, KNOWN_PDKS, Some(layout_only_on("sky130A"))),
        &refused,
    );
    let on = |pdk: &str| {
        format!(
            "target: \"t\"\ntransient_figure {{\n  pdk: \"{pdk}\"\n  device_class: \"core\"\n  peak: 1.05\n  duty: 0.05\n  why: \"{WHY}\"\n}}\n"
        )
    };
    assert_eq!(
        layoutless(
            &on("gf180mcuD"),
            KNOWN_PDKS,
            Some(layout_only_on("sky130A"))
        ),
        Vec::<String>::new()
    );
    assert_one(
        &layoutless(&on("sky130A"), KNOWN_PDKS, Some(layout_only_on("sky130A"))),
        &refused,
    );

    // An entry of a process that the target lacks is refused as such alone.
    assert_one(
        &layoutless(&on("sky130A"), &["gf180mcuD"], None),
        &["transient_figure: t has no parameters on sky130A, only on gf180mcuD"],
    );

    // Unsupported process / unknown PDK.
    let bad_pdk = format!(
        "target: \"t\"\ntransient_figure {{\n  pdk: \"ihp\"\n  device_class: \"core\"\n  peak: 1.05\n  duty: 0.05\n  why: \"{WHY}\"\n}}\n"
    );
    assert_one(
        &problems_with(
            &bad_pdk,
            TestOpts {
                known_pdks: None,
                ..TestOpts::default()
            },
        ),
        &[
            &format!("{SOURCE}:3:"),
            "transient_figure: t has no parameters on ihp, only on gf180mcuD, sky130A",
        ],
    );
    assert_one(
        &problems(&bad_pdk),
        &[&format!("{SOURCE}:3:"), "unknown pdk 'ihp'"],
    );

    // Malformed or missing device_class, peak, duty, and why.
    let bad_cases: &[(&str, &[&str])] = &[
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  peak: 1.1\n  duty: 0.05\n  why: \"w\"\n}\n",
            &["transient_figure has no device_class"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"co|re\"\n  peak: 1.1\n  duty: 0.05\n  why: \"w\"\n}\n",
            &[
                "blocks/example/example_exceptions.txtpb:4:",
                "isn't a device class's name",
            ],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \" core\"\n  peak: 1.1\n  duty: 0.05\n  why: \"w\"\n}\n",
            &["isn't a device class's name"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\\nx\"\n  peak: 1.1\n  duty: 0.05\n  why: \"w\"\n}\n",
            &["isn't a device class's name"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  duty: 0.05\n  why: \"w\"\n}\n",
            &["has no peak"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1\n  duty: 0.05\n  why: \"w\"\n}\n",
            &["has peak 1, not a finite number above 1"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: nan\n  duty: 0.05\n  why: \"w\"\n}\n",
            &["has peak nan, not a finite number above 1"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: inf\n  duty: 0.05\n  why: \"w\"\n}\n",
            &["has peak inf, not a finite number above 1"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1.1\n  why: \"w\"\n}\n",
            &["has no duty"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1.1\n  duty: 0\n  why: \"w\"\n}\n",
            &["has duty 0, not a finite fraction above 0 and below 1"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1.1\n  duty: 1.0\n  why: \"w\"\n}\n",
            &["has duty 1.0, not a finite fraction above 0 and below 1"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1.1\n  duty: 0.05\n  why: \" \"\n}\n",
            &["has a why that is blank"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1.1\n  duty: 0.05\n}\n",
            &["has a why that is blank"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1.1\n  duty: 0.05\n  why: \"a\\nb\"\n}\n",
            &["has a why that has a line feed"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1.1\n  duty: 0.05\n  why: \"a\\rb\"\n}\n",
            &["has a why that has a carriage return"],
        ),
        (
            "target: \"t\"\ntransient_figure {\n  pdk: \"sky130A\"\n  device_class: \"core\"\n  peak: 1.1\n  duty: 0.05\n  why: \"a\\u2028b\"\n}\n",
            &["has a why that has a line separator (U+2028)"],
        ),
    ];
    for (text, expected) in bad_cases {
        assert_one(&problems(text), expected);
    }

    // Duplicate (target, pdk, device_class) refused with line numbers.
    let dup = r#"target: "t"
transient_figure {
  pdk: "sky130A"
  device_class: "core"
  peak: 1.1
  duty: 0.05
  why: "first"
}
transient_figure {
  pdk: "sky130A"
  device_class: "core"
  peak: 1.2
  duty: 0.1
  why: "second"
}
"#;
    assert_one(
        &problems(dup),
        &[
            &format!("{SOURCE}:11:"),
            "t on sky130A gives a figure for 'core' more than once (first at line 4)",
        ],
    );

    // Conflicts with electromigration opt-out (which voltages follows).
    let with_opt_out = r#"target: "t"
unchecked {
  check: "electromigration"
  why: "no DC state or activity"
}
transient_figure {
  pdk: "sky130A"
  device_class: "core"
  peak: 1.1
  duty: 0.05
  why: "unreachable"
}
"#;
    assert_one(
        &problems(with_opt_out),
        &[
            &format!("{SOURCE}:6:"),
            "transient_figure: unchecked says, by electromigration's opt-out, which voltages follows, that voltages has nothing to read for t",
        ],
    );

    // Shared file: scoped to one target while another lacks a layout; extracted
    // only for the target that owns it.
    let shared_text = r#"target: "a"
target: "b"
transient_figure {
  target: "a"
  pdk: "sky130A"
  device_class: "core"
  peak: 1.1
  duty: 0.05
  why: "only a"
}
"#;
    let ab = ab_readers_custom(&["sky130A"], &["sky130A"], true, true, false, true);
    let ctx_a = ValidationContext {
        source: SOURCE,
        target: "a",
        readers: &ab,
        pdk_checks: &meta.pdk_checks,
        known_pdks: Some(&known),
        unfinished_pdks: &unfinished,
        item_checks: None,
        estimates: None,
    };
    let ctx_b = ValidationContext {
        target: "b",
        ..ctx_a
    };
    let ex_a = parse_and_extract(shared_text, &ctx_a).expect("a extracts its figure");
    let ex_b = parse_and_extract(shared_text, &ctx_b).expect("b extracts none");
    assert_eq!(ex_a.transient_figures["sky130A"].figures.len(), 1);
    assert!(ex_b.transient_figures["sky130A"].figures.is_empty());

    // In-memory validate_message checks transient_figure entries too.
    let msg = Exceptions {
        target: vec!["t".to_string()],
        transient_figure: vec![TransientFigureEntry {
            pdk: vec!["sky130A".to_string()],
            device_class: Some("core".to_string()),
            peak: Some(0.9),
            duty: Some(0.05),
            why: Some("too low".to_string()),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_one(
        &validate_message(&msg, &ctx).expect("valid caller"),
        &["has peak 0.9, not a finite number above 1"],
    );
}

#[test]
fn editing_transient_figure_only_changes_that_pdks_transient_figures_bytes() {
    let tmp = TempDir::new("tf_isolation");
    let root = tmp.path();
    let src = root.join("ex.txtpb");

    let run_extract = |text: &str, out_dir: &Path| {
        fs::write(&src, text).unwrap();
        let mut args = vec![
            format!("--file={}", src.display()),
            "--target=t".to_string(),
            "--reader=t|gf180mcuD,sky130A|1|1".to_string(),
        ];
        args.extend(cli_metadata_args_for(&[("t", KNOWN_PDKS)]));
        for pdk in KNOWN_PDKS {
            args.push(format!(
                "--out-check={pdk}|voltages|{}",
                out_dir.join(format!("{pdk}_voltages.binpb")).display()
            ));
            args.push(format!(
                "--out-guidelines={pdk}|{}",
                out_dir.join(format!("{pdk}_guidelines.binpb")).display()
            ));
            args.push(format!(
                "--out-transient-figures={pdk}|{}",
                out_dir
                    .join(format!("{pdk}_transient_figures.binpb"))
                    .display()
            ));
        }
        args.push(format!(
            "--out-opt-out=electromigration|{}",
            out_dir.join("opt_out.binpb").display()
        ));
        let mut stderr = Vec::new();
        let code = cli::run(&args, &mut stderr);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&stderr));
    };

    let text_a = r#"target: "t"
known_violation {
  check: "voltages"
  pdk: "sky130A"
  why: "kicked node"
  item { name: "mid: PMOS forward bias" at_most: 1.2 }
}
transient_figure {
  pdk: "gf180mcuD"
  device_class: "core"
  peak: 1.05
  duty: 0.05
  why: "gf reason"
}
transient_figure {
  pdk: "sky130A"
  device_class: "core"
  peak: 1.1
  duty: 0.05
  why: "sky reason one"
}
"#;
    let text_b = text_a.replace("sky reason one", "sky reason two");
    let dir_a = root.join("a");
    let dir_b = root.join("b");
    run_extract(text_a, &dir_a);
    run_extract(&text_b, &dir_b);

    // sky130A's transient_figures.binpb changes; every other output stays byte-for-byte identical.
    let sky_a = fs::read(dir_a.join("sky130A_transient_figures.binpb")).unwrap();
    let sky_b = fs::read(dir_b.join("sky130A_transient_figures.binpb")).unwrap();
    assert_ne!(sky_a, sky_b);
    let decoded = TransientFigures::decode_from_slice(&sky_b).unwrap();
    assert_eq!(decoded.figures.len(), 1);
    assert_eq!(decoded.figures[0].why, "sky reason two");

    for unchanged in [
        "gf180mcuD_transient_figures.binpb",
        "gf180mcuD_voltages.binpb",
        "sky130A_voltages.binpb",
        "gf180mcuD_guidelines.binpb",
        "sky130A_guidelines.binpb",
        "opt_out.binpb",
    ] {
        assert_eq!(
            fs::read(dir_a.join(unchanged)).unwrap(),
            fs::read(dir_b.join(unchanged)).unwrap(),
            "{unchanged} must stay unchanged"
        );
    }

    // Requesting --out-transient-figures for a PDK the target lacks exits 2.
    fs::write(&src, "target: \"t\"\n").unwrap();
    let mut bad_args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    bad_args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    bad_args.push(format!(
        "--out-transient-figures=sky130A|{}",
        root.join("bad.binpb").display()
    ));
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&bad_args, &mut stderr), 2);
    assert!(
        String::from_utf8_lossy(&stderr).contains("--out-transient-figures requests 'sky130A'")
    );
}

// =========================================================================
// What a target takes of Ledare's estimates: `estimate_decline` and
// `estimate_override`, validated as `check_estimates` in listing.bzl held
// `declined_estimates` and `estimate_overrides` when a BUILD file loaded,
// and extracted per process and kind, without reasons, and per process and
// reader, with them.
// =========================================================================

/// Estimates of the tests' own, as listing_bzl_test.bzl had them: a
/// mismatch of gf180mcuD's, one of both PDKs', a finger's stress of
/// gf180mcuD's, a column that the pool's planning reads, and of sky130A's
/// check figures one of one figure, one of several and a rule, which states
/// none; read by the spec, the voltage test, the sign-off test, the
/// electromigration test and the table.
fn test_estimates() -> Estimates {
    let spec =
        |pdks: &[&str], fills: &str, figures: &[&str], unit: &str, plans: bool| EstimateSpec {
            pdks: pdks.iter().map(|p| (*p).to_string()).collect(),
            fills: fills.to_string(),
            figures: figures.iter().map(|f| (*f).to_string()).collect(),
            unit: unit.to_string(),
            plans,
            readers: Vec::new(),
        };
    let estimates = BTreeMap::from([
        (
            "estimated_both".to_string(),
            spec(&["gf180mcuD", "sky130A"], "mismatch", &[], "% um", false),
        ),
        (
            "estimated_column".to_string(),
            spec(&["sky130A"], "signoff", &[], "times", true),
        ),
        (
            "estimated_figures".to_string(),
            spec(
                &["sky130A"],
                "signoff",
                &["core: nmos", "core: pmos"],
                "V",
                false,
            ),
        ),
        (
            "estimated_fraction".to_string(),
            spec(&["sky130A"], "signoff", &[], "%", false),
        ),
        (
            "estimated_mismatch".to_string(),
            spec(&["gf180mcuD"], "mismatch", &[], "% um", false),
        ),
        (
            "estimated_stress".to_string(),
            spec(
                &["gf180mcuD"],
                "stress",
                &[],
                "times the coefficients",
                false,
            ),
        ),
        (
            "estimated_well".to_string(),
            spec(&["sky130A"], "signoff", &[], "", false),
        ),
    ]);
    let set = |names: &[&str]| {
        names
            .iter()
            .map(|n| (*n).to_string())
            .collect::<BTreeSet<_>>()
    };
    let readers = BTreeMap::from([
        ("electromigration".to_string(), set(&["estimated_column"])),
        (
            "signoff".to_string(),
            set(&["estimated_fraction", "estimated_well"]),
        ),
        (
            "spec".to_string(),
            set(&["estimated_both", "estimated_mismatch", "estimated_stress"]),
        ),
        ("table".to_string(), estimates.keys().cloned().collect()),
        ("voltages".to_string(), set(&["estimated_figures"])),
    ]);
    Estimates { estimates, readers }
}

fn estimate_problems(text: &str, layout: bool, spec: bool, processes: &[&str]) -> Vec<String> {
    let estimates = test_estimates();
    problems_with(
        text,
        TestOpts {
            processes,
            layout,
            spec,
            estimates: Some(&estimates),
            ..TestOpts::default()
        },
    )
}

fn estimate_problems_of(text: &str) -> Vec<String> {
    estimate_problems(text, true, true, KNOWN_PDKS)
}

fn decline(estimate: &str, more: &str) -> String {
    format!("estimate_decline {{\n  estimate: \"{estimate}\"\n{more}  why: \"{WHY}\"\n}}\n")
}

fn override_of(estimate: &str, more: &str) -> String {
    format!("estimate_override {{\n  estimate: \"{estimate}\"\n{more}  why: \"{WHY}\"\n}}\n")
}

fn extract_estimates(
    text: &str,
    target: &str,
    readers: &BTreeMap<String, TargetSpec>,
) -> Extracted {
    let meta = listing_metadata();
    let known = known_pdks_set();
    let unfinished = BTreeSet::new();
    let estimates = test_estimates();
    let ctx = ValidationContext {
        source: SOURCE,
        target,
        readers,
        pdk_checks: &meta.pdk_checks,
        known_pdks: Some(&known),
        unfinished_pdks: &unfinished,
        item_checks: None,
        estimates: Some(&estimates),
    };
    parse_and_extract(text, &ctx).unwrap_or_else(|error| panic!("{text} extracts: {error}"))
}

#[test]
fn estimates_well_formed() {
    let valid = format!(
        "target: \"t\"\n{}{}{}{}{}{}",
        decline("estimated_mismatch", ""),
        decline("estimated_well", ""),
        override_of("estimated_both", "  pdk: \"sky130A\"\n  value: 3\n"),
        override_of("estimated_stress", "  value: 0.5\n"),
        override_of(
            "estimated_figures",
            "  figure { name: \"core: pmos\" value: 2.45 }\n  figure { name: \"core: nmos\" value: 1.9 }\n"
        ),
        override_of("estimated_column", "  value: 1\n"),
    );
    assert_eq!(estimate_problems_of(&valid), Vec::<String>::new());

    // A decline of an estimate of a check's figures with no figure, and of
    // a rule, which a block declines or lists the shortfalls of.
    let rule = format!(
        "target: \"t\"\n{}",
        decline("estimated_well", "  pdk: \"sky130A\"\n")
    );
    assert_eq!(estimate_problems_of(&rule), Vec::<String>::new());
}

#[test]
fn estimates_that_are_no_estimate_or_not_of_the_process() {
    assert_one(
        &estimate_problems_of(&format!("target: \"t\"\n{}", decline("estimated_none", ""))),
        &[
            &format!("{SOURCE}:3:"),
            "estimate_decline: 'estimated_none' is no estimate of any listed PDK; those are estimated_both, estimated_column, estimated_figures, estimated_fraction, estimated_mismatch, estimated_stress, estimated_well",
        ],
    );
    // Without a pdk, on each of the target's processes that has it, and
    // refused where none has it.
    assert_one(
        &estimate_problems(
            &format!("target: \"t\"\n{}", decline("estimated_figures", "")),
            true,
            true,
            &["gf180mcuD"],
        ),
        &["estimate_decline: t's estimated_figures is no estimate of gf180mcuD: it is sky130A's"],
    );
    // With a pdk, refused on each that lacks it.
    assert_one(
        &estimate_problems_of(&format!(
            "target: \"t\"\n{}",
            override_of("estimated_mismatch", "  pdk: \"sky130A\"\n  value: 2.5\n")
        )),
        &[
            &format!("{SOURCE}:4:"),
            "estimate_override: estimated_mismatch is no estimate of sky130A: it is gf180mcuD's",
        ],
    );
    // A process that the target lacks, or that is no PDK.
    assert_one(
        &estimate_problems(
            &format!(
                "target: \"t\"\n{}",
                override_of("estimated_mismatch", "  pdk: \"sky130A\"\n  value: 2.5\n")
            ),
            true,
            true,
            &["gf180mcuD"],
        ),
        &["estimate_override: t has no parameters on sky130A, only on gf180mcuD"],
    );
    assert_one(
        &estimate_problems_of(&format!(
            "target: \"t\"\n{}",
            decline("estimated_mismatch", "  pdk: \"tt\"\n")
        )),
        &["estimate_decline names unknown pdk 'tt'"],
    );
    assert_one(
        &estimate_problems_of("target: \"t\"\nestimate_decline {\n  why: \"w\"\n}\n"),
        &[&format!("{SOURCE}:2:"), "estimate_decline has no estimate"],
    );
}

#[test]
fn estimates_where_nothing_rests_on_them() {
    let mismatch = format!("target: \"t\"\n{}", decline("estimated_mismatch", ""));
    assert_one(
        &estimate_problems(&mismatch, true, false, KNOWN_PDKS),
        &[
            "estimate_decline: t's estimated_mismatch is a mismatch, which only a spec's Monte Carlo samples deal, but t has no spec",
        ],
    );
    let stress = format!("target: \"t\"\n{}", decline("estimated_stress", ""));
    assert_one(
        &estimate_problems(&stress, true, false, KNOWN_PDKS),
        &[
            "estimate_decline: t's estimated_stress is a finger's stress, which only a spec's simulations after layout give, but t has no spec",
        ],
    );
    assert_one(
        &estimate_problems(&stress, false, true, KNOWN_PDKS),
        &[
            "estimate_decline: t's estimated_stress is a finger's stress, which only a spec's simulations after layout give, but t has no layout",
        ],
    );
    let scaled = format!(
        "target: \"t\"\n{}",
        override_of("estimated_stress", "  pdk: \"gf180mcuD\"\n  value: 0.5\n")
    );
    assert_one(
        &estimate_problems(&scaled, false, true, KNOWN_PDKS),
        &[
            "estimate_override: t's estimated_stress is a finger's stress, which only a spec's simulations after layout give, but t has no layout",
        ],
    );
    let well = format!("target: \"t\"\n{}", decline("estimated_well", ""));
    assert_one(
        &estimate_problems(&well, false, true, KNOWN_PDKS),
        &[
            "estimate_decline: t's estimated_well is a check's figure, which only a layout's checks hold, but t has no layout",
        ],
    );
}

#[test]
fn estimate_overrides_figures() {
    let of = |estimate: &str, more: &str| {
        estimate_problems_of(&format!("target: \"t\"\n{}", override_of(estimate, more)))
    };
    assert_one(
        &of("estimated_well", "  pdk: \"sky130A\"\n  value: 2\n"),
        &[
            "estimate_override of estimated_well: estimated_well is a rule, which states no figure to give in its place: a target declines it, or lists what falls short of it",
        ],
    );
    for (more, part) in [
        (
            "  value: 0\n",
            "estimate_override of estimated_mismatch has value 0, not a number above 0 in % um, the estimate's unit; a target that wants none declines the estimate",
        ),
        ("  value: -1.0\n", "has value -1.0, not a number above 0"),
        ("  value: nan\n", "has value nan, not a number above 0"),
        (
            "",
            "estimate_override of estimated_mismatch has no value, the target's figure in place of the estimate's",
        ),
        (
            "  figure { name: \"core: pmos\" value: 0.3 }\n",
            "estimate_override of estimated_mismatch names figure 'core: pmos', but estimated_mismatch has one figure, named by the estimate alone: give value, a number in % um",
        ),
    ] {
        assert_one(&of("estimated_mismatch", more), &[part]);
    }
    for (more, part) in [
        (
            "  value: 2.0\n",
            "estimate_override of estimated_figures gives value 2.0, but estimated_figures has several figures, core: nmos, core: pmos: give a figure, its name and value in V, for each that the target gives its own figure for",
        ),
        (
            "",
            "estimate_override of estimated_figures gives no figure, but estimated_figures has several figures",
        ),
        (
            "  figure { name: \"thick_oxide: pmos\" value: 5.0 }\n",
            "estimate_override of estimated_figures names 'thick_oxide: pmos', which is no figure of estimated_figures; its figures are core: nmos, core: pmos",
        ),
        (
            "  figure { name: \"core: pmos\" value: 0 }\n",
            "estimate_override of estimated_figures gives core: pmos 0, not a number above 0 in V, the estimate's unit",
        ),
        (
            "  figure { name: \"core: pmos\" }\n",
            "estimate_override of estimated_figures gives figure 'core: pmos' no value",
        ),
        (
            "  figure { value: 1 }\n",
            "estimate_override of estimated_figures gives a figure with no name",
        ),
        (
            "  figure { name: \"core: pmos\" value: 2 }\n  figure { name: \"core: pmos\" value: 3 }\n",
            "estimate_override of estimated_figures gives figure 'core: pmos' more than once (first at line 4)",
        ),
    ] {
        assert_one(&of("estimated_figures", more), &[part]);
    }
    // A column above the PDK's hottest, which the pool's planning reads,
    // holds nothing more loosely than the hottest.
    assert_one(
        &of("estimated_column", "  value: 1.5\n"),
        &[
            "estimate_override of estimated_column has value 1.5, above 1 in times: a column above the PDK's hottest holds no wire or cut more loosely than the hottest, as a limit falls with temperature",
        ],
    );
}

#[test]
fn estimate_reasons_and_duplicates() {
    assert_one(
        &estimate_problems_of(
            "target: \"t\"\nestimate_decline {\n  estimate: \"estimated_mismatch\"\n  why: \" \"\n}\n",
        ),
        &[
            &format!("{SOURCE}:4:"),
            "estimate_decline of estimated_mismatch has a why that is blank",
        ],
    );
    assert_one(
        &estimate_problems_of(
            "target: \"t\"\nestimate_decline {\n  estimate: \"estimated_mismatch\"\n}\n",
        ),
        &["estimate_decline of estimated_mismatch has a why that is blank"],
    );
    assert_one(
        &estimate_problems_of(
            "target: \"t\"\nestimate_override {\n  estimate: \"estimated_mismatch\"\n  value: 2\n  why: \"a\\rb\"\n}\n",
        ),
        &["estimate_override of estimated_mismatch has a why that has a carriage return"],
    );
    let both = format!(
        "target: \"t\"\n{}{}",
        decline("estimated_both", ""),
        override_of("estimated_both", "  pdk: \"sky130A\"\n  value: 2.5\n")
    );
    assert_one(
        &estimate_problems_of(&both),
        &[
            &format!("{SOURCE}:6:"),
            "estimate_override: t on sky130A overrides estimated_both, which it declines too (line 2): a target declines an estimate or gives its own figure in its place, not both",
        ],
    );
    // Declining on one process and overriding on another is two choices.
    let apart = format!(
        "target: \"t\"\n{}{}",
        decline("estimated_both", "  pdk: \"gf180mcuD\"\n"),
        override_of("estimated_both", "  pdk: \"sky130A\"\n  value: 2.5\n")
    );
    assert_eq!(estimate_problems_of(&apart), Vec::<String>::new());
    let twice = format!(
        "target: \"t\"\n{}{}",
        decline("estimated_both", ""),
        decline("estimated_both", "  pdk: \"sky130A\"\n")
    );
    assert_one(
        &estimate_problems_of(&twice),
        &[
            "estimate_decline: t on sky130A declines estimated_both more than once (first at line 2)",
        ],
    );
    let overridden_twice = format!(
        "target: \"t\"\n{}{}",
        override_of("estimated_mismatch", "  value: 2\n"),
        override_of("estimated_mismatch", "  value: 3\n")
    );
    assert_one(
        &estimate_problems_of(&overridden_twice),
        &[
            "estimate_override: t on gf180mcuD overrides estimated_mismatch more than once (first at line 2)",
        ],
    );
}

#[test]
fn estimates_extracted_by_kind_and_reader() {
    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(KNOWN_PDKS))]);
    let text = format!(
        "target: \"t\"\n{}{}{}{}{}{}",
        decline("estimated_mismatch", ""),
        decline("estimated_well", ""),
        override_of("estimated_both", "  pdk: \"sky130A\"\n  value: 3\n"),
        override_of("estimated_stress", "  value: 0.5\n"),
        override_of(
            "estimated_figures",
            "  figure { name: \"core: pmos\" value: 2.45 }\n  figure { name: \"core: nmos\" value: 1.9 }\n"
        ),
        override_of("estimated_column", "  value: 0.5\n"),
    );
    let extracted = extract_estimates(&text, "t", &readers);
    let taken =
        |pdk: &str, kind: &str| extracted.taken[&(pdk.to_string(), kind.to_string())].clone();
    let names = |found: &TakenEstimates| -> (Vec<String>, Vec<(String, f64)>) {
        (
            found.declined.clone(),
            found
                .overridden
                .iter()
                .map(|o| (o.estimate.clone(), o.value))
                .collect(),
        )
    };
    assert_eq!(
        names(&taken("gf180mcuD", "mismatch")),
        (vec!["estimated_mismatch".to_string()], vec![])
    );
    assert_eq!(
        names(&taken("sky130A", "mismatch")),
        (vec![], vec![("estimated_both".to_string(), 3.0)])
    );
    assert_eq!(
        names(&taken("gf180mcuD", "stress")),
        (vec![], vec![("estimated_stress".to_string(), 0.5)])
    );
    assert_eq!(
        names(&taken("sky130A", "planned")),
        (vec![], vec![("estimated_column".to_string(), 0.5)])
    );
    // What no simulation reads, a check's figure that the planning doesn't
    // read, reaches none of the kinds.
    for kind in ESTIMATE_KINDS_FOR_TESTS {
        let found = taken("sky130A", kind);
        assert!(!found.declined.contains(&"estimated_well".to_string()));
        assert!(
            found
                .overridden
                .iter()
                .all(|o| o.estimate != "estimated_figures")
        );
    }
    assert_eq!(names(&taken("gf180mcuD", "planned")), (vec![], vec![]));

    let reasons =
        |pdk: &str, reader: &str| extracted.reasons[&(pdk.to_string(), reader.to_string())].clone();
    let spec = reasons("gf180mcuD", "spec");
    assert_eq!(
        spec.declined
            .iter()
            .map(|d| (d.estimate.as_str(), d.why.as_str()))
            .collect::<Vec<_>>(),
        vec![("estimated_mismatch", WHY)]
    );
    // The spec's reasons of a mismatch carry no figure: its reports give it.
    assert_eq!(spec.overridden.len(), 1);
    assert_eq!(spec.overridden[0].estimate, "estimated_stress");
    assert!(spec.overridden[0].figures.is_empty());
    let voltages = reasons("sky130A", "voltages");
    assert!(voltages.declined.is_empty());
    assert_eq!(voltages.overridden.len(), 1);
    assert_eq!(
        voltages.overridden[0]
            .figures
            .iter()
            .map(|f| (f.name.as_str(), f.value))
            .collect::<Vec<_>>(),
        vec![("core: nmos", 1.9), ("core: pmos", 2.45)]
    );
    let electromigration = reasons("sky130A", "electromigration");
    assert_eq!(
        electromigration.overridden[0]
            .figures
            .iter()
            .map(|f| (f.name.as_str(), f.value))
            .collect::<Vec<_>>(),
        vec![("", 0.5)]
    );
    let signoff = reasons("sky130A", "signoff");
    assert_eq!(
        signoff
            .declined
            .iter()
            .map(|d| d.estimate.as_str())
            .collect::<Vec<_>>(),
        vec!["estimated_well"]
    );
    let table = reasons("sky130A", "table");
    assert_eq!(
        table
            .declined
            .iter()
            .map(|d| d.estimate.as_str())
            .collect::<Vec<_>>(),
        vec!["estimated_well"]
    );
    assert_eq!(
        table
            .overridden
            .iter()
            .map(|o| o.estimate.as_str())
            .collect::<Vec<_>>(),
        vec!["estimated_both", "estimated_column", "estimated_figures"]
    );
    assert!(reasons("gf180mcuD", "voltages").overridden.is_empty());
}

/// The kinds of estimates that the simulations read, as the tests name them.
const ESTIMATE_KINDS_FOR_TESTS: [&str; 3] = ["mismatch", "planned", "stress"];

#[test]
fn estimates_taken_files_hold_no_reason_comment_or_other_entry() {
    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(KNOWN_PDKS))]);
    let text = format!(
        "target: \"t\"\n{}{}{}",
        decline("estimated_mismatch", ""),
        override_of("estimated_both", "  pdk: \"sky130A\"\n  value: 3\n"),
        override_of("estimated_column", "  value: 0.5\n"),
    );
    let before = extract_estimates(&text, "t", &readers);
    // A reason, a comment, an entry of another check, and an estimate that
    // no simulation reads, edited: no kind's bytes change.
    let edited = format!(
        "# a comment\ntarget: \"t\"\n{}{}{}{}unchecked {{\n  check: \"drops\"\n  why: \"w\"\n}}\n",
        decline("estimated_mismatch", "").replace(WHY, "another reason"),
        override_of("estimated_both", "  pdk: \"sky130A\"\n  value: 3\n").replace(WHY, "its own"),
        override_of("estimated_column", "  value: 0.5\n"),
        override_of("estimated_fraction", "  value: 2\n"),
    );
    let after = extract_estimates(&edited, "t", &readers);
    for (key, found) in &before.taken {
        assert_eq!(
            found.encode_to_vec(),
            after.taken[key].encode_to_vec(),
            "{key:?} keeps its bytes"
        );
    }
    assert_ne!(
        before.reasons[&("gf180mcuD".to_string(), "spec".to_string())].encode_to_vec(),
        after.reasons[&("gf180mcuD".to_string(), "spec".to_string())].encode_to_vec()
    );
    // An edit of a value reaches its kind on its process alone.
    let revalued = text.replace("value: 3", "value: 4");
    let after = extract_estimates(&revalued, "t", &readers);
    for (key, found) in &before.taken {
        let changed = found.encode_to_vec() != after.taken[key].encode_to_vec();
        assert_eq!(
            changed,
            *key == ("sky130A".to_string(), "mismatch".to_string()),
            "{key:?}"
        );
    }
    // A target with no estimate, as one with no exceptions file, takes an
    // empty file of each kind.
    let none = extract_estimates("target: \"t\"\n", "t", &readers);
    for found in none.taken.values() {
        assert!(found.encode_to_vec().is_empty());
    }
}

#[test]
fn estimates_of_a_shared_file_by_target() {
    let readers = BTreeMap::from([
        ("a".to_string(), TargetSpec::new(KNOWN_PDKS)),
        ("b".to_string(), TargetSpec::new(["gf180mcuD"])),
    ]);
    let text = format!(
        "target: \"a\"\ntarget: \"b\"\n{}{}",
        decline("estimated_mismatch", "  target: \"b\"\n"),
        override_of("estimated_both", "  value: 2\n"),
    );
    let a = extract_estimates(&text, "a", &readers);
    let b = extract_estimates(&text, "b", &readers);
    let key = ("gf180mcuD".to_string(), "mismatch".to_string());
    assert!(a.taken[&key].declined.is_empty());
    assert_eq!(a.taken[&key].overridden.len(), 1);
    assert_eq!(
        b.taken[&key].declined,
        vec!["estimated_mismatch".to_string()]
    );
    assert_eq!(b.taken[&key].overridden.len(), 1);
    assert!(
        !b.taken
            .contains_key(&("sky130A".to_string(), "mismatch".to_string()))
    );
    assert_eq!(
        a.taken[&("sky130A".to_string(), "mismatch".to_string())]
            .overridden
            .len(),
        1
    );
}

#[test]
fn estimates_in_memory() {
    use exceptions_rust_proto::ledare::{
        EstimateDeclineEntry, EstimateFigureEntry, EstimateOverrideEntry,
    };
    let meta = listing_metadata();
    let known = known_pdks_set();
    let unfinished = BTreeSet::new();
    let estimates = test_estimates();
    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(KNOWN_PDKS))]);
    let ctx = ValidationContext {
        source: SOURCE,
        target: "t",
        readers: &readers,
        pdk_checks: &meta.pdk_checks,
        known_pdks: Some(&known),
        unfinished_pdks: &unfinished,
        item_checks: None,
        estimates: Some(&estimates),
    };
    let message = Exceptions {
        target: vec!["t".to_string()],
        estimate_decline: vec![EstimateDeclineEntry {
            estimate: Some("estimated_mismatch".to_string()),
            why: Some(WHY.to_string()),
            ..Default::default()
        }],
        estimate_override: vec![EstimateOverrideEntry {
            estimate: Some("estimated_figures".to_string()),
            figure: vec![EstimateFigureEntry {
                name: Some("core: pmos".to_string()),
                value: Some(0.0),
                ..Default::default()
            }],
            why: Some(WHY.to_string()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = validate_message(&message, &ctx).expect("valid target");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("gives core: pmos 0.0, not a number above 0 in V"));
}

#[test]
fn cli_writes_estimate_files() {
    let tmp = TempDir::new("cli_estimates");
    let root = tmp.path();
    let src = root.join("t_exceptions.txtpb");
    fs::write(
        &src,
        format!(
            "target: \"t\"\n{}{}",
            decline("estimated_mismatch", ""),
            override_of("estimated_column", "  value: 0.5\n")
        ),
    )
    .unwrap();
    let estimates = test_estimates();
    let mut args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD,sky130A|1|1".to_string(),
    ];
    args.extend(cli_metadata_args_for(&[("t", KNOWN_PDKS)]));
    for (name, spec) in &estimates.estimates {
        args.push(format!(
            "--estimate={name}|{}|{}|{}|{}|{}",
            spec.pdks.join(","),
            spec.fills,
            spec.figures.join(","),
            spec.unit,
            if spec.plans { 1 } else { 0 }
        ));
    }
    for (reader, reads) in &estimates.readers {
        args.push(format!(
            "--estimate-reader={reader}|{}",
            reads.iter().cloned().collect::<Vec<_>>().join(",")
        ));
    }
    let mismatch = root.join("gf180mcuD/mismatch_estimates.binpb");
    let planned = root.join("sky130A/planned_estimates.binpb");
    let empty = root.join("sky130A/mismatch_estimates.binpb");
    let reasons = root.join("gf180mcuD/estimates_spec.binpb");
    args.extend([
        format!("--out-estimates=gf180mcuD|mismatch|{}", mismatch.display()),
        format!("--out-estimates=sky130A|planned|{}", planned.display()),
        format!("--out-estimates=sky130A|mismatch|{}", empty.display()),
        format!(
            "--out-estimate-reasons=gf180mcuD|spec|{}",
            reasons.display()
        ),
    ]);
    let mut stderr = Vec::new();
    assert_eq!(
        cli::run(&args, &mut stderr),
        0,
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    let found = TakenEstimates::decode_from_slice(&fs::read(&mismatch).unwrap()).unwrap();
    assert_eq!(found.declined, vec!["estimated_mismatch".to_string()]);
    let found = TakenEstimates::decode_from_slice(&fs::read(&planned).unwrap()).unwrap();
    assert_eq!(found.overridden[0].estimate, "estimated_column");
    assert_eq!(found.overridden[0].value, 0.5);
    assert!(fs::read(&empty).unwrap().is_empty());
    let found = EstimateReasons::decode_from_slice(&fs::read(&reasons).unwrap()).unwrap();
    assert_eq!(found.declined[0].why, WHY);

    // A kind or a reader that isn't one, or an estimate that a simulation
    // reads but isn't of one figure, exits 2.
    for (extra, words) in [
        (
            format!(
                "--out-estimates=gf180mcuD|signoff|{}",
                root.join("bad.binpb").display()
            ),
            "--out-estimates requests ('gf180mcuD', 'signoff')",
        ),
        (
            format!(
                "--out-estimate-reasons=gf180mcuD|nobody|{}",
                root.join("bad.binpb").display()
            ),
            "--out-estimate-reasons requests ('gf180mcuD', 'nobody')",
        ),
        (
            "--estimate=estimated_odd|gf180mcuD|mismatch|a,b|V|0".to_string(),
            "a simulation reads it, but it isn't of one figure",
        ),
        (
            "--estimate-reader=other|estimated_none".to_string(),
            "'estimated_none' is no --estimate",
        ),
    ] {
        let mut bad = args.clone();
        bad.push(extra);
        let mut stderr = Vec::new();
        assert_eq!(cli::run(&bad, &mut stderr), 2);
        let said = String::from_utf8_lossy(&stderr);
        assert!(said.contains(words), "{said}");
    }
}

/// A PDK's guideline matching rules are words: a stale name, which would
/// match no rule of the report's and quietly leave the PDK's guideline
/// among the rules, is refused, naming the word.
#[test]
fn a_pdk_list_s_guideline_matching_rules_are_words() {
    let list = |rule: &str| PdkList {
        name: "pdk".to_string(),
        guideline_matching_rules: vec![rule.to_string()],
        ..Default::default()
    };
    assert!(PdkChecks::from_pdk_list(&list("same_well")).is_ok());
    assert_eq!(
        PdkChecks::from_pdk_list(&list("same well"))
            .err()
            .as_deref(),
        Some(
            "PdkList guideline_matching_rules names `same well`, which is no matching rule's \
             name: a rule is named by its intent's word, `same_well`"
        )
    );
}

#[test]
fn per_reader_guidelines_and_estimates_validate_each_reader_against_its_own_pdk() {
    let dir = TempDir::new("per_reader_pdk");
    let root = dir.path();

    let make_well_bias = |basis: CheckBasis| CheckEntry {
        key: "well_bias".to_string(),
        title: "Well bias".to_string(),
        basis: buffa::EnumValue::Known(basis),
        reads_layout: true,
        kind: Some(CheckKind::Tool(Box::new(CheckTool {
            label: "//test:signoff".to_string(),
            shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
            ..Default::default()
        }))),
        ..Default::default()
    };

    // On shared_pdk: reader `a` has well_bias as a guideline, `end_dummies` as
    // a guideline matching rule, and `estimated_mismatch` as an estimate.
    // Reader `b` has well_bias as a rule, `end_dummies` as a rule, and no
    // estimates.
    let list_a = PdkList {
        name: "shared_pdk".to_string(),
        checks: vec![make_well_bias(CheckBasis::CHECK_BASIS_GUIDELINE)],
        estimates: vec![EstimateEntry {
            name: "estimated_mismatch".to_string(),
            fills: buffa::EnumValue::Known(EstimateFills::ESTIMATE_FILLS_MISMATCH),
            unit: "%".to_string(),
            ..Default::default()
        }],
        guideline_matching_rules: vec!["end_dummies".to_string()],
        ..Default::default()
    };
    let list_b = PdkList {
        name: "shared_pdk".to_string(),
        checks: vec![make_well_bias(CheckBasis::CHECK_BASIS_RULE)],
        ..Default::default()
    };
    let list_a_path = root.join("list_a.binpb");
    let list_b_path = root.join("list_b.binpb");
    fs::write(&list_a_path, list_a.encode_to_vec()).unwrap();
    fs::write(&list_b_path, list_b.encode_to_vec()).unwrap();

    let base_args = |file: &Path| {
        let mut args = vec![
            format!("--file={}", file.display()),
            "--target=a".to_string(),
            "--reader=a|shared_pdk|1|1".to_string(),
            "--reader=b|shared_pdk|1|1".to_string(),
            "--known-pdk=shared_pdk".to_string(),
            format!("--list=a|shared_pdk|{}", list_a_path.display()),
            format!("--list=b|shared_pdk|{}", list_b_path.display()),
        ];
        args.push(format!(
            "--out-estimates=shared_pdk|mismatch|{}",
            root.join("mismatch.binpb").display()
        ));
        args.push(format!(
            "--out-estimate-reasons=shared_pdk|spec|{}",
            root.join("estimates_spec.binpb").display()
        ));
        args.push(format!(
            "--out-estimate-reasons=shared_pdk|signoff|{}",
            root.join("estimates_signoff.binpb").display()
        ));
        args.push(format!(
            "--out-estimate-reasons=shared_pdk|table|{}",
            root.join("estimates_table.binpb").display()
        ));
        args
    };

    // Targeting each reader according to its own PDK succeeds.
    let valid_path = root.join("valid.txtpb");
    fs::write(
        &valid_path,
        format!(
            r#"target: "a"
target: "b"
guideline_decline {{
  check: "well_bias"
  pdk: "shared_pdk"
  target: "a"
  why: "{WHY}"
  item {{ name: "M1" }}
}}
known_violation {{
  check: "well_bias"
  pdk: "shared_pdk"
  target: "b"
  why: "{WHY}"
  item {{ name: "M1" }}
}}
guideline_decline {{
  check: "matching"
  pdk: "shared_pdk"
  target: "a"
  why: "{WHY}"
  item {{ name: "M1+M2: end_dummies" }}
}}
known_violation {{
  check: "matching"
  pdk: "shared_pdk"
  target: "b"
  why: "{WHY}"
  item {{ name: "M1+M2: end_dummies" }}
}}
estimate_decline {{
  estimate: "estimated_mismatch"
  pdk: "shared_pdk"
  target: "a"
  why: "{WHY}"
}}
"#
        ),
    )
    .unwrap();
    let mut stderr = Vec::new();
    assert_eq!(
        cli::run(&base_args(&valid_path), &mut stderr),
        0,
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    let found =
        TakenEstimates::decode_from_slice(&fs::read(root.join("mismatch.binpb")).unwrap()).unwrap();
    assert_eq!(found.declined, vec!["estimated_mismatch".to_string()]);
    let spec_reasons =
        EstimateReasons::decode_from_slice(&fs::read(root.join("estimates_spec.binpb")).unwrap())
            .unwrap();
    assert_eq!(spec_reasons.declined.len(), 1);
    assert_eq!(spec_reasons.declined[0].estimate, "estimated_mismatch");
    let signoff_reasons = EstimateReasons::decode_from_slice(
        &fs::read(root.join("estimates_signoff.binpb")).unwrap(),
    )
    .unwrap();
    assert!(signoff_reasons.declined.is_empty());
    let table_reasons =
        EstimateReasons::decode_from_slice(&fs::read(root.join("estimates_table.binpb")).unwrap())
            .unwrap();
    assert_eq!(table_reasons.declined.len(), 1);

    // Applying a known_violation to both `a` and `b` fails only for `a` (guideline).
    let mixed_check = root.join("mixed_check.txtpb");
    fs::write(
        &mixed_check,
        format!(
            r#"target: "a"
target: "b"
known_violation {{
  check: "well_bias"
  pdk: "shared_pdk"
  why: "{WHY}"
  item {{ name: "M1" }}
}}
"#
        ),
    )
    .unwrap();
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&base_args(&mixed_check), &mut stderr), 1);
    let said = String::from_utf8_lossy(&stderr);
    assert!(
        said.contains("known_violation: a on shared_pdk lists guideline well_bias's 'M1'; use guideline_decline"),
        "{said}"
    );
    assert!(!said.contains("b on shared_pdk"), "{said}");

    // Applying a matching guideline_decline to both fails only for `b` (rule).
    let mixed_matching = root.join("mixed_matching.txtpb");
    fs::write(
        &mixed_matching,
        format!(
            r#"target: "a"
target: "b"
guideline_decline {{
  check: "matching"
  pdk: "shared_pdk"
  why: "{WHY}"
  item {{ name: "M1+M2: end_dummies" }}
}}
"#
        ),
    )
    .unwrap();
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&base_args(&mixed_matching), &mut stderr), 1);
    let said = String::from_utf8_lossy(&stderr);
    assert!(
        said.contains("guideline_decline: b on shared_pdk lists rule matching's 'M1+M2: end_dummies'; use known_violation"),
        "{said}"
    );
    assert!(!said.contains("a on shared_pdk"), "{said}");

    // Declining `estimated_mismatch` on `b` (whose PDK lacks it) fails naming `b`.
    let bad_est = root.join("bad_est.txtpb");
    fs::write(
        &bad_est,
        format!(
            r#"target: "a"
target: "b"
estimate_decline {{
  estimate: "estimated_mismatch"
  pdk: "shared_pdk"
  why: "{WHY}"
}}
"#
        ),
    )
    .unwrap();
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&base_args(&bad_est), &mut stderr), 1);
    let said = String::from_utf8_lossy(&stderr);
    assert!(
        said.contains("estimate_decline: b's estimated_mismatch is no estimate of shared_pdk"),
        "{said}"
    );
    assert!(!said.contains("a's estimated_mismatch"), "{said}");

    // Removed estimate flags and malformed PdkList estimate entries exit 2.
    for (extra, expected) in [
        (
            "--estimate-spec=estimated_x|mismatch||%|0",
            "unexpected option \"--estimate-spec\"",
        ),
        (
            "--reader-pdk-estimates=ghost|shared_pdk|",
            "unexpected option \"--reader-pdk-estimates\"",
        ),
    ] {
        let mut bad = base_args(&valid_path);
        bad.push(extra.to_string());
        let mut stderr = Vec::new();
        assert_eq!(cli::run(&bad, &mut stderr), 2);
        let said = String::from_utf8_lossy(&stderr);
        assert!(said.contains(expected), "{said}");
    }

    let bad_list = PdkList {
        name: "shared_pdk".to_string(),
        checks: vec![make_well_bias(CheckBasis::CHECK_BASIS_RULE)],
        estimates: vec![EstimateEntry {
            name: "estimated_mismatch".to_string(),
            fills: buffa::EnumValue::Known(EstimateFills::ESTIMATE_FILLS_UNSPECIFIED),
            ..Default::default()
        }],
        ..Default::default()
    };
    let bad_list_path = root.join("bad_list.binpb");
    fs::write(&bad_list_path, bad_list.encode_to_vec()).unwrap();
    let bad_args = vec![
        format!("--file={}", valid_path.display()),
        "--target=a".to_string(),
        "--reader=a|shared_pdk|1|1".to_string(),
        format!("--list=a|shared_pdk|{}", bad_list_path.display()),
    ];
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&bad_args, &mut stderr), 2);
    let said = String::from_utf8_lossy(&stderr);
    assert!(
        said.contains("PdkList estimate 'estimated_mismatch' has unspecified fills"),
        "{said}"
    );
}

#[test]
fn unimplemented_and_spec_held_checks_are_refused() {
    // high_voltage_wells is unimplemented on gf180mcuD, implemented on sky130A.
    assert_one(
        &problems(&entry_text(
            "known_violation",
            "high_voltage_wells",
            "gf180mcuD",
            "vdd",
            None,
            WHY,
        )),
        &[
            &format!("{SOURCE}:3:"),
            "known_violation on gf180mcuD lists high_voltage_wells, which is unimplemented",
        ],
    );
    // top_metal_for_supply_and_ground is spec-held on gf180mcuD.
    assert_one(
        &problems(&entry_text(
            "guideline_decline",
            "top_metal_for_supply_and_ground",
            "gf180mcuD",
            "vdd",
            None,
            WHY,
        )),
        &[
            &format!("{SOURCE}:3:"),
            "guideline_decline on gf180mcuD lists top_metal_for_supply_and_ground, which is held by the block's spec",
        ],
    );
    // unchecked refuses both unimplemented and spec-held entries.
    let aging_probs = problems("target: \"t\"\nunchecked { check: \"aging\" why: \"w\" }\n");
    assert_eq!(aging_probs.len(), 2, "{aging_probs:?}");
    assert!(
        aging_probs[0].contains("unchecked: aging is unimplemented on gf180mcuD"),
        "{aging_probs:?}"
    );
    assert!(
        aging_probs[1].contains("unchecked: aging is unimplemented on sky130A"),
        "{aging_probs:?}"
    );
    assert_one(
        &problems_with(
            "target: \"t\"\nunchecked { check: \"top_metal_for_supply_and_ground\" why: \"w\" }\n",
            TestOpts {
                processes: &["gf180mcuD"],
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:2:"),
            "unchecked: top_metal_for_supply_and_ground is held by the block's spec on gf180mcuD",
        ],
    );
}

#[test]
fn pool_opt_out_without_electromigration_check() {
    // A custom PDK with `voltages` following the `electromigration` pool's
    // opt_out_key, and NO `electromigration` check entry.
    let list = PdkList {
        name: "voltages_only".to_string(),
        checks: vec![CheckEntry {
            key: "voltages".to_string(),
            title: "Voltages".to_string(),
            basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
            shortfall_uses_figure: true,
            reads_layout: true,
            opt_out: true,
            opt_out_follows: "electromigration".to_string(),
            kind: Some(CheckKind::Tool(Box::new(CheckTool {
                label: "//test:voltages".to_string(),
                shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
                reads_pools: vec![buffa::EnumValue::Known(
                    PoolKind::POOL_KIND_ELECTROMIGRATION,
                )],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        pools: vec![PoolEntry {
            kind: buffa::EnumValue::Known(PoolKind::POOL_KIND_ELECTROMIGRATION),
            opt_out_key: "electromigration".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pc = PdkChecks::from_pdk_list(&list).expect("valid voltages_only list");
    let pdk_checks = BTreeMap::from([("voltages_only".to_string(), pc)]);
    let readers = BTreeMap::from([("t".to_string(), TargetSpec::new(["voltages_only"]))]);
    let known = BTreeSet::from(["voltages_only".to_string()]);
    let empty_unfinished = BTreeSet::new();
    let ctx = ValidationContext {
        source: SOURCE,
        target: "t",
        readers: &readers,
        pdk_checks: &pdk_checks,
        known_pdks: Some(&known),
        unfinished_pdks: &empty_unfinished,
        item_checks: None,
        estimates: None,
    };

    let opted_text =
        "target: \"t\"\nunchecked { check: \"electromigration\" why: \"no DC operating point\" }\n";
    let extracted = parse_and_extract(opted_text, &ctx).expect("pool opt-out validates");
    assert_eq!(
        extracted.checks[&("voltages_only".to_string(), "voltages".to_string())]
            .unchecked_why
            .as_deref(),
        Some("no DC operating point")
    );
    assert!(
        !extracted
            .checks
            .contains_key(&("voltages_only".to_string(), "electromigration".to_string()))
    );
    let em_opt = opt_out_message(&extracted, "electromigration");
    assert_eq!(em_opt.check, "electromigration");
    assert_eq!(em_opt.unchecked_why.as_deref(), Some("unchecked"));

    // Listing a shortfall against the pool opt-out key itself is refused.
    let bad_em = entry_text(
        "known_violation",
        "electromigration",
        "voltages_only",
        "vdd: m1",
        Some("1.2"),
        WHY,
    );
    let probs = parse_problems(&bad_em, &ctx).expect("valid target");
    assert_one(&probs, &["'electromigration' is no check"]);

    // Combining the pool opt-out with a voltages shortfall is refused.
    let conflict = format!(
        "{opted_text}known_violation {{\n  check: \"voltages\"\n  pdk: \"voltages_only\"\n  why: \"w\"\n  item {{ name: \"M1: V_GS\" at_most: 1.2 }}\n}}\n"
    );
    let probs = parse_problems(&conflict, &ctx).expect("valid target");
    assert_one(
        &probs,
        &[
            "by electromigration's opt-out, which voltages follows, that voltages has nothing to read for t",
        ],
    );
}

#[test]
fn per_pdk_unfinished_and_item_basis_from_pdk_list() {
    let make_list = |name: &str, unfinished: bool| PdkList {
        name: name.to_string(),
        checks: vec![CheckEntry {
            key: "custom_check".to_string(),
            title: "Custom check".to_string(),
            basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
            item_basis: BTreeMap::from([(
                "soft_item".to_string(),
                buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_GUIDELINE),
            )]),
            reads_layout: true,
            unfinished,
            kind: Some(CheckKind::Tool(Box::new(CheckTool {
                label: "//test:custom".to_string(),
                shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pdk_checks = BTreeMap::from([
        (
            "pdk_a".to_string(),
            PdkChecks::from_pdk_list(&make_list("pdk_a", true)).unwrap(),
        ),
        (
            "pdk_b".to_string(),
            PdkChecks::from_pdk_list(&make_list("pdk_b", false)).unwrap(),
        ),
    ]);
    fn accept_all(_: &str) -> Option<String> {
        None
    }
    let validators = BTreeMap::from([("custom_check".to_string(), accept_all as ItemValidator)]);

    // `custom_check` is unfinished on pdk_a (requires unfinished_pdks) but not on pdk_b.
    let on_a = entry_text(
        "known_violation",
        "custom_check",
        "pdk_a",
        "hard_item",
        None,
        WHY,
    );
    let on_b = entry_text(
        "known_violation",
        "custom_check",
        "pdk_b",
        "hard_item",
        None,
        WHY,
    );
    assert_one(
        &problems_with(
            &on_a,
            TestOpts {
                processes: &["pdk_a", "pdk_b"],
                pdk_checks: Some(pdk_checks.clone()),
                known_pdks: Some(BTreeSet::from(["pdk_a".to_string(), "pdk_b".to_string()])),
                item_checks: Some(validators.clone()),
                ..Default::default()
            },
        ),
        &["pdk_a", "unfinished"],
    );
    assert_eq!(
        problems_with(
            &on_b,
            TestOpts {
                processes: &["pdk_a", "pdk_b"],
                pdk_checks: Some(pdk_checks.clone()),
                known_pdks: Some(BTreeSet::from(["pdk_a".to_string(), "pdk_b".to_string()])),
                item_checks: Some(validators.clone()),
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );

    // `item_basis` overrides the entry's rule basis to guideline for `soft_item`.
    let soft_decline = entry_text(
        "guideline_decline",
        "custom_check",
        "pdk_b",
        "soft_item",
        None,
        WHY,
    );
    assert_eq!(
        problems_with(
            &soft_decline,
            TestOpts {
                processes: &["pdk_b"],
                pdk_checks: Some(pdk_checks.clone()),
                known_pdks: Some(BTreeSet::from(["pdk_b".to_string()])),
                item_checks: Some(validators.clone()),
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );
    let soft_violation = entry_text(
        "known_violation",
        "custom_check",
        "pdk_b",
        "soft_item",
        None,
        WHY,
    );
    assert_one(
        &problems_with(
            &soft_violation,
            TestOpts {
                processes: &["pdk_b"],
                pdk_checks: Some(pdk_checks),
                known_pdks: Some(BTreeSet::from(["pdk_b".to_string()])),
                item_checks: Some(validators),
                ..Default::default()
            },
        ),
        &["lists guideline custom_check's 'soft_item'; use guideline_decline"],
    );
}

#[test]
fn cli_refuses_colliding_output_paths() {
    let tmp = TempDir::new("cli_output_collision");
    let root = tmp.path();
    let src = root.join("t_exceptions.txtpb");
    fs::write(&src, "target: \"t\"\n").unwrap();

    // A hand-crafted PdkList declaring a check named `guidelines` (which
    // Starlark refuses, but the CLI must also refuse as a second guard if two
    // output flags target the same file path).
    let list = PdkList {
        name: "custom_pdk".to_string(),
        checks: vec![CheckEntry {
            key: "guidelines".to_string(),
            title: "Guidelines".to_string(),
            basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
            reads_layout: true,
            kind: Some(CheckKind::Tool(Box::new(CheckTool {
                label: "//test:guidelines".to_string(),
                shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let list_path = root.join("custom_list.binpb");
    fs::write(&list_path, list.encode_to_vec()).unwrap();

    // Direct path collision: --out-check and --out-guidelines name the same file.
    let colliding = root.join("out/guidelines.binpb");
    let other_out = root.join("out/drops.binpb");
    let args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|custom_pdk|1|1".to_string(),
        "--known-pdk=custom_pdk".to_string(),
        format!("--list=t|custom_pdk|{}", list_path.display()),
        format!("--out-check=custom_pdk|drops|{}", other_out.display()),
        format!("--out-check=custom_pdk|guidelines|{}", colliding.display()),
        format!("--out-guidelines=custom_pdk|{}", colliding.display()),
    ];
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&args, &mut stderr), 2);
    let printed = String::from_utf8_lossy(&stderr);
    assert!(
        printed.contains("is requested more than once")
            && printed.contains("--out-check=custom_pdk|guidelines")
            && printed.contains("--out-guidelines=custom_pdk"),
        "stderr={printed}"
    );
    assert!(
        !colliding.exists() && !other_out.exists(),
        "no output files may be written on path collision"
    );

    // Lexical `./` collision: --out-check and --out-transient-figures resolve to
    // the same path.
    let tf_path = root.join("out/transient_figures.binpb");
    let tf_dot_path = root.join("out/./transient_figures.binpb");
    let args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|custom_pdk|1|1".to_string(),
        "--known-pdk=custom_pdk".to_string(),
        format!("--list=t|custom_pdk|{}", list_path.display()),
        format!("--out-check=custom_pdk|drops|{}", tf_path.display()),
        format!(
            "--out-transient-figures=custom_pdk|{}",
            tf_dot_path.display()
        ),
    ];
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&args, &mut stderr), 2);
    let printed = String::from_utf8_lossy(&stderr);
    assert!(
        printed.contains("is requested more than once")
            && printed.contains("--out-check=custom_pdk|drops")
            && printed.contains("--out-transient-figures=custom_pdk"),
        "stderr={printed}"
    );
    assert!(!tf_path.exists());

    // Relative path vs same file's absolute path (resolved against cwd).
    let cwd = std::env::current_dir().expect("current_dir");
    let rel_name = "shared_collision_test.binpb";
    let abs_same = cwd.join(rel_name);
    let args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|custom_pdk|1|1".to_string(),
        "--known-pdk=custom_pdk".to_string(),
        format!("--list=t|custom_pdk|{}", list_path.display()),
        format!("--out-check=custom_pdk|drops|{rel_name}"),
        format!("--out-guidelines=custom_pdk|{}", abs_same.display()),
    ];
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&args, &mut stderr), 2);
    let printed = String::from_utf8_lossy(&stderr);
    assert!(
        printed.contains("is requested more than once")
            && printed.contains("--out-check=custom_pdk|drops")
            && printed.contains("--out-guidelines=custom_pdk"),
        "stderr={printed}"
    );
    assert!(!abs_same.exists());

    // `..` parent-segment alias: `shared.binpb` vs `nested/../shared.binpb`.
    let args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|custom_pdk|1|1".to_string(),
        "--known-pdk=custom_pdk".to_string(),
        format!("--list=t|custom_pdk|{}", list_path.display()),
        format!("--out-check=custom_pdk|drops|{rel_name}"),
        format!("--out-guidelines=custom_pdk|nested/../{rel_name}"),
    ];
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&args, &mut stderr), 2);
    let printed = String::from_utf8_lossy(&stderr);
    assert!(
        printed.contains("is requested more than once")
            && printed.contains("--out-check=custom_pdk|drops")
            && printed.contains("--out-guidelines=custom_pdk"),
        "stderr={printed}"
    );
    assert!(!abs_same.exists());
}

#[test]
fn pool_opt_out_key_with_check_opt_out_false() {
    let tmp = TempDir::new("pool_em_default_opt_out");
    let root = tmp.path();

    // `electromigration` check plans the pool with default `opt_out = false`,
    // while `electromigration_pool` declares `opt_out_key = "electromigration"`.
    let em_check = CheckEntry {
        key: "electromigration".to_string(),
        title: "Electromigration".to_string(),
        basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
        shortfall_uses_figure: true,
        reads_layout: true,
        opt_out: false,
        kind: Some(CheckKind::Tool(Box::new(CheckTool {
            label: "//test:em".to_string(),
            shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
            reads_pools: vec![buffa::EnumValue::Known(
                PoolKind::POOL_KIND_ELECTROMIGRATION,
            )],
            plans_pool: buffa::EnumValue::Known(PoolKind::POOL_KIND_ELECTROMIGRATION),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let voltages_check = CheckEntry {
        key: "voltages".to_string(),
        title: "Voltages".to_string(),
        basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
        shortfall_uses_figure: true,
        reads_layout: true,
        opt_out: true,
        opt_out_follows: "electromigration".to_string(),
        kind: Some(CheckKind::Tool(Box::new(CheckTool {
            label: "//test:voltages".to_string(),
            shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
            reads_pools: vec![buffa::EnumValue::Known(
                PoolKind::POOL_KIND_ELECTROMIGRATION,
            )],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let em_pool = PoolEntry {
        kind: buffa::EnumValue::Known(PoolKind::POOL_KIND_ELECTROMIGRATION),
        opt_out_key: "electromigration".to_string(),
        ..Default::default()
    };

    // Case 1: with a follower (`voltages`) following the pool's opt_out_key.
    // Case 2: without any follower, requesting `--out-opt-out=electromigration`.
    for (tag, checks) in [
        ("with_follower", vec![em_check.clone(), voltages_check]),
        ("solo", vec![em_check]),
    ] {
        let list = PdkList {
            name: "pdk_em".to_string(),
            checks,
            pools: vec![em_pool.clone()],
            ..Default::default()
        };
        let list_path = root.join(format!("{tag}_list.binpb"));
        fs::write(&list_path, list.encode_to_vec()).unwrap();

        // Target-only exceptions file (no unchecked entry) extracts cleanly.
        let empty_src = root.join(format!("{tag}_empty.txtpb"));
        fs::write(&empty_src, "target: \"t\"\n").unwrap();
        let em_out = root.join(format!("{tag}_empty_em.binpb"));
        let opt_out = root.join(format!("{tag}_empty_opt.binpb"));
        let mut args = vec![
            format!("--file={}", empty_src.display()),
            "--target=t".to_string(),
            "--reader=t|pdk_em|1|1".to_string(),
            "--known-pdk=pdk_em".to_string(),
            format!("--list=t|pdk_em|{}", list_path.display()),
            format!("--out-check=pdk_em|electromigration|{}", em_out.display()),
            format!("--out-opt-out=electromigration|{}", opt_out.display()),
        ];
        let v_out = root.join(format!("{tag}_empty_voltages.binpb"));
        if tag == "with_follower" {
            args.push(format!("--out-check=pdk_em|voltages|{}", v_out.display()));
        }
        let mut stderr = Vec::new();
        assert_eq!(
            cli::run(&args, &mut stderr),
            0,
            "{tag} empty failed: {}",
            String::from_utf8_lossy(&stderr)
        );
        let opt_msg = CheckExceptions::decode_from_slice(&fs::read(&opt_out).unwrap()).unwrap();
        assert_eq!(opt_msg.unchecked_why, None);

        // `unchecked { check: "electromigration" ... }` validates and propagates.
        let opted_src = root.join(format!("{tag}_opted.txtpb"));
        fs::write(
            &opted_src,
            "target: \"t\"\nunchecked { check: \"electromigration\" why: \"no DC state\" }\n",
        )
        .unwrap();
        let em_out = root.join(format!("{tag}_opted_em.binpb"));
        let opt_out = root.join(format!("{tag}_opted_opt.binpb"));
        let mut args = vec![
            format!("--file={}", opted_src.display()),
            "--target=t".to_string(),
            "--reader=t|pdk_em|1|1".to_string(),
            "--known-pdk=pdk_em".to_string(),
            format!("--list=t|pdk_em|{}", list_path.display()),
            format!("--out-check=pdk_em|electromigration|{}", em_out.display()),
            format!("--out-opt-out=electromigration|{}", opt_out.display()),
        ];
        let v_out = root.join(format!("{tag}_opted_voltages.binpb"));
        if tag == "with_follower" {
            args.push(format!("--out-check=pdk_em|voltages|{}", v_out.display()));
        }
        let mut stderr = Vec::new();
        assert_eq!(
            cli::run(&args, &mut stderr),
            0,
            "{tag} opted failed: {}",
            String::from_utf8_lossy(&stderr)
        );
        let em_msg = CheckExceptions::decode_from_slice(&fs::read(&em_out).unwrap()).unwrap();
        assert_eq!(em_msg.unchecked_why.as_deref(), Some("no DC state"));
        let opt_msg = CheckExceptions::decode_from_slice(&fs::read(&opt_out).unwrap()).unwrap();
        assert_eq!(opt_msg.unchecked_why.as_deref(), Some("unchecked"));
        if tag == "with_follower" {
            let v_msg = CheckExceptions::decode_from_slice(&fs::read(&v_out).unwrap()).unwrap();
            assert_eq!(v_msg.unchecked_why.as_deref(), Some("no DC state"));
        }
    }
}

#[test]
fn unchecked_on_one_pdk_does_not_mask_unimplemented_or_spec_held_on_another() {
    let list_a = PdkList {
        name: "pdk_a".to_string(),
        checks: vec![CheckEntry {
            key: "analog_check".to_string(),
            title: "Analog check".to_string(),
            basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
            reads_layout: true,
            opt_out: true,
            kind: Some(CheckKind::Tool(Box::new(CheckTool {
                label: "//test:analog".to_string(),
                shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let list_b = PdkList {
        name: "pdk_b".to_string(),
        checks: vec![CheckEntry {
            key: "analog_check".to_string(),
            title: "Analog check".to_string(),
            kind: Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
                reason: "not modeled on pdk_b".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let list_c = PdkList {
        name: "pdk_c".to_string(),
        checks: vec![CheckEntry {
            key: "analog_check".to_string(),
            title: "Analog check".to_string(),
            basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_GUIDELINE),
            kind: Some(CheckKind::SpecHeld(Box::new(SpecHeldCheck {
                source: "PDK C section 4".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pdk_checks = BTreeMap::from([
        (
            "pdk_a".to_string(),
            PdkChecks::from_pdk_list(&list_a).unwrap(),
        ),
        (
            "pdk_b".to_string(),
            PdkChecks::from_pdk_list(&list_b).unwrap(),
        ),
        (
            "pdk_c".to_string(),
            PdkChecks::from_pdk_list(&list_c).unwrap(),
        ),
    ]);
    let known = BTreeSet::from([
        "pdk_a".to_string(),
        "pdk_b".to_string(),
        "pdk_c".to_string(),
    ]);
    let text = "target: \"t\"\nunchecked { check: \"analog_check\" why: \"no DC\" }\n";

    // On pdk_a alone, the opt-out is accepted.
    assert_eq!(
        problems_with(
            text,
            TestOpts {
                processes: &["pdk_a"],
                pdk_checks: Some(pdk_checks.clone()),
                known_pdks: Some(known.clone()),
                ..Default::default()
            },
        ),
        Vec::<String>::new()
    );

    // On pdk_a + pdk_b, pdk_b's unimplemented entry must not be masked by pdk_a.
    assert_one(
        &problems_with(
            text,
            TestOpts {
                processes: &["pdk_a", "pdk_b"],
                pdk_checks: Some(pdk_checks.clone()),
                known_pdks: Some(known.clone()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:2:"),
            "unchecked: analog_check is unimplemented on pdk_b: not modeled on pdk_b",
        ],
    );

    // On pdk_a + pdk_c, pdk_c's spec_held entry must not be masked by pdk_a.
    assert_one(
        &problems_with(
            text,
            TestOpts {
                processes: &["pdk_a", "pdk_c"],
                pdk_checks: Some(pdk_checks.clone()),
                known_pdks: Some(known.clone()),
                ..Default::default()
            },
        ),
        &[
            &format!("{SOURCE}:2:"),
            "unchecked: analog_check is held by the block's spec on pdk_c (PDK C section 4), not an opt-out check",
        ],
    );

    // On pdk_a + pdk_b + pdk_c, both pdk_b and pdk_c are reported.
    let both = problems_with(
        text,
        TestOpts {
            processes: &["pdk_a", "pdk_b", "pdk_c"],
            pdk_checks: Some(pdk_checks.clone()),
            known_pdks: Some(known.clone()),
            ..Default::default()
        },
    );
    assert_eq!(both.len(), 2, "{both:?}");
    assert!(
        both[0].contains("unchecked: analog_check is unimplemented on pdk_b"),
        "{both:?}"
    );
    assert!(
        both[1].contains("unchecked: analog_check is held by the block's spec on pdk_c"),
        "{both:?}"
    );

    // Adding a fourth PDK where `analog_check` follows another opt-out must
    // report the follower diagnostic AND still report pdk_b and pdk_c.
    let list_d = PdkList {
        name: "pdk_d".to_string(),
        checks: vec![
            CheckEntry {
                key: "other_opt".to_string(),
                title: "Other opt-out".to_string(),
                basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
                reads_layout: true,
                opt_out: true,
                kind: Some(CheckKind::Tool(Box::new(CheckTool {
                    label: "//test:other".to_string(),
                    shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CheckEntry {
                key: "analog_check".to_string(),
                title: "Analog check".to_string(),
                basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
                reads_layout: true,
                opt_out: true,
                opt_out_follows: "other_opt".to_string(),
                kind: Some(CheckKind::Tool(Box::new(CheckTool {
                    label: "//test:analog".to_string(),
                    shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut all_pdk_checks = pdk_checks;
    all_pdk_checks.insert(
        "pdk_d".to_string(),
        PdkChecks::from_pdk_list(&list_d).unwrap(),
    );
    let mut all_known = known;
    all_known.insert("pdk_d".to_string());
    let all_three = problems_with(
        text,
        TestOpts {
            processes: &["pdk_a", "pdk_b", "pdk_c", "pdk_d"],
            pdk_checks: Some(all_pdk_checks),
            known_pdks: Some(all_known),
            ..Default::default()
        },
    );
    assert_eq!(all_three.len(), 3, "{all_three:?}");
    assert!(
        all_three
            .iter()
            .any(|p| p.contains("unchecked: analog_check follows other_opt's opt-out")),
        "{all_three:?}"
    );
    assert!(
        all_three
            .iter()
            .any(|p| p.contains("unchecked: analog_check is unimplemented on pdk_b")),
        "{all_three:?}"
    );
    assert!(
        all_three
            .iter()
            .any(|p| p.contains("unchecked: analog_check is held by the block's spec on pdk_c")),
        "{all_three:?}"
    );
}

#[test]
fn pool_opt_out_follows_and_self_follow_are_refused() {
    let em_pool = PoolEntry {
        kind: buffa::EnumValue::Known(PoolKind::POOL_KIND_ELECTROMIGRATION),
        opt_out_key: "electromigration".to_string(),
        ..Default::default()
    };
    let other_check = CheckEntry {
        key: "other_opt".to_string(),
        title: "Other opt-out".to_string(),
        basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
        reads_layout: true,
        opt_out: true,
        kind: Some(CheckKind::Tool(Box::new(CheckTool {
            label: "//test:other".to_string(),
            shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
            ..Default::default()
        }))),
        ..Default::default()
    };

    // A check sharing a pool's `opt_out_key` may not set `opt_out_follows`
    // (whether pointing to another check or to itself).
    for (followed, expected_err) in [
        (
            "other_opt",
            "check electromigration is a pool's opt_out_key and may not set opt_out_follows (other_opt)",
        ),
        (
            "electromigration",
            "check electromigration is a pool's opt_out_key and may not set opt_out_follows (electromigration)",
        ),
    ] {
        let em_check = CheckEntry {
            key: "electromigration".to_string(),
            title: "Electromigration".to_string(),
            basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
            reads_layout: true,
            opt_out: true,
            opt_out_follows: followed.to_string(),
            kind: Some(CheckKind::Tool(Box::new(CheckTool {
                label: "//test:em".to_string(),
                shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
                reads_pools: vec![buffa::EnumValue::Known(
                    PoolKind::POOL_KIND_ELECTROMIGRATION,
                )],
                plans_pool: buffa::EnumValue::Known(PoolKind::POOL_KIND_ELECTROMIGRATION),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let list = PdkList {
            name: "pdk_em".to_string(),
            checks: vec![other_check.clone(), em_check],
            pools: vec![em_pool.clone()],
            ..Default::default()
        };
        assert_eq!(
            PdkChecks::from_pdk_list(&list).unwrap_err(),
            expected_err,
            "followed={followed}"
        );
    }

    // A non-pool check following itself is also refused.
    let self_follow = PdkList {
        name: "pdk_self".to_string(),
        checks: vec![CheckEntry {
            key: "self_check".to_string(),
            title: "Self check".to_string(),
            basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
            reads_layout: true,
            opt_out: true,
            opt_out_follows: "self_check".to_string(),
            kind: Some(CheckKind::Tool(Box::new(CheckTool {
                label: "//test:self".to_string(),
                shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        PdkChecks::from_pdk_list(&self_follow).unwrap_err(),
        "check self_check may not follow its own opt-out"
    );
}

#[test]
fn estimate_override_validates_against_each_scoped_pdks_own_declaration() {
    // Two PDKs declaring `estimated_shared` with different shapes: scalar on
    // `pdk_a`, keyed by device class on `pdk_b`. And `estimated_kind_diff`
    // filling mismatch on `pdk_a` vs signoff on `pdk_b`.
    let mut list_a = PdkList {
        name: "pdk_a".to_string(),
        ..Default::default()
    };
    list_a.estimates.push(EstimateEntry {
        name: "estimated_shared".to_string(),
        fills: buffa::EnumValue::Known(EstimateFills::ESTIMATE_FILLS_SIGNOFF),
        unit: "V".to_string(),
        readers: vec!["voltages".to_string()],
        answers: "voltages".to_string(),
        ..Default::default()
    });
    list_a.estimates.push(EstimateEntry {
        name: "estimated_kind_diff".to_string(),
        fills: buffa::EnumValue::Known(EstimateFills::ESTIMATE_FILLS_MISMATCH),
        unit: "% um".to_string(),
        readers: vec!["simulator".to_string()],
        ..Default::default()
    });

    let mut list_b = PdkList {
        name: "pdk_b".to_string(),
        ..Default::default()
    };
    list_b.estimates.push(EstimateEntry {
        name: "estimated_shared".to_string(),
        fills: buffa::EnumValue::Known(EstimateFills::ESTIMATE_FILLS_SIGNOFF),
        figures: vec!["core: nmos".to_string(), "core: pmos".to_string()],
        unit: "V".to_string(),
        readers: vec!["voltages".to_string()],
        answers: "voltages".to_string(),
        ..Default::default()
    });
    list_b.estimates.push(EstimateEntry {
        name: "estimated_kind_diff".to_string(),
        fills: buffa::EnumValue::Known(EstimateFills::ESTIMATE_FILLS_SIGNOFF),
        unit: "V".to_string(),
        readers: vec!["voltages".to_string()],
        answers: "voltages".to_string(),
        ..Default::default()
    });

    let pdk_checks = BTreeMap::from([
        (
            "pdk_a".to_string(),
            PdkChecks::from_pdk_list(&list_a).unwrap(),
        ),
        (
            "pdk_b".to_string(),
            PdkChecks::from_pdk_list(&list_b).unwrap(),
        ),
    ]);
    let pdk_estimates = BTreeMap::from([
        (
            "pdk_a".to_string(),
            crate::validate::pdk_estimates_from_list(&list_a).unwrap(),
        ),
        (
            "pdk_b".to_string(),
            crate::validate::pdk_estimates_from_list(&list_b).unwrap(),
        ),
    ]);

    let run = |text: &str, layout: bool| {
        let mut readers = BTreeMap::new();
        readers.insert(
            "t".to_string(),
            TargetSpec {
                processes: vec!["pdk_a".to_string(), "pdk_b".to_string()],
                layout,
                spec: true,
                pdk_checks: Some(pdk_checks.clone()),
                pdk_estimates: Some(pdk_estimates.clone()),
            },
        );
        let known_pdks = BTreeSet::from(["pdk_a".to_string(), "pdk_b".to_string()]);
        let unfinished = BTreeSet::new();
        let ctx = ValidationContext {
            source: SOURCE,
            target: "t",
            readers: &readers,
            pdk_checks: &pdk_checks,
            known_pdks: Some(&known_pdks),
            unfinished_pdks: &unfinished,
            item_checks: None,
            estimates: None,
        };
        parse_and_extract(text, &ctx)
    };

    // 1. Scalar override scoped to `pdk_b` (keyed) must be refused.
    let err = run(
        "target: \"t\"\nestimate_override {\n  estimate: \"estimated_shared\"\n  pdk: \"pdk_b\"\n  value: 1.5\n  why: \"scalar on keyed PDK\"\n}\n",
        true,
    )
    .expect_err("scalar override on keyed pdk_b must fail");
    assert_one(
        &err.problems,
        &["gives value 1.5, but estimated_shared has several figures, core: nmos, core: pmos"],
    );

    // 2. Keyed override scoped to `pdk_b` must succeed and populate `pdk_b` signoff reasons.
    let ok_b = run(
        "target: \"t\"\nestimate_override {\n  estimate: \"estimated_shared\"\n  pdk: \"pdk_b\"\n  figure { name: \"core: nmos\" value: 1.5 }\n  why: \"keyed on keyed PDK\"\n}\n",
        true,
    )
    .expect("keyed override on keyed pdk_b should pass");
    let b_reasons = &ok_b.reasons[&("pdk_b".to_string(), "signoff".to_string())];
    assert_eq!(b_reasons.overridden.len(), 1);
    assert_eq!(b_reasons.overridden[0].figures.len(), 1);
    assert_eq!(b_reasons.overridden[0].figures[0].name, "core: nmos");
    assert_eq!(b_reasons.overridden[0].figures[0].value, 1.5);

    // 3. Scalar override scoped to `pdk_a` must succeed and populate `pdk_a` signoff reasons.
    let ok_a = run(
        "target: \"t\"\nestimate_override {\n  estimate: \"estimated_shared\"\n  pdk: \"pdk_a\"\n  value: 1.5\n  why: \"scalar on scalar PDK\"\n}\n",
        true,
    )
    .expect("scalar override on scalar pdk_a should pass");
    let a_reasons = &ok_a.reasons[&("pdk_a".to_string(), "signoff".to_string())];
    assert_eq!(a_reasons.overridden.len(), 1);
    assert_eq!(a_reasons.overridden[0].figures.len(), 1);
    assert_eq!(a_reasons.overridden[0].figures[0].name, "");
    assert_eq!(a_reasons.overridden[0].figures[0].value, 1.5);

    // 4. Keyed override scoped to `pdk_a` (scalar) must be refused.
    let err_a = run(
        "target: \"t\"\nestimate_override {\n  estimate: \"estimated_shared\"\n  pdk: \"pdk_a\"\n  figure { name: \"core: nmos\" value: 1.5 }\n  why: \"keyed on scalar PDK\"\n}\n",
        true,
    )
    .expect_err("keyed override on scalar pdk_a must fail");
    assert_one(
        &err_a.problems,
        &["names figure 'core: nmos', but estimated_shared has one figure"],
    );

    // 5. Unscoped scalar override (applies to both `pdk_a` and `pdk_b`) must be refused for `pdk_b`.
    let err_both = run(
        "target: \"t\"\nestimate_override {\n  estimate: \"estimated_shared\"\n  value: 1.5\n  why: \"unscoped scalar\"\n}\n",
        true,
    )
    .expect_err("unscoped scalar override must fail against keyed pdk_b");
    assert_one(
        &err_both.problems,
        &["gives value 1.5, but estimated_shared has several figures, core: nmos, core: pmos"],
    );

    // 6. Scoped fills check on a schematic-only target (layout = false, spec = true):
    // `estimated_kind_diff` is mismatch on `pdk_a` (allowed) and signoff on `pdk_b` (refused).
    let ok_mismatch = run(
        "target: \"t\"\nestimate_decline {\n  estimate: \"estimated_kind_diff\"\n  pdk: \"pdk_a\"\n  why: \"mismatch without layout\"\n}\n",
        false,
    );
    assert!(ok_mismatch.is_ok(), "{ok_mismatch:?}");
    let err_signoff = run(
        "target: \"t\"\nestimate_decline {\n  estimate: \"estimated_kind_diff\"\n  pdk: \"pdk_b\"\n  why: \"signoff without layout\"\n}\n",
        false,
    )
    .expect_err("signoff decline on schematic-only target must fail for pdk_b");
    assert_one(
        &err_signoff.problems,
        &["is a check's figure, which only a layout's checks hold, but t has no layout"],
    );
}

/// What a target without a layout lists: the checks that run on a circuit
/// alone, which its circuit-only sign-off runs of its schematic's circuit, a
/// voltage's shortfall among them, and the opt-out of the pool that they read,
/// which such a target simulates; but none of a check that reads a layout's
/// cells (`t has no layout, which drc would read`, above).
#[test]
fn layoutless_target_lists_circuit_checks() {
    let layoutless = || TestOpts {
        layout: false,
        ..Default::default()
    };
    assert_eq!(
        problems_with(
            "target: \"t\"\nknown_violation {\n  check: \"voltages\"\n  pdk: \"sky130A\"\n  why: \"w\"\n  item { name: \"fn: overshoot\" at_most: 1.2 }\n}\n",
            layoutless(),
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        problems_with(
            "target: \"t\"\nunchecked { check: \"electromigration\" why: \"its use states no lifetime\" }\n",
            layoutless(),
        ),
        Vec::<String>::new()
    );
}

/// What a target without a layout takes of a check's figure: one that a check
/// that runs on a circuit alone reads on each of the entry's processes, which
/// its circuit-only sign-off runs, and no other.
#[test]
fn a_target_without_a_layout_takes_a_figure_that_its_circuit_checks_read() {
    let meta = listing_metadata();
    let figure = |pdks: &[&str]| EstimateSpec {
        pdks: pdks.iter().map(|p| (*p).to_string()).collect(),
        fills: "signoff".to_string(),
        figures: Vec::new(),
        unit: "V".to_string(),
        plans: false,
        readers: vec!["voltages".to_string()],
    };
    let estimates = Estimates {
        estimates: BTreeMap::from([
            ("estimated_both_gates".to_string(), figure(KNOWN_PDKS)),
            ("estimated_gate".to_string(), figure(&["sky130A"])),
        ]),
        readers: BTreeMap::from([(
            "voltages".to_string(),
            ["estimated_both_gates", "estimated_gate"]
                .iter()
                .map(|n| (*n).to_string())
                .collect(),
        )]),
    };
    let layout_only_on = |only: &str| -> BTreeMap<String, PdkChecks> {
        meta.pdk_checks
            .iter()
            .map(|(pdk, checks)| {
                let mut checks = checks.clone();
                if pdk == only
                    && let Some(PdkCheckEntry::Implemented { spec, .. }) =
                        checks.entries.get_mut("voltages")
                {
                    spec.circuit = false;
                }
                (pdk.clone(), checks)
            })
            .collect()
    };
    let layoutless = |text: &str, pdk_checks: Option<BTreeMap<String, PdkChecks>>| {
        problems_with(
            text,
            TestOpts {
                layout: false,
                pdk_checks,
                estimates: Some(&estimates),
                ..TestOpts::default()
            },
        )
    };
    let both = format!("target: \"t\"\n{}", decline("estimated_both_gates", ""));
    assert_eq!(layoutless(&both, None), Vec::<String>::new());
    let refused = "estimate_decline: t's estimated_both_gates is a check's figure, which only a layout's checks hold, but t has no layout";
    assert_one(
        &layoutless(&both, Some(layout_only_on("sky130A"))),
        &[refused],
    );
    let on_gf180 = format!(
        "target: \"t\"\n{}",
        decline("estimated_both_gates", "  pdk: \"gf180mcuD\"\n")
    );
    assert_eq!(
        layoutless(&on_gf180, Some(layout_only_on("sky130A"))),
        Vec::<String>::new()
    );

    // An entry of a process that lacks the estimate is refused as such alone.
    let elsewhere = format!(
        "target: \"t\"\n{}",
        decline("estimated_gate", "  pdk: \"gf180mcuD\"\n")
    );
    let found = layoutless(&elsewhere, None);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("estimated_gate is no estimate of gf180mcuD"),
        "{found:?}"
    );
}

#[test]
fn effective_inputs_extracts_declines_overrides_transients_and_unchecked_canonically() {
    let tmp = TempDir::new("effective_inputs_canonical");
    let root = tmp.path();
    let src = root.join("ex.txtpb");
    // Unsorted entries across declines, scalar+named overrides, transients, and
    // two targets (one opting out of `drops`, one opting out of `electromigration`
    // whose followers expand via `opt_out_follows`).
    let text = r#"target: "base"
target: "em_opted"
estimate_decline {
  target: "base"
  pdk: "gf180mcuD"
  estimate: "estimated_mos_capacitor_area"
  why: "decline second alphabetically"
}
estimate_decline {
  target: "base"
  pdk: "gf180mcuD"
  estimate: "estimated_diffusion_stress"
  why: "decline first alphabetically"
}
estimate_override {
  target: "base"
  pdk: "gf180mcuD"
  estimate: "estimated_resistor_mismatch"
  value: 2.5
  why: "scalar simulation override"
}
estimate_override {
  target: "base"
  pdk: "gf180mcuD"
  estimate: "estimated_hot_carriers"
  value: 0.8
  why: "scalar signoff override"
}
estimate_override {
  target: "base"
  pdk: "gf180mcuD"
  estimate: "estimated_forward_bias"
  figure { name: "thick_oxide: pmos" value: 0.65 }
  figure { name: "core: pmos" value: 0.55 }
  why: "named multi-figure override"
}
transient_figure {
  target: "base"
  pdk: "gf180mcuD"
  device_class: "thick_oxide"
  peak: 1.15
  duty: 0.02
  why: "thick oxide transient"
}
transient_figure {
  target: "base"
  pdk: "gf180mcuD"
  device_class: "core"
  peak: 1.1
  duty: 0.05
  why: "core transient"
}
unchecked {
  target: "base"
  check: "drops"
  why: "no DC operating point"
}
estimate_decline {
  target: "em_opted"
  pdk: "gf180mcuD"
  estimate: "estimated_resistor_mismatch"
  why: "em_opted decline"
}
unchecked {
  target: "em_opted"
  check: "electromigration"
  why: "no DC state or activity"
}
"#;
    fs::write(&src, text).unwrap();

    let run_for = |target: &str| -> (EffectiveInputs, EffectiveInputs) {
        let eff_path = root.join(format!("{target}_effective.binpb"));
        let inh_path = root.join(format!("{target}_inheritable.binpb"));
        let mut args = vec![
            format!("--file={}", src.display()),
            format!("--target={target}"),
            "--reader=base|gf180mcuD|1|1".to_string(),
            "--reader=em_opted|gf180mcuD|1|1".to_string(),
        ];
        args.extend(cli_metadata_args_for(&[
            ("base", &["gf180mcuD"]),
            ("em_opted", &["gf180mcuD"]),
        ]));
        args.push(format!(
            "--out-effective-inputs=gf180mcuD|{}",
            eff_path.display()
        ));
        args.push(format!(
            "--out-inheritable-effective-inputs=gf180mcuD|{}",
            inh_path.display()
        ));
        let mut stderr = Vec::new();
        let code = cli::run(&args, &mut stderr);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&stderr));
        let eff = EffectiveInputs::decode_from_slice(&fs::read(&eff_path).unwrap()).unwrap();
        let inh = EffectiveInputs::decode_from_slice(&fs::read(&inh_path).unwrap()).unwrap();
        assert_eq!(inh, inheritable_effective_inputs(&eff));
        (eff, inh)
    };

    let (base_eff, base_inh) = run_for("base");
    assert_eq!(
        base_eff.declined,
        vec!["estimated_diffusion_stress", "estimated_mos_capacitor_area",]
    );
    let overrides: Vec<(&str, Vec<(&str, f64)>)> = base_eff
        .overridden
        .iter()
        .map(|o| {
            (
                o.estimate.as_str(),
                o.figures
                    .iter()
                    .map(|f| (f.name.as_str(), f.value))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        overrides,
        vec![
            (
                "estimated_forward_bias",
                vec![("core: pmos", 0.55), ("thick_oxide: pmos", 0.65)],
            ),
            ("estimated_hot_carriers", vec![("", 0.8)]),
            ("estimated_resistor_mismatch", vec![("", 2.5)]),
        ]
    );
    let transients: Vec<(&str, f64, f64)> = base_eff
        .transient_figures
        .iter()
        .map(|t| (t.device_class.as_str(), t.peak, t.duty))
        .collect();
    assert_eq!(
        transients,
        vec![("core", 1.1, 0.05), ("thick_oxide", 1.15, 0.02)]
    );
    assert_eq!(base_eff.unchecked, vec!["drops"]);
    assert_eq!(base_inh.declined, base_eff.declined);
    assert_eq!(base_inh.overridden, base_eff.overridden);
    assert_eq!(base_inh.transient_figures, base_eff.transient_figures);
    assert!(base_inh.unchecked.is_empty());

    let (em_eff, em_inh) = run_for("em_opted");
    assert_eq!(em_eff.declined, vec!["estimated_resistor_mismatch"]);
    assert!(em_eff.overridden.is_empty());
    assert!(em_eff.transient_figures.is_empty());
    assert!(
        em_eff.unchecked.contains(&"electromigration".to_string()),
        "got {:?}",
        em_eff.unchecked
    );
    for follower in [
        "voltages",
        "hot_carriers",
        "diode_bias",
        "resistor_currents",
    ] {
        assert!(
            em_eff.unchecked.iter().any(|k| k == follower),
            "expected follower {follower} in {:?}",
            em_eff.unchecked
        );
    }
    let mut sorted = em_eff.unchecked.clone();
    sorted.sort();
    assert_eq!(em_eff.unchecked, sorted);
    assert_eq!(em_inh.declined, em_eff.declined);
    assert!(em_inh.unchecked.is_empty());
}

#[test]
fn effective_inputs_includes_standalone_pool_opt_out_and_its_followers() {
    let tmp = TempDir::new("effective_inputs_standalone_pool");
    let root = tmp.path();
    let list = PdkList {
        name: "pdk_pool".to_string(),
        checks: vec![CheckEntry {
            key: "voltages".to_string(),
            title: "Voltages".to_string(),
            basis: buffa::EnumValue::Known(CheckBasis::CHECK_BASIS_RULE),
            shortfall_uses_figure: true,
            reads_layout: true,
            opt_out: true,
            opt_out_follows: "electromigration".to_string(),
            kind: Some(CheckKind::Tool(Box::new(CheckTool {
                label: "//test:voltages".to_string(),
                shape: buffa::EnumValue::Known(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK),
                reads_pools: vec![buffa::EnumValue::Known(
                    PoolKind::POOL_KIND_ELECTROMIGRATION,
                )],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        pools: vec![PoolEntry {
            kind: buffa::EnumValue::Known(PoolKind::POOL_KIND_ELECTROMIGRATION),
            opt_out_key: "electromigration".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let list_path = root.join("list.binpb");
    fs::write(&list_path, list.encode_to_vec()).unwrap();
    let src = root.join("ex.txtpb");
    fs::write(
        &src,
        "target: \"t\"\nunchecked { check: \"electromigration\" why: \"no DC state\" }\n",
    )
    .unwrap();
    let eff_path = root.join("eff.binpb");
    let inh_path = root.join("inh.binpb");
    let args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|pdk_pool|1|1".to_string(),
        "--known-pdk=pdk_pool".to_string(),
        format!("--list=t|pdk_pool|{}", list_path.display()),
        format!("--out-effective-inputs=pdk_pool|{}", eff_path.display()),
        format!(
            "--out-inheritable-effective-inputs=pdk_pool|{}",
            inh_path.display()
        ),
    ];
    let mut stderr = Vec::new();
    assert_eq!(
        cli::run(&args, &mut stderr),
        0,
        "stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    let eff = EffectiveInputs::decode_from_slice(&fs::read(&eff_path).unwrap()).unwrap();
    let inh = EffectiveInputs::decode_from_slice(&fs::read(&inh_path).unwrap()).unwrap();
    assert_eq!(eff.unchecked, vec!["electromigration", "voltages"]);
    assert!(inh.unchecked.is_empty());
    assert!(fs::read(&inh_path).unwrap().is_empty());
}

#[test]
fn effective_inputs_bytes_invariant_to_reasons_comments_shortfalls_and_order() {
    let tmp = TempDir::new("effective_inputs_invariance");
    let root = tmp.path();
    let src = root.join("ex.txtpb");

    let extract_bytes = |text: &str, tag: &str| -> (Vec<u8>, Vec<u8>) {
        fs::write(&src, text).unwrap();
        let eff_path = root.join(format!("{tag}_eff.binpb"));
        let inh_path = root.join(format!("{tag}_inh.binpb"));
        let mut args = vec![
            format!("--file={}", src.display()),
            "--target=t".to_string(),
            "--reader=t|gf180mcuD|1|1".to_string(),
        ];
        args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
        args.push(format!(
            "--out-effective-inputs=gf180mcuD|{}",
            eff_path.display()
        ));
        args.push(format!(
            "--out-inheritable-effective-inputs=gf180mcuD|{}",
            inh_path.display()
        ));
        let mut stderr = Vec::new();
        assert_eq!(
            cli::run(&args, &mut stderr),
            0,
            "{tag} stderr: {}",
            String::from_utf8_lossy(&stderr)
        );
        (fs::read(&eff_path).unwrap(), fs::read(&inh_path).unwrap())
    };

    let text_a = r#"# first comment
target: "t"
estimate_decline {
  pdk: "gf180mcuD"
  estimate: "estimated_diffusion_stress"
  why: "reason alpha"
}
estimate_override {
  pdk: "gf180mcuD"
  estimate: "estimated_forward_bias"
  figure { name: "core: pmos" value: 0.55 }
  figure { name: "thick_oxide: nmos" value: 0.65 }
  why: "reason beta"
}
estimate_override {
  pdk: "gf180mcuD"
  estimate: "estimated_resistor_mismatch"
  value: 2.5
  why: "reason gamma"
}
transient_figure {
  pdk: "gf180mcuD"
  device_class: "core"
  peak: 1.1
  duty: 0.05
  why: "reason delta"
}
unchecked {
  check: "drops"
  why: "reason epsilon"
}
"#;

    let text_b = r#"# completely different comment
target: "t"
known_violation {
  check: "voltages"
  pdk: "gf180mcuD"
  why: "shortfall does not affect effective inputs"
  item { name: "mid: PMOS forward bias" at_most: 1.2 }
}
guideline_decline {
  check: "matching"
  pdk: "gf180mcuD"
  why: "guideline decline does not affect effective inputs"
  item { name: "M1+M2: non_minimum_size" }
}
unchecked {
  check: "drops"
  why: "edited drops reason"
}
transient_figure {
  pdk: "gf180mcuD"
  device_class: "core"
  peak: 1.1
  duty: 0.05
  why: "edited transient reason"
}
estimate_override {
  pdk: "gf180mcuD"
  estimate: "estimated_resistor_mismatch"
  value: 2.5
  why: "edited scalar override reason"
}
estimate_override {
  pdk: "gf180mcuD"
  estimate: "estimated_forward_bias"
  figure { name: "thick_oxide: nmos" value: 0.65 }
  figure { name: "core: pmos" value: 0.55 }
  why: "edited named override reason"
}
estimate_decline {
  pdk: "gf180mcuD"
  estimate: "estimated_diffusion_stress"
  why: "edited decline reason"
}
"#;

    let (eff_a, inh_a) = extract_bytes(text_a, "a");
    let (eff_b, inh_b) = extract_bytes(text_b, "b");
    assert_eq!(eff_a, eff_b, "effective_inputs bytes must be invariant");
    assert_eq!(
        inh_a, inh_b,
        "inheritable_effective_inputs bytes must be invariant"
    );
    assert_ne!(
        eff_a, inh_a,
        "unchecked entry must distinguish full from inheritable"
    );
}

#[test]
fn effective_inputs_empty_bytes_and_cli_validation() {
    let tmp = TempDir::new("effective_inputs_empty_and_errors");
    let root = tmp.path();
    let src = root.join("ex.txtpb");
    // Only a known_violation: no effective inputs at all.
    fs::write(
        &src,
        "target: \"t\"\n\
         known_violation {\n\
           check: \"voltages\"\n\
           pdk: \"gf180mcuD\"\n\
           why: \"kicked\"\n\
           item { name: \"mid: PMOS forward bias\" at_most: 1.2 }\n\
         }\n",
    )
    .unwrap();
    let eff_path = root.join("eff.binpb");
    let inh_path = root.join("inh.binpb");
    let mut args = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    args.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    args.push(format!(
        "--out-effective-inputs=gf180mcuD|{}",
        eff_path.display()
    ));
    args.push(format!(
        "--out-inheritable-effective-inputs=gf180mcuD|{}",
        inh_path.display()
    ));
    let mut stderr = Vec::new();
    assert_eq!(
        cli::run(&args, &mut stderr),
        0,
        "stderr: {}",
        String::from_utf8_lossy(&stderr)
    );
    assert!(
        fs::read(&eff_path).unwrap().is_empty(),
        "empty effective_inputs must encode to 0 bytes"
    );
    assert!(
        fs::read(&inh_path).unwrap().is_empty(),
        "empty inheritable_effective_inputs must encode to 0 bytes"
    );

    // Unknown PDK on --out-effective-inputs and --out-inheritable-effective-inputs exits 2.
    for flag in [
        "--out-effective-inputs",
        "--out-inheritable-effective-inputs",
    ] {
        let mut bad = vec![
            format!("--file={}", src.display()),
            "--target=t".to_string(),
            "--reader=t|gf180mcuD|1|1".to_string(),
        ];
        bad.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
        bad.push(format!(
            "{flag}=sky130A|{}",
            root.join("bad.binpb").display()
        ));
        let mut stderr = Vec::new();
        assert_eq!(cli::run(&bad, &mut stderr), 2);
        let printed = String::from_utf8_lossy(&stderr);
        assert!(
            printed.contains(&format!("{flag} requests 'sky130A'")),
            "stderr: {printed}"
        );
    }

    // Duplicate output path collision between effective and inheritable exits 2.
    let same = root.join("same.binpb");
    let mut collide = vec![
        format!("--file={}", src.display()),
        "--target=t".to_string(),
        "--reader=t|gf180mcuD|1|1".to_string(),
    ];
    collide.extend(cli_metadata_args_for(&[("t", &["gf180mcuD"])]));
    collide.push(format!(
        "--out-effective-inputs=gf180mcuD|{}",
        same.display()
    ));
    collide.push(format!(
        "--out-inheritable-effective-inputs=gf180mcuD|{}",
        same.display()
    ));
    let mut stderr = Vec::new();
    assert_eq!(cli::run(&collide, &mut stderr), 2);
    let printed = String::from_utf8_lossy(&stderr);
    assert!(
        printed.contains("requested more than once")
            && printed.contains("--out-effective-inputs=gf180mcuD")
            && printed.contains("--out-inheritable-effective-inputs=gf180mcuD"),
        "stderr: {printed}"
    );
}

#[test]
fn shared_item_key_formatters_accepted_by_validators() {
    use signoff_checks::item_keys;
    let cases: &[(&str, Vec<String>)] = &[
        (
            "contact_coverage",
            vec![
                item_keys::format_net_layer("vdd", "diff"),
                item_keys::format_net_layer("X1/mid", "m2"),
            ],
        ),
        (
            "electromigration",
            vec![item_keys::format_net_layer("vss", "m3")],
        ),
        (
            "redundant_cuts",
            vec![item_keys::format_net_layer("out", "via1")],
        ),
        (
            "matched_cuts",
            vec![
                item_keys::format_device_cut("M1", "contact"),
                item_keys::format_device_cut("X1/M2", "via1"),
            ],
        ),
        (
            "matching",
            vec![item_keys::format_group_rule("M1+M2", "end_dummies")],
        ),
        (
            "postlayout",
            vec![item_keys::format_expectation("delay", "energy")],
        ),
        (
            "voltages",
            item_keys::VOLTAGE_QUANTITIES
                .iter()
                .map(|q| item_keys::format_voltage_item("M1", q))
                .chain(
                    item_keys::VOLTAGE_CAUSES
                        .iter()
                        .map(|c| item_keys::format_voltage_node_cause("X1/mid", c)),
                )
                .collect(),
        ),
        (
            "hot_carriers",
            item_keys::HOT_CARRIER_FINDINGS
                .iter()
                .map(|f| item_keys::format_hot_carrier_item("X1/M3", f))
                .collect(),
        ),
        (
            "guard_rings",
            std::iter::once(item_keys::format_ring_metal("pair_ring"))
                .chain(item_keys::RING_SIDES.iter().flat_map(|side| {
                    item_keys::RING_FINDINGS.iter().map(move |finding| {
                        item_keys::format_ring_side_finding("pair_ring", side, finding)
                    })
                }))
                .collect(),
        ),
        (
            "tap_contacts",
            vec![
                item_keys::TAP_SUBSTRATE.to_string(),
                item_keys::format_tap_n_well("M7", None),
                item_keys::format_tap_n_well("X1/M7", Some((2, 2))),
            ],
        ),
        (
            "mos_capacitor_area",
            vec![item_keys::MOS_CAPACITORS_ITEM.to_string()],
        ),
    ];
    for (check, items) in cases {
        let validate = crate::items::builtin_item_validator(check)
            .unwrap_or_else(|| panic!("missing validator for {check}"));
        for item in items {
            assert_eq!(
                validate(item),
                None,
                "validator for {check} rejected formatted item {item:?}"
            );
        }
    }
}
