// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hierarchy of `mim_array_scaling_test`'s benchmark of a parent of
//! tested blocks (mim_array_testing.rs), measured in process, so that the
//! report's work on it is counted (`ReportStats`) as the program's time and
//! peak RSS can't be: the gates of proposals/done/hierarchical_matching.md,
//! step 4, which the program's benchmark only times.

use std::path::Path;
use std::process::Command;

use matching_config_rust_proto::ledare::MatchingConfig;
use matching_evidence_rust_proto::ledare::MatchingEvidence;
use mim_array_fixtures::{
    HIER_PAIRS, INHERITED_PAIR_SHORTFALLS, hier_logic_block, hier_mim_block, hier_pairs_block,
    hier_parent,
};

use super::*;

/// Poly's typical resistance per square in `config`, as matching_report.rs's
/// `poly_ohms` reads it, so that the parent measures with the children's.
fn poly_ohms(config: &MatchingConfig) -> Option<f64> {
    let given = config.poly_resistance.as_option()?;
    let typical = given
        .typical
        .as_option()
        .filter(|_| given.layer == "poly")?;
    let ohms = quantity::value_in(typical, "ohm").expect("poly's ohms");
    (ohms > 0.0).then_some(ohms)
}

/// The evidence and the report that the action of the child `name` writes,
/// of `cells`, its `package` and `own`, its index, by the optimized program
/// (`MATCHING_PROGRAM`) with gf180mcuD's descriptor and matching
/// configuration: in fastbuild, the array's own same wiring would take
/// about two minutes in process.
fn program_evidence(
    dir: &Path,
    name: &str,
    library: &[u8],
    package: &Package,
    own: &matching_scope::Given,
) -> (Imported, MatchingReport) {
    let write = |what: &str, bytes: Vec<u8>| {
        let path = dir.join(format!("{name}_{what}.binpb"));
        std::fs::write(&path, bytes).expect("write a child's input");
        path
    };
    let cells = write("cells", library.to_vec());
    let circuit = write("circuit", package.encode_to_vec());
    let index = write("index", own.index.encode_to_vec());
    let evidence = dir.join(format!("{name}_evidence.binpb"));
    let report = dir.join(format!("{name}_report.binpb"));
    let ran = Command::new(runfile("MATCHING_PROGRAM"))
        .arg("report")
        .arg("--pdk=gf180mcuD")
        .arg(format!("--descriptor={}", runfile("GF180MCUD").display()))
        .arg(format!("--cells={}", cells.display()))
        .arg(format!("--circuit={}", circuit.display()))
        .arg(format!(
            "--config={}",
            runfile("GF180MCUD_MATCHING_CONFIG").display()
        ))
        .arg(format!("--self-index={}", index.display()))
        .arg(format!("--evidence={}", evidence.display()))
        .arg(format!("--report={}", report.display()))
        .output()
        .expect("run matching_report");
    assert!(
        ran.status.success(),
        "{name}'s own report: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let bytes = std::fs::read(&evidence).expect("the child's evidence");
    let imported = Imported {
        source: evidence.display().to_string(),
        evidence: MatchingEvidence::decode_from_slice(&bytes).expect("valid evidence"),
    };
    let bytes = std::fs::read(&report).expect("the child's report");
    let report = MatchingReport::decode_from_slice(&bytes).expect("valid report");
    (imported, report)
}

/// The parent of no group of its own that places the 1,024-unit MIM array
/// (`XM`), the logic (`XL`) and the pairs (`XA`), given each child's
/// evidence, made once by its own report of its own index, as each
/// child's action makes it: with the parent's `clk` clear of every child
/// no shortfall is the parent's, and across the array's column 7 the
/// array's unrelated conductors fall short in the parent alone; the pairs'
/// own shortfalls stay theirs in both. No child's measurement by itself is
/// made again.
#[test]
fn a_parent_of_tested_blocks_compares_with_their_evidence_alone() {
    let pdk = gf180_pdk();
    let config_bytes = std::fs::read(runfile("GF180MCUD_MATCHING_CONFIG")).expect("config");
    let config = MatchingConfig::decode_from_slice(&config_bytes).expect("valid config");
    let poly = poly_ohms(&config);
    // The digests of what the children's reports read, as the parent's
    // action reads the same files.
    let inputs = Inputs {
        descriptor: evidence::digest(
            evidence::DESCRIPTOR,
            &std::fs::read(runfile("GF180MCUD")).expect("descriptor bytes"),
        ),
        configuration: evidence::digest(evidence::CONFIGURATION, &config_bytes),
    };
    let dir = std::path::PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR"));
    let blocks = [
        ("mim1024", hier_mim_block()),
        ("logic", hier_logic_block()),
        ("pairs", hier_pairs_block()),
    ];
    // Each child's evidence, once, of its own cells, circuit and index.
    let mut evidence = Vec::new();
    let mut alone = Vec::new();
    let mut drawn = Vec::new();
    for (name, (library, package)) in &blocks {
        let bytes = library.encode_to_vec();
        let tree = Tree::read(bytes.clone()).expect("the child's tree");
        let prints = fingerprints(&tree).expect("the child's fingerprints");
        let own = index_of(name, Some((name, &prints[0])), &[]);
        let (imported, report) = program_evidence(&dir, name, &bytes, package, &own);
        evidence.push(imported);
        alone.push((*name, report));
        drawn.push(own);
    }
    let names: Vec<&str> = blocks.iter().map(|(name, _)| *name).collect();
    let children: Vec<_> = blocks.iter().map(|(_, block)| block).collect();
    for crossing in [false, true] {
        let case = if crossing { "crossed" } else { "clear" };
        let (library, package) = hier_parent(&children, crossing);
        let tree = Tree::read(library.encode_to_vec()).expect("the parent's tree");
        let prints = fingerprints(&tree).expect("the parent's fingerprints");
        let scope = Scope::of(
            &pdk.name,
            &index_of("hier", Some(("hier", &prints[0])), &names),
            &drawn,
        )
        .expect("the parent's scope");
        let given = Given {
            package: &package,
            pdk: &pdk,
            sizes: None,
            estimated: Vec::new(),
            tested: HashSet::new(),
            foreign: None,
            coverage: Coverage::Scoped(Scoped {
                scope: &scope,
                target: label_of("hier"),
                evidence: evidence.clone(),
                inputs: Some(inputs.clone()),
            }),
        };
        REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
        let found = measurement(&tree, &given, Some(prints.clone()), || Ok(poly));
        let stats = REPORT_STATS.with(|s| s.borrow_mut().take().expect("stats"));
        let found = found
            .unwrap_or_else(|error| panic!("{case}: {error}"))
            .report();
        assert!(found.error.is_empty(), "{case}: {}", found.error);
        assert_eq!(
            found.groups.len(),
            1 + HIER_PAIRS as usize,
            "{case}: the parent reports its children's groups"
        );
        // Step 4's deterministic gates, in both cases unless said: no
        // child's measurement by itself made again; no same wiring network
        // built (`em_network`'s `Flat` and `inlets`), as the children's
        // same wiring is inherited; the parent's cell never read whole, for
        // its groups or as a fallback, and no active fallback; of the two
        // placements holding a checked group (the logic holds none), both
        // untouched clear and the array alone reopened crossed, measured
        // along its one frame on its own cell read by itself, `mim1024`;
        // and no sibling's devices read around that frame.
        let crossed_frames = usize::from(crossing);
        assert_eq!(
            stats,
            ReportStats {
                reads: 0,
                wells: 0,
                reconstructed: 0,
                networks: 0,
                frames: crossed_frames,
                placements: 2,
                untouched: 2 - crossed_frames,
                fallbacks: 0,
                wholes: 0,
                canonical: if crossing {
                    vec!["mim1024".to_string()]
                } else {
                    Vec::new()
                },
                around: Vec::new(),
            },
            "{case}"
        );
        // Each child's same wiring is its own measurement's, value and
        // verdict, its shortfall the child's: the array's, which falls
        // short by itself, and each pair's.
        for (prefix, own) in [("XM", "mim1024"), ("XA", "pairs")] {
            let report = &(alone.iter().find(|(name, _)| *name == own))
                .expect("the child's report")
                .1;
            let wiring = |group: &MatchingGroup| {
                (group.rules.iter())
                    .find(|r| r.rule == "equal_wiring")
                    .cloned()
                    .unwrap_or_else(|| panic!("{} measures equal_wiring", group.name))
            };

            for original in &report.groups {
                let name = format!("{prefix}/{}", original.name);
                let group = found
                    .groups
                    .iter()
                    .find(|g| g.name == name)
                    .unwrap_or_else(|| panic!("missing group {name}"));
                let by_itself = wiring(original);
                let here = wiring(group);
                assert!(
                    here.value == by_itself.value
                        && here.passed == by_itself.passed
                        && here.inner == !by_itself.passed,
                    "{case}: {}'s same wiring {here:?} is {own}'s {by_itself:?}",
                    group.name
                );
                if prefix == "XM" {
                    assert!(!here.passed && here.inner, "{case}: {here:?}");
                }
            }
        }
        let mim = (found.groups.iter())
            .find(|g| g.name.starts_with("XM/"))
            .expect("the array's group in the parent");
        let mut owned: Vec<(String, String)> = Vec::new();
        for group in &found.groups {
            for (rule, inner) in shortfalls(&found, &group.name) {
                if !inner {
                    owned.push((group.name.clone(), rule));
                }
            }
            if group.name.starts_with("XA/") {
                let inherited: Vec<(String, bool)> = shortfalls(&found, &group.name);
                for rule in INHERITED_PAIR_SHORTFALLS {
                    assert!(
                        inherited.contains(&(rule.to_string(), true)),
                        "{case}: {}'s {rule} is inherited: {inherited:?}",
                        group.name
                    );
                }
            }
        }
        let conductors = (mim.rules.iter())
            .find(|r| r.rule == "no_unrelated_conductors")
            .expect("the array's unrelated conductors");
        if crossing {
            assert!(
                !conductors.passed && !conductors.inner,
                "the parent's clk across the array is the parent's shortfall: {conductors:?}"
            );
            assert_eq!(
                owned,
                [(mim.name.clone(), "no_unrelated_conductors".to_string())],
                "the crossing is the parent's only shortfall"
            );
        } else {
            assert!(
                conductors.passed,
                "the clear clk crosses no plate: {conductors:?}"
            );
            assert!(owned.is_empty(), "the parent owns no shortfall: {owned:?}");
        }
    }
}
