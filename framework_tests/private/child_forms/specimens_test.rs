// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Dual-PDK (`sky130A` and `gf180mcuD`) verification of the two Step 4
//! `child_forms` specimens (`docs/proposals/child_forms.md`):
//!
//! 1. `buffer_stages_extracted`: layoutless variant of `//blocks/buffer` with
//!    `child_forms = {"first": "extracted", "second": "extracted"}` and its own
//!    verification adding a Monte Carlo test on the `cycling` fixture
//!    (`driver(dut(), child = "X1")`) plus an operating-point check.
//! 2. `buffer_parent_extracted`: layoutless variant of a layoutless parent of
//!    `//blocks/buffer` with `child_forms = {"buffer": "extracted"}`, whose
//!    bench probes internal net `DUT.XBUF.mid`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use bench_view_rust_proto::ledare::spec::view::BenchView;
use buffa::EnumValue;
use compile_rust_proto::ledare::sim::analysis;
use dut_rust_proto::ledare::dut::BlockUnderTest;
use reading::words::{estimate_problems, print_summary};
use request_rust_proto::ledare::toolbox::ngspice::SessionRequest;
use spec_decode::stages::Stages;
use spec_report_rust_proto::ledare::{SpecReport, child_form, spec_report};

fn rlocation(env_var: &str) -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let loc = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env var {env_var}"));
    runfiles::rlocation!(rf, &loc)
        .unwrap_or_else(|| panic!("rlocation failed for {env_var} ({loc})"))
}

fn rlocation_rel(short_path: &str) -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let full = format!("_main/{short_path}");
    runfiles::rlocation!(rf, full).unwrap_or_else(|| panic!("rlocation failed for {short_path}"))
}

fn decode_binpb<M: buffa::Message>(path: &Path) -> M {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    build_decode::decode(&bytes).unwrap_or_else(|e| panic!("decode {}: {e}", path.display()))
}

struct PoolInspection {
    block_under_test: PathBuf,
    compiled: Vec<PathBuf>,
    simulations: Vec<PathBuf>,
    results: Vec<(String, PathBuf)>,
    requests: BTreeMap<String, Vec<PathBuf>>,
}

impl PoolInspection {
    fn load(env_var: &str) -> Self {
        let manifest_path = rlocation(env_var);
        let text = fs::read_to_string(&manifest_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", manifest_path.display()));
        let mut block_under_test = None;
        let mut compiled = Vec::new();
        let mut simulations = Vec::new();
        let mut results_by_set: BTreeMap<String, Vec<(usize, PathBuf)>> = BTreeMap::new();
        let mut requests: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();

        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts.as_slice() {
                ["block_under_test", path] => {
                    block_under_test = Some(rlocation_rel(path));
                }
                ["compiled", path] => {
                    compiled.push(rlocation_rel(path));
                }
                ["simulations", path] => {
                    simulations.push(rlocation_rel(path));
                }
                ["results", set, stage, path] => {
                    let stage_idx: usize = stage.parse().expect("stage index");
                    results_by_set
                        .entry((*set).to_string())
                        .or_default()
                        .push((stage_idx, rlocation_rel(path)));
                }
                ["requests", set, path] => {
                    requests
                        .entry((*set).to_string())
                        .or_default()
                        .push(rlocation_rel(path));
                }
                other => panic!("unexpected pool_inspection line: {other:?}"),
            }
        }

        let mut results = Vec::new();
        for (set, mut entries) in results_by_set {
            entries.sort_by_key(|(stage, _)| *stage);
            for (_, path) in entries {
                results.push((set.clone(), path));
            }
        }

        Self {
            block_under_test: block_under_test.expect("block_under_test line in manifest"),
            compiled,
            simulations,
            results,
            requests,
        }
    }

    fn stages(&self) -> Stages {
        // SAFETY: test runfiles in Bazel's sandbox are immutable for the
        // duration of this test process.
        unsafe { Stages::read(&self.compiled, &self.simulations, self.results.clone()) }
            .expect("Stages::read")
    }

    fn request_decks(&self, set: &str) -> Vec<(String, SessionRequest)> {
        let mut out = Vec::new();
        let Some(dirs) = self.requests.get(set) else {
            return out;
        };
        for dir in dirs {
            let mut entries: Vec<PathBuf> = fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
                .map(|entry| entry.expect("dir entry").path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.ends_with(".binpb"))
                })
                .collect();
            entries.sort();
            for path in entries {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string();
                let req: SessionRequest = decode_binpb(&path);
                out.push((name, req));
            }
        }
        out
    }
}

/// Extracts all `.subckt <name> ... .ends` definitions from a SPICE deck,
/// preserving exact lines verbatim.
fn subckts_in_deck(deck: &str) -> BTreeMap<String, Vec<String>> {
    let mut found = BTreeMap::new();
    let mut current: Option<(String, Vec<String>)> = None;
    for line in deck.lines() {
        let trimmed = line.trim();
        let mut tokens = trimmed.split_whitespace();
        let first = tokens.next().unwrap_or("");
        if first.eq_ignore_ascii_case(".subckt") {
            let name = tokens
                .next()
                .unwrap_or_else(|| panic!("malformed .subckt line: {line}"))
                .to_string();
            assert!(
                current.is_none(),
                "nested .subckt {name} inside {:?}",
                current.as_ref().map(|(n, _)| n)
            );
            current = Some((name, vec![line.to_string()]));
        } else if let Some((name, mut lines)) = current.take() {
            lines.push(line.to_string());
            if first.eq_ignore_ascii_case(".ends") {
                found.insert(name, lines);
            } else {
                current = Some((name, lines));
            }
        }
    }
    assert!(current.is_none(), "unterminated .subckt in deck");
    found
}

/// Finds a subcircuit by exact name across any request deck of `set` in `pool`.
fn find_subckt(pool: &PoolInspection, set: &str, name: &str) -> Vec<String> {
    let decks = pool.request_decks(set);
    assert!(
        !decks.is_empty(),
        "no request decks for set {set:?} while looking for {name}"
    );
    for (_, req) in &decks {
        let subckts = subckts_in_deck(&req.deck);
        if let Some(lines) = subckts.get(name) {
            return lines.clone();
        }
    }
    let available: BTreeSet<String> = decks
        .iter()
        .flat_map(|(_, req)| subckts_in_deck(&req.deck).into_keys())
        .collect();
    panic!("subcircuit {name:?} not found in set {set:?}; available subcircuits: {available:?}");
}

/// Collects every `ledare_mm_*` parameter identifier mentioned in a subcircuit's
/// lines (headers or device lines).
fn mismatch_params_in_lines(lines: &[String]) -> BTreeSet<String> {
    let mut params = BTreeSet::new();
    for line in lines {
        for token in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if token.starts_with("ledare_mm_") {
                params.insert(token.to_string());
            }
        }
    }
    params
}

fn find_first_op_simulation(stages: &Stages, set: &str) -> (u32, u32) {
    for (stage_idx, stage_sims) in stages.simulations().iter().enumerate() {
        for (pos_idx, _) in stage_sims.simulations.iter().enumerate() {
            let sim = stages
                .simulated(stage_idx as u32, pos_idx as u32)
                .expect("simulated");
            if sim.member.set != set {
                continue;
            }
            let has_op = sim
                .simulation
                .analyses
                .iter()
                .any(|a| matches!(a.kind, Some(analysis::Kind::Op(_))));
            if has_op {
                return (stage_idx as u32, pos_idx as u32);
            }
        }
    }
    panic!("no Op simulation found in set {set:?}");
}

#[test]
fn buffer_stages_extracted_both_pdks() {
    for (pdk, prefix, inv_prefix, invx3_prefix) in [
        (
            "sky130A",
            "BUFFER_STAGES_SKY130A",
            "INVERTER_SKY130A",
            "INVERTER_X3_SKY130A",
        ),
        (
            "gf180mcuD",
            "BUFFER_STAGES_GF180MCUD",
            "INVERTER_GF180MCUD",
            "INVERTER_X3_GF180MCUD",
        ),
    ] {
        let report: SpecReport = decode_binpb(&rlocation(&format!("{prefix}_REPORT")));
        let pool = PoolInspection::load(&format!("{prefix}_POOL"));
        let inv_pool = PoolInspection::load(&format!("{inv_prefix}_POOL"));
        let invx3_pool = PoolInspection::load(&format!("{invx3_prefix}_POOL"));
        let but: BlockUnderTest = decode_binpb(&pool.block_under_test);

        // 1. Report structure, child_forms, resting, wording, and zero estimate problems.
        assert_eq!(report.pdk, pdk, "{pdk}: report pdk");
        assert_eq!(
            report.netlist,
            EnumValue::Known(spec_report::Netlist::SCHEMATIC),
            "{pdk}: spliced check stays SCHEMATIC"
        );
        assert!(
            report.lvs.as_option().is_none(),
            "{pdk}: layoutless variant carries no own LVS"
        );
        assert!(
            report.errors.is_empty(),
            "{pdk}: unexpected errors: {:?}",
            report.errors
        );
        assert!(
            report.expectations.iter().all(|e| e.passed),
            "{pdk}: failing expectations: {:?}",
            report
                .expectations
                .iter()
                .filter(|e| !e.passed)
                .map(|e| (&e.test, &e.label))
                .collect::<Vec<_>>()
        );

        assert_eq!(report.child_forms.len(), 2, "{pdk}: two child_forms");
        let first = &report.child_forms[0];
        let second = &report.child_forms[1];
        assert_eq!(first.field, "first");
        assert_eq!(first.target, "//blocks/inverter:inverter");
        assert_eq!(first.form, EnumValue::Known(child_form::Form::EXTRACTED));
        assert!(!first.unplaced);
        assert!(!first.module.is_empty());
        assert!(!first.lvs_cell.is_empty());
        assert!(!first.lvs_gds_sha256.is_empty());
        assert!(!first.resting.is_empty());

        assert_eq!(second.field, "second");
        assert_eq!(second.target, "//blocks/buffer:inverter_x3");
        assert_eq!(second.form, EnumValue::Known(child_form::Form::EXTRACTED));
        assert!(!second.unplaced);
        assert!(!second.module.is_empty());
        assert!(!second.lvs_cell.is_empty());
        assert!(!second.lvs_gds_sha256.is_empty());
        assert!(!second.resting.is_empty());

        assert!(
            report.resting.iter().any(|l| {
                l.contains("with first and second as extracted from their layouts")
                    && l.contains("isn't drawn")
            }),
            "{pdk}: resting missing child_forms headline: {:?}",
            report.resting
        );
        assert!(
            report.resting.iter().any(|l| l.starts_with("first: ")),
            "{pdk}: resting missing `first:` line: {:?}",
            report.resting
        );
        assert!(
            report.resting.iter().any(|l| l.starts_with("second: ")),
            "{pdk}: resting missing `second:` line: {:?}",
            report.resting
        );
        assert!(
            !report.resting.iter().any(|l| l.starts_with("without ")),
            "{pdk}: spliced buffer has no schematic MOSFETs so must not carry schematic `without ...`: {:?}",
            report.resting
        );

        assert_eq!(
            estimate_problems(&report),
            Vec::<String>::new(),
            "{pdk}: estimate_problems"
        );

        let mut summary_lines = Vec::new();
        print_summary(&report, &BTreeMap::new(), &HashMap::new(), &mut |line| {
            summary_lines.push(line);
        })
        .expect("print_summary");
        for rest_line in &report.resting {
            assert!(
                summary_lines.iter().any(|l| l == &format!("  {rest_line}")),
                "{pdk}: print_summary missing indented resting line {rest_line:?} in:\n{}",
                summary_lines.join("\n")
            );
        }

        // 2. Stress record and read-back on gf180mcuD (none on sky130A).
        if pdk == "gf180mcuD" {
            assert_eq!(report.stressed.len(), 1, "gf180mcuD: one stressed estimate");
            let stressed = &report.stressed[0];
            assert_eq!(stressed.estimate, "estimated_diffusion_stress");
            assert_eq!(
                stressed.children,
                vec![
                    "//blocks/buffer:inverter_x3".to_string(),
                    "//blocks/inverter:inverter".to_string(),
                ]
            );
            assert!(stressed.fingers > 0, "gf180mcuD: positive stressed fingers");
            assert!(
                stressed.sessions > 0,
                "gf180mcuD: positive stressed sessions"
            );
            assert!(
                stressed.instances > 0,
                "gf180mcuD: positive stressed instances"
            );
            assert_eq!(stressed.scaled, stressed.instances);
            assert_eq!(stressed.scales, vec![1.0]);
            assert_eq!(stressed.read_back_sessions, stressed.sessions);
            assert!(stressed.read_back_fingers > 0);
            assert!(
                stressed.read_back_scales.iter().all(|&s| s == 1.0),
                "gf180mcuD: unexpected read_back_scales: {:?}",
                stressed.read_back_scales
            );
            assert!(
                stressed.read_back_problems.is_empty(),
                "gf180mcuD: stress read_back_problems: {:?}",
                stressed.read_back_problems
            );
            assert!(
                summary_lines.iter().any(|l| {
                    l.contains("in extracted children //blocks/buffer:inverter_x3 and //blocks/inverter:inverter")
                        && l.contains("diffusion's stress")
                        && !l.contains("after layout")
                }),
                "gf180mcuD: summary should mention child diffusion's stress without 'after layout':\n{}",
                summary_lines.join("\n")
            );
        } else {
            assert!(report.stressed.is_empty(), "{pdk}: no stressed estimates");
        }

        // 3. Spliced BlockUnderTest carries the exact extracted child modules.
        assert_eq!(
            but.report.as_option().map(|r| r.child_forms.len()),
            Some(2),
            "{pdk}: spliced BlockUnderTest carries child_forms"
        );

        // 4. Nominal deck subcircuits match children's post-layout nominal decks line for line.
        let spliced_first = find_subckt(&pool, "ordinary", &first.module);
        let child_first = find_subckt(&inv_pool, "ordinary", &first.module);
        assert_eq!(
            spliced_first, child_first,
            "{pdk}: `first` ({}) subcircuit in nominal deck must match //blocks/inverter post-layout line for line",
            first.module
        );

        let spliced_second = find_subckt(&pool, "ordinary", &second.module);
        let child_second = find_subckt(&invx3_pool, "ordinary", &second.module);
        assert_eq!(
            spliced_second, child_second,
            "{pdk}: `second` ({}) subcircuit in nominal deck must match //blocks/buffer:inverter_x3 post-layout line for line",
            second.module
        );

        // 5. Monte Carlo on `cycling` (`driver(dut(), child = "X1")`):
        //    `first` is cloned 5 times (4 driver stages + DUT.X1), `second` keeps its name,
        //    all 6 subcircuits carry disjoint `ledare_mm_*` parameters, and sigma > 0.
        let mm_decks = pool.request_decks("mismatch");
        assert!(
            !mm_decks.is_empty(),
            "{pdk}: expected mismatch request decks"
        );
        let clone_prefix = format!("ledare_cards__{}__", first.module);
        let mut verified_mc_deck = false;
        for (req_name, req) in &mm_decks {
            let subckts = subckts_in_deck(&req.deck);
            let clones: Vec<(&String, &Vec<String>)> = subckts
                .iter()
                .filter(|(name, _)| name.starts_with(&clone_prefix))
                .collect();
            if clones.is_empty() {
                continue;
            }
            verified_mc_deck = true;
            assert!(
                !subckts.contains_key(&first.module),
                "{pdk} ({req_name}): original multi-placed {} should be replaced by clones",
                first.module
            );
            assert_eq!(
                clones.len(),
                5,
                "{pdk} ({req_name}): expected 5 clones of {} (4 XDRIVER + 1 DUT.X1), got {:?}",
                first.module,
                clones.iter().map(|(n, _)| *n).collect::<Vec<_>>()
            );
            let second_lines = subckts.get(&second.module).unwrap_or_else(|| {
                panic!(
                    "{pdk} ({req_name}): single-placed {} should keep its original name",
                    second.module
                )
            });

            let mut seen_params: BTreeMap<String, String> = BTreeMap::new();
            for (sub_name, lines) in clones
                .into_iter()
                .chain(std::iter::once((&second.module, second_lines)))
            {
                let params = mismatch_params_in_lines(lines);
                assert!(
                    !params.is_empty(),
                    "{pdk} ({req_name}): subcircuit {sub_name} must carry ledare_mm_* parameters"
                );
                for param in params {
                    if let Some(prev) = seen_params.insert(param.clone(), sub_name.clone()) {
                        panic!(
                            "{pdk} ({req_name}): mismatch parameter {param} shared between {prev} and {sub_name}"
                        );
                    }
                }
            }
        }
        assert!(
            verified_mc_deck,
            "{pdk}: no mismatch deck had cloned `{clone_prefix}*` subcircuits"
        );

        for label in ["driven_rising_delay_sigma", "driven_falling_delay_sigma"] {
            let summary = report
                .expectations
                .iter()
                .find(|e| e.test == "test_driven_mismatch" && e.label == label)
                .unwrap_or_else(|| {
                    panic!("{pdk}: missing expectation test_driven_mismatch/{label}")
                });
            let sigma_val = summary.worst.value;
            assert!(
                sigma_val > 0.0,
                "{pdk}: {label} should show non-zero mismatch spread across 8 samples, got {sigma_val}"
            );
        }

        // 6. Operating-point join (`bench_view::op::snapshot`) lists extracted children's devices.
        let stages = pool.stages();
        let (stage, pos) = find_first_op_simulation(&stages, "ordinary");
        let sim = stages.simulated(stage, pos).expect("op simulated");
        let session = stages.session(sim.member, false).expect("op session");
        let snap = bench_view::op::snapshot(&sim, &session, "DUT").expect("op snapshot");
        assert_eq!(snap.error, "", "{pdk}: op snapshot error");
        assert!(
            snap.unjoined.is_empty(),
            "{pdk}: unexpected unjoined devices: {:?}",
            snap.unjoined
        );
        let parts: BTreeSet<&str> = snap.devices.iter().map(|d| d.part.as_str()).collect();
        assert_eq!(
            parts,
            BTreeSet::from(["X1/MN", "X1/MP", "X2/MN", "X2/MP"]),
            "{pdk}: op snapshot devices should join both extracted stages' MOSFETs"
        );
    }
}

#[test]
fn buffer_parent_extracted_both_pdks() {
    for (pdk, prefix, buf_prefix) in [
        ("sky130A", "BUFFER_PARENT_SKY130A", "BUFFER_SKY130A"),
        ("gf180mcuD", "BUFFER_PARENT_GF180MCUD", "BUFFER_GF180MCUD"),
    ] {
        let report: SpecReport = decode_binpb(&rlocation(&format!("{prefix}_REPORT")));
        let pool = PoolInspection::load(&format!("{prefix}_POOL"));
        let buf_pool = PoolInspection::load(&format!("{buf_prefix}_POOL"));

        // 1. Report structure, child_forms, resting, wording, and passing mid_probe checks.
        assert_eq!(report.pdk, pdk, "{pdk}: report pdk");
        assert_eq!(
            report.netlist,
            EnumValue::Known(spec_report::Netlist::SCHEMATIC),
            "{pdk}: spliced check stays SCHEMATIC"
        );
        assert!(
            report.lvs.as_option().is_none(),
            "{pdk}: layoutless variant carries no own LVS"
        );
        assert!(
            report.errors.is_empty(),
            "{pdk}: unexpected errors: {:?}",
            report.errors
        );
        let labels: BTreeSet<&str> = report
            .expectations
            .iter()
            .filter(|e| e.test == "test_mid_probe")
            .map(|e| {
                assert!(e.passed, "{pdk}: test_mid_probe/{} failed", e.label);
                e.label.as_str()
            })
            .collect();
        assert_eq!(
            labels,
            BTreeSet::from([
                "high_input_mid_low",
                "high_input_output_high",
                "low_input_mid_high",
                "low_input_output_low",
            ]),
            "{pdk}: all four mid_probe expectations must pass"
        );

        assert_eq!(report.child_forms.len(), 1, "{pdk}: one child_form");
        let buf_form = &report.child_forms[0];
        assert_eq!(buf_form.field, "buffer");
        assert_eq!(buf_form.target, "//blocks/buffer:buffer");
        assert_eq!(buf_form.form, EnumValue::Known(child_form::Form::EXTRACTED));
        assert!(!buf_form.unplaced);
        assert!(!buf_form.module.is_empty());
        assert!(!buf_form.lvs_cell.is_empty());
        assert!(!buf_form.lvs_gds_sha256.is_empty());
        assert!(!buf_form.resting.is_empty());

        assert!(
            report.resting.iter().any(|l| {
                l.contains("with buffer as extracted from its layout") && l.contains("isn't drawn")
            }),
            "{pdk}: resting missing child_forms headline: {:?}",
            report.resting
        );
        assert!(
            report.resting.iter().any(|l| l.starts_with("buffer: ")),
            "{pdk}: resting missing `buffer:` line: {:?}",
            report.resting
        );
        assert!(
            !report.resting.iter().any(|l| l.starts_with("without ")),
            "{pdk}: no schematic MOSFETs in buffer_parent: {:?}",
            report.resting
        );
        assert_eq!(
            estimate_problems(&report),
            Vec::<String>::new(),
            "{pdk}: estimate_problems"
        );

        let mut summary_lines = Vec::new();
        print_summary(&report, &BTreeMap::new(), &HashMap::new(), &mut |line| {
            summary_lines.push(line);
        })
        .expect("print_summary");
        for rest_line in &report.resting {
            assert!(
                summary_lines.iter().any(|l| l == &format!("  {rest_line}")),
                "{pdk}: print_summary missing indented resting line {rest_line:?}"
            );
        }

        // 2. Stress record and read-back on gf180mcuD.
        if pdk == "gf180mcuD" {
            assert_eq!(report.stressed.len(), 1, "gf180mcuD: one stressed estimate");
            let stressed = &report.stressed[0];
            assert_eq!(stressed.estimate, "estimated_diffusion_stress");
            assert_eq!(
                stressed.children,
                vec!["//blocks/buffer:buffer".to_string()]
            );
            assert!(stressed.fingers > 0);
            assert!(stressed.sessions > 0);
            assert!(stressed.instances > 0);
            assert_eq!(stressed.scaled, stressed.instances);
            assert_eq!(stressed.scales, vec![1.0]);
            assert_eq!(stressed.read_back_sessions, stressed.sessions);
            assert!(stressed.read_back_fingers > 0);
            assert!(
                stressed.read_back_scales.iter().all(|&s| s == 1.0),
                "gf180mcuD: unexpected read_back_scales: {:?}",
                stressed.read_back_scales
            );
            assert!(stressed.read_back_problems.is_empty());
        } else {
            assert!(report.stressed.is_empty());
        }

        // 3. Nominal deck subcircuit matches //blocks/buffer post-layout nominal deck line for line.
        let spliced_buf = find_subckt(&pool, "ordinary", &buf_form.module);
        let child_buf = find_subckt(&buf_pool, "ordinary", &buf_form.module);
        assert_eq!(
            spliced_buf, child_buf,
            "{pdk}: `buffer` ({}) subcircuit in nominal deck must match //blocks/buffer post-layout line for line",
            buf_form.module
        );

        // 4. Operating-point join lists extracted buffer's MOSFETs under XBUF.
        let stages = pool.stages();
        let (stage, pos) = find_first_op_simulation(&stages, "ordinary");
        let sim = stages.simulated(stage, pos).expect("op simulated");
        let session = stages.session(sim.member, false).expect("op session");
        let snap = bench_view::op::snapshot(&sim, &session, "DUT").expect("op snapshot");
        assert_eq!(snap.error, "", "{pdk}: op snapshot error");
        assert!(
            snap.unjoined.is_empty(),
            "{pdk}: unexpected unjoined devices: {:?}",
            snap.unjoined
        );
        let parts: BTreeSet<&str> = snap.devices.iter().map(|d| d.part.as_str()).collect();
        assert_eq!(
            parts,
            BTreeSet::from(["XBUF/X1/MN", "XBUF/X1/MP", "XBUF/X2/MN", "XBUF/X2/MP"]),
            "{pdk}: op snapshot devices should join all four MOSFETs inside extracted XBUF"
        );
    }
}

#[test]
fn verification_views_and_summaries_for_spliced_and_plain_specimens() {
    // 1. buffer_stages_extracted on both PDKs: drawn .schi block with two
    //    extracted children (X1 -> first, X2 -> second).
    for (pdk, prefix) in [
        ("sky130A", "BUFFER_STAGES_SKY130A"),
        ("gf180mcuD", "BUFFER_STAGES_GF180MCUD"),
    ] {
        let report: SpecReport = decode_binpb(&rlocation(&format!("{prefix}_REPORT")));
        let view: BenchView = decode_binpb(&rlocation(&format!("{prefix}_VIEW_DATA")));
        let html = fs::read_to_string(rlocation(&format!("{prefix}_VIEW_HTML")))
            .expect("read verification view html");
        let summary = fs::read_to_string(rlocation(&format!("{prefix}_VIEW_SUMMARY")))
            .expect("read verification view summary");

        assert!(
            view.extracted.as_option().is_none(),
            "{pdk}: layoutless variant has no extracted stage"
        );
        let sch = view.schematic.as_option().expect("schematic stage present");
        assert_eq!(sch.netlist, "schematic");
        assert_eq!(sch.child_forms.len(), 2, "{pdk}: two child_forms in view");
        assert_eq!(sch.child_forms[0].field, "first");
        assert_eq!(sch.child_forms[0].form, "extracted");
        assert_eq!(sch.child_forms[0].target, "//blocks/inverter:inverter");
        assert!(!sch.child_forms[0].lvs_cell.is_empty());
        assert!(!sch.child_forms[0].lvs_gds_sha256.is_empty());
        assert_eq!(sch.child_forms[1].field, "second");
        assert_eq!(sch.child_forms[1].form, "extracted");
        assert_eq!(sch.child_forms[1].target, "//blocks/buffer:inverter_x3");
        assert_eq!(
            sch.child_forms_unwired,
            "the wiring between buffer's children isn't drawn"
        );
        for rest in &report.resting {
            assert!(
                sch.notes.iter().any(|n| n == rest),
                "{pdk}: view notes missing report.resting line {rest:?}: {:?}",
                sch.notes
            );
        }
        // Drawn .schi block populates block_child_fields for schematic badges.
        let level0 = view
            .block_child_fields
            .iter()
            .find(|l| l.level == 0)
            .expect("level 0 block_child_fields");
        let inst_map: BTreeMap<&str, &str> = level0
            .instances
            .iter()
            .map(|i| (i.instance.as_str(), i.field.as_str()))
            .collect();
        assert_eq!(
            inst_map,
            BTreeMap::from([("X1", "first"), ("X2", "second")]),
            "{pdk}: level 0 instance-to-field map"
        );

        // Built HTML carries JSON `cf`, `bcf`, Children toggle markup, and
        // static fallback details.children-panel.
        assert!(
            html.contains(
                "\"cf\":{\"tally\":\"2 extracted\",\"unwired\":\"the wiring between buffer's children isn't drawn\",\"list\":["
            ),
            "{pdk}: HTML missing cf JSON"
        );
        assert!(
            html.contains("\"bcf\":{\"0\":{\"X1\":\"first\",\"X2\":\"second\"}}"),
            "{pdk}: HTML missing bcf JSON"
        );
        assert!(
            html.contains("<details class=\"children-panel inspector\">"),
            "{pdk}: HTML missing static children-panel"
        );
        assert!(
            html.contains("data-children=\"toggle\""),
            "{pdk}: HTML missing Children toggle"
        );

        // Summary starts with the Children tree before Results before layout.
        let children_pos = summary
            .find("\nChildren (2 extracted)\n")
            .unwrap_or_else(|| panic!("{pdk}: summary missing Children heading:\n{summary}"));
        let results_pos = summary
            .find("\nResults before layout, schematic (")
            .unwrap_or_else(|| panic!("{pdk}: summary missing Results heading:\n{summary}"));
        assert!(
            children_pos < results_pos,
            "{pdk}: Children tree must precede Results:\n{summary}"
        );
        assert!(
            summary.contains("  first: extracted, //blocks/inverter:inverter, LVS passes ("),
            "{pdk}: summary missing first child line:\n{summary}"
        );
        assert!(
            summary.contains("  second: extracted, //blocks/buffer:inverter_x3, LVS passes ("),
            "{pdk}: summary missing second child line:\n{summary}"
        );
        assert!(
            summary.contains("  the wiring between buffer's children isn't drawn\n"),
            "{pdk}: summary missing unwired line:\n{summary}"
        );
    }

    // 2. buffer_parent_extracted on both PDKs: .schi.star script block with one
    //    extracted child (`buffer`).
    for (pdk, prefix) in [
        ("sky130A", "BUFFER_PARENT_SKY130A"),
        ("gf180mcuD", "BUFFER_PARENT_GF180MCUD"),
    ] {
        let view: BenchView = decode_binpb(&rlocation(&format!("{prefix}_VIEW_DATA")));
        let html = fs::read_to_string(rlocation(&format!("{prefix}_VIEW_HTML")))
            .expect("read verification view html");
        let summary = fs::read_to_string(rlocation(&format!("{prefix}_VIEW_SUMMARY")))
            .expect("read verification view summary");

        let sch = view.schematic.as_option().expect("schematic stage");
        assert_eq!(sch.child_forms.len(), 1, "{pdk}: one child_form");
        assert_eq!(sch.child_forms[0].field, "buffer");
        assert_eq!(sch.child_forms[0].form, "extracted");
        assert_eq!(sch.child_forms[0].target, "//blocks/buffer:buffer");
        assert_eq!(
            sch.child_forms_unwired,
            "the wiring between buffer_parent's children isn't drawn"
        );
        assert!(
            view.block_child_fields.is_empty(),
            "{pdk}: script block has no drawn schematic hierarchy"
        );
        assert!(
            html.contains(
                "\"cf\":{\"tally\":\"1 extracted\",\"unwired\":\"the wiring between buffer_parent's children isn't drawn\",\"list\":["
            ),
            "{pdk}: HTML missing cf JSON"
        );
        assert!(!html.contains("\"bcf\":"), "{pdk}: unexpected bcf JSON");
        assert!(
            summary.contains("\nChildren (1 extracted)\n  buffer: extracted, //blocks/buffer:buffer, LVS passes ("),
            "{pdk}: summary missing buffer child:\n{summary}"
        );
        assert!(
            summary.contains("  the wiring between buffer_parent's children isn't drawn\n"),
            "{pdk}: summary missing unwired line:\n{summary}"
        );
    }

    // 3. Plain target (buffer_parent without child_forms): no cf, no bcf, no
    //    static children-panel, and no Children section in summary.
    let plain_view: BenchView = decode_binpb(&rlocation("BUFFER_PARENT_PLAIN_SKY130A_VIEW_DATA"));
    let plain_html = fs::read_to_string(rlocation("BUFFER_PARENT_PLAIN_SKY130A_VIEW_HTML"))
        .expect("read plain html");
    let plain_summary = fs::read_to_string(rlocation("BUFFER_PARENT_PLAIN_SKY130A_VIEW_SUMMARY"))
        .expect("read plain summary");
    let plain_sch = plain_view.schematic.as_option().expect("plain schematic");
    assert!(plain_sch.child_forms.is_empty());
    assert!(plain_sch.child_forms_unwired.is_empty());
    assert!(plain_view.block_child_fields.is_empty());
    assert!(!plain_html.contains("\"cf\":"));
    assert!(!plain_html.contains("\"bcf\":"));
    assert!(!plain_html.contains("<details class=\"children-panel"));
    assert!(!plain_summary.contains("\nChildren"));
}
