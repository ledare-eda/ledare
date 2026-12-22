// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reproducible synthetic 1,024-unit GF180MCU MIM array scaling test verifying
//! emitted mesh cell counts (`top` net `< 250,000`, full cell `< 500,000`),
//! production `electromigration_report` peak RSS (`< 1 GiB`), and production
//! `matching_report` peak RSS (`< 1 GiB`); and `matching_report`'s
//! benchmarks, of a flat cell of the array beside matched and unmatched
//! transistors, and of a parent of no group that places the array and such
//! transistors as tested blocks, with their tested indices and evidence,
//! whose peak RSS is held to `< 256 MiB`.

use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use buffa::{DecodeOptions, Message};
use cell_rust_proto::ledare::{Library, cell::Body as CellBody};
use circuit_rust_proto::ledare::{Package, match_group, module};
use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use matching_report_rust_proto::ledare::MatchingReport;
use mim_array_fixtures::{
    BENCH_FINGERS, HIER_LOGIC, HIER_PAIRS, INHERITED_PAIR_SHORTFALLS, PLATE_W, bench_finger,
    bench_group, bench_mosfet, build_mim_array_fixture, cell_shape, hier_logic_block,
    hier_mim_block, hier_pairs_block, hier_parent,
};

const TOP_CELL_LIMIT: usize = 250_000;
const TOTAL_CELL_LIMIT: usize = 500_000;
const PEAK_RSS_LIMIT_BYTES: u64 = 1 << 30; // 1 GiB
/// The parent of tested blocks given their evidence
/// (proposals/done/hierarchical_matching.md, step 4).
const PARENT_PEAK_RSS_LIMIT_BYTES: u64 = 256 << 20; // 256 MiB

fn runfile(var: &str) -> PathBuf {
    let files = runfiles::Runfiles::create().expect("test runfiles");
    let key = std::env::var(var).unwrap_or_else(|_| panic!("missing env {var}"));
    files
        .rlocation(&key)
        .unwrap_or_else(|| panic!("missing runfile {key}"))
}

fn scratch_dir(name: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

struct MeasuredRun {
    status: ExitStatus,
    wall: Duration,
    cpu: Duration,
    peak_rss_bytes: u64,
    stdout: String,
    stderr: String,
}

fn timeval_to_duration(tv: libc::timeval) -> Duration {
    let secs = u64::try_from(tv.tv_sec).unwrap_or(0);
    let micros = u32::try_from(tv.tv_usec).unwrap_or(0);
    Duration::new(secs, micros.saturating_mul(1_000))
}

/// Runs one child process pinned to single-CPU thread environment variables
/// and reaps it with `wait4` to capture wall time, user+sys CPU time, and peak
/// RSS.
fn run_measured(cmd: &mut Command, dir: &Path, tag: &str) -> MeasuredRun {
    let stdout_path = dir.join(format!("{tag}.stdout"));
    let stderr_path = dir.join(format!("{tag}.stderr"));
    let stdout_file = File::create(&stdout_path).expect("create stdout");
    let stderr_file = File::create(&stderr_path).expect("create stderr");
    cmd.stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file))
        .env("OMP_NUM_THREADS", "1")
        .env("OPENBLAS_NUM_THREADS", "1")
        .env("MKL_NUM_THREADS", "1")
        .env("RAYON_NUM_THREADS", "1");

    let start = Instant::now();
    let child = cmd.spawn().expect("spawn child");
    let pid = child.id() as libc::pid_t;
    let mut raw_status: libc::c_int = 0;
    // SAFETY: `rusage` is a plain C struct zero-initialized before `wait4`.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: `pid` is our live direct child process and `raw_status`/`usage`
        // are valid mutable pointers.
        let rc = unsafe { libc::wait4(pid, &mut raw_status, 0, &mut usage) };
        if rc == pid {
            break;
        }
        assert!(
            rc < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR),
            "wait4 failed for pid {pid}: {}",
            std::io::Error::last_os_error()
        );
    }
    let wall = start.elapsed();
    // `child` has already been reaped by `wait4`; dropping `Child` on Unix
    // does not call `waitpid` again.
    drop(child);

    let cpu =
        timeval_to_duration(usage.ru_utime).saturating_add(timeval_to_duration(usage.ru_stime));
    #[cfg(target_os = "macos")]
    let peak_rss_bytes = usage.ru_maxrss as u64;
    #[cfg(not(target_os = "macos"))]
    let peak_rss_bytes = (usage.ru_maxrss as u64).saturating_mul(1024);

    let stdout = std::fs::read_to_string(&stdout_path).expect("read stdout");
    let stderr = std::fs::read_to_string(&stderr_path).expect("read stderr");
    MeasuredRun {
        status: ExitStatus::from_raw(raw_status),
        wall,
        cpu,
        peak_rss_bytes,
        stdout,
        stderr,
    }
}

#[test]
fn synthetic_1024_unit_gf180mcu_mim_array_meets_cell_and_rss_gates() {
    let dir = scratch_dir("mim1024_scaling");
    let (library, package, readings) = build_mim_array_fixture();

    let cells_path = dir.join("cells.binpb");
    let circuit_path = dir.join("circuit.binpb");
    let readings_path = dir.join("readings.binpb");
    std::fs::write(&cells_path, library.encode_to_vec()).expect("write cells");
    std::fs::write(&circuit_path, package.encode_to_vec()).expect("write circuit");
    std::fs::write(&readings_path, readings.encode_to_vec()).expect("write readings");

    let descriptor = runfile("GF180MCUD_DESCRIPTOR");
    let em_config = runfile("GF180MCUD_ELECTROMIGRATION_CONFIG");
    let matching_config = runfile("GF180MCUD_MATCHING_CONFIG");

    // 1. Exact per-net emitted cell counts (optimized probe binary).
    let mut counts_cmd = Command::new(runfile("MIM_CELL_COUNTS_PROGRAM"));
    counts_cmd
        .arg(format!("--descriptor={}", descriptor.display()))
        .arg(format!("--cells={}", cells_path.display()))
        .arg(format!("--circuit={}", circuit_path.display()));
    let counts_run = run_measured(&mut counts_cmd, &dir, "counts");
    assert!(
        counts_run.status.success(),
        "mim_array_cell_counts failed ({}): {}",
        counts_run.status,
        counts_run.stderr
    );
    let mut per_net: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for line in counts_run.stdout.lines() {
        let mut parts = line.split('\t');
        let net = parts.next().expect("net").to_string();
        let emitted: usize = parts.next().expect("emitted").parse().expect("usize");
        let nodes: usize = parts.next().expect("nodes").parse().expect("usize");
        per_net.insert(net, (emitted, nodes));
    }
    assert_eq!(per_net.len(), 17, "expected top + 16 column nets");
    let (top_cells, top_nodes) = per_net["top"];
    let total_cells: usize = per_net.values().map(|&(c, _)| c).sum();
    let total_nodes: usize = per_net.values().map(|&(_, n)| n).sum();

    // 2. Production `electromigration_report` end-to-end (switching activity).
    let em_report_path = dir.join("em_report.binpb");
    let mut em_cmd = Command::new(runfile("ELECTROMIGRATION_PROGRAM"));
    em_cmd
        .arg("report")
        .arg(format!("--cells={}", cells_path.display()))
        .arg(format!("--circuit={}", circuit_path.display()))
        .arg("--pdk=gf180mcuD")
        .arg(format!("--descriptor={}", descriptor.display()))
        .arg("--block=//test:mim1024")
        .arg(format!("--config={}", em_config.display()))
        .arg(format!("--readings={}", readings_path.display()))
        .arg(format!("--report={}", em_report_path.display()))
        .arg("--in-process");
    let em_run = run_measured(&mut em_cmd, &dir, "em");
    assert!(
        em_run.status.success(),
        "electromigration_report failed ({}): {}",
        em_run.status,
        em_run.stderr
    );
    let em_bytes = std::fs::read(&em_report_path).expect("read em report");
    let em_report: ElectromigrationReport = DecodeOptions::new()
        .with_unknown_field_limit(usize::MAX)
        .decode_from_slice(&em_bytes)
        .expect("decode em report");
    assert!(
        em_report.error.is_empty(),
        "electromigration_report reported error: {}",
        em_report.error
    );
    assert_eq!(
        em_report.nets.len(),
        17,
        "expected all 17 nets in EM report"
    );
    let top_em = em_report
        .nets
        .iter()
        .find(|n| n.net == "top")
        .expect("top net in EM report");
    let top_m5 = top_em
        .layers
        .iter()
        .find(|l| l.layer == "m5")
        .expect("top m5 layer");
    assert!(
        top_m5.worst.as_option().is_some_and(|w| w.value_ma > 0.0),
        "expected nonzero switching current on top m5"
    );

    // 3. Production `matching_report` end-to-end (`EQUAL_WIRING` over all 1,024 units).
    let match_report_path = dir.join("matching_report.binpb");
    let mut match_cmd = Command::new(runfile("MATCHING_PROGRAM"));
    match_cmd
        .arg("report")
        .arg("--pdk=gf180mcuD")
        .arg(format!("--descriptor={}", descriptor.display()))
        .arg(format!("--cells={}", cells_path.display()))
        .arg(format!("--circuit={}", circuit_path.display()))
        .arg(format!("--config={}", matching_config.display()))
        .arg(format!("--report={}", match_report_path.display()));
    let match_run = run_measured(&mut match_cmd, &dir, "matching");
    assert!(
        match_run.status.success(),
        "matching_report failed ({}): {}",
        match_run.status,
        match_run.stderr
    );
    let match_bytes = std::fs::read(&match_report_path).expect("read matching report");
    let match_report: MatchingReport = DecodeOptions::new()
        .with_unknown_field_limit(usize::MAX)
        .decode_from_slice(&match_bytes)
        .expect("decode matching report");
    assert!(
        match_report.error.is_empty(),
        "matching_report reported error: {}",
        match_report.error
    );
    assert_eq!(match_report.groups.len(), 1, "expected 1 matched group");
    let group = &match_report.groups[0];
    assert!(
        group.unchecked.is_empty(),
        "group was unchecked: {}",
        group.unchecked
    );
    let same_wiring = group
        .rules
        .iter()
        .find(|r| r.rule == "equal_wiring")
        .unwrap_or_else(|| {
            panic!(
                "expected same wiring rule to be measured, got: {:?}",
                group.rules.iter().map(|r| &r.rule).collect::<Vec<_>>()
            )
        });
    assert!(
        same_wiring.inapplicable.is_empty()
            && same_wiring.value.is_finite()
            && same_wiring.value > 0.0
            && same_wiring
                .detail
                .starts_with("each member's wiring on top ")
            && same_wiring.detail.contains(" ohms, "),
        "expected finite measured wiring spread on top net, got: value={}, detail={:?}, inapplicable={:?}",
        same_wiring.value,
        same_wiring.detail,
        same_wiring.inapplicable
    );

    eprintln!(
        "1,024-unit GF180MCU MIM array benchmarks:\n  \
         top net: {top_cells} emitted cells ({top_nodes} final nodes)\n  \
         full cell (17 nets): {total_cells} emitted cells ({total_nodes} final nodes)\n  \
         cell-count probe: cpu {:.2} s (wall {:.2} s), peak RSS {:.1} MiB\n  \
         electromigration_report: cpu {:.2} s (wall {:.2} s), peak RSS {:.1} MiB\n  \
         matching_report: cpu {:.2} s (wall {:.2} s), peak RSS {:.1} MiB",
        counts_run.cpu.as_secs_f64(),
        counts_run.wall.as_secs_f64(),
        counts_run.peak_rss_bytes as f64 / (1024.0 * 1024.0),
        em_run.cpu.as_secs_f64(),
        em_run.wall.as_secs_f64(),
        em_run.peak_rss_bytes as f64 / (1024.0 * 1024.0),
        match_run.cpu.as_secs_f64(),
        match_run.wall.as_secs_f64(),
        match_run.peak_rss_bytes as f64 / (1024.0 * 1024.0),
    );

    assert!(
        top_cells < TOP_CELL_LIMIT,
        "top net emitted {top_cells} cells (limit {TOP_CELL_LIMIT})"
    );
    assert!(
        total_cells < TOTAL_CELL_LIMIT,
        "full cell emitted {total_cells} cells (limit {TOTAL_CELL_LIMIT})"
    );
    assert!(
        em_run.peak_rss_bytes < PEAK_RSS_LIMIT_BYTES,
        "electromigration_report peak RSS {} bytes (limit {PEAK_RSS_LIMIT_BYTES})",
        em_run.peak_rss_bytes
    );
    assert!(
        match_run.peak_rss_bytes < PEAK_RSS_LIMIT_BYTES,
        "matching_report peak RSS {} bytes (limit {PEAK_RSS_LIMIT_BYTES})",
        match_run.peak_rss_bytes
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Matched MOSFET groups beside the MIM array in `matching_report`'s
/// benchmark (their fingers per member are `BENCH_FINGERS`), and the
/// unmatched transistors around them, as a converter's logic stands beside
/// its array; the groups and the transistors each times
/// `MATCHING_BENCHMARK_SCALE`, 1 unless the run sets it (`--test_env`).
const BENCH_GROUPS: i64 = 32;
const BENCH_LOGIC: i64 = 8_000;

fn bench_scale() -> i64 {
    std::env::var("MATCHING_BENCHMARK_SCALE").map_or(1, |n| n.parse().expect("a whole number"))
}

/// The 1,024-unit MIM array, its group asking every geometric rule that a
/// capacitor's group can, beside `groups` interdigitated pairs asking every
/// geometric rule of the precise preset's but the same wiring and the
/// non-minimum size, and `logic` single-finger transistors in rows
/// with a rail over their sources and buses over their gates: a flat cell
/// whose matched groups' measures read the whole cell's shapes.
fn build_matching_benchmark_fixture(groups: i64, logic: i64) -> (Library, Package) {
    use match_group::Geometry as G;
    let (mut library, mut package) = {
        let (library, package, _) = build_mim_array_fixture();
        (library, package)
    };
    let Some(CellBody::Geometry(geometry)) = &mut library.cells[0].body else {
        panic!("the MIM array's cell is drawn");
    };
    let Some(module::Body::Netlist(netlist)) = &mut package.modules[0].body else {
        panic!("the MIM array's module is a netlist");
    };
    let shapes = &mut geometry.shapes;
    let x0 = 250_000;
    let rules = [
        G::UNIT_DEVICES,
        G::GATE_DIRECTION,
        G::PROXIMITY,
        G::SAME_WELL,
        G::SAME_CONTACT_POSITIONS,
        G::CURRENT_DIRECTION,
        G::INTERDIGITATION,
        G::END_DUMMIES,
        G::EQUAL_DIFFUSION_LENGTHS,
        G::EQUAL_METAL_COVERAGE,
        G::NO_MIM_ABOVE,
        G::COMMON_CENTROID,
        G::EQUAL_SECOND_MOMENTS,
        G::COMPACT_PLACEMENT,
        G::EQUAL_WELL_EDGES,
        G::NO_UNRELATED_CONDUCTORS,
    ];
    let capacitors: Vec<String> = (netlist.devices.iter()).map(|d| d.name.clone()).collect();
    netlist.intents = vec![bench_group(
        capacitors,
        &[
            G::UNIT_DEVICES,
            G::PROXIMITY,
            G::END_DUMMIES,
            G::EQUAL_METAL_COVERAGE,
            G::NO_MIM_ABOVE,
            G::COMMON_CENTROID,
            G::EQUAL_SECOND_MOMENTS,
            G::COMPACT_PLACEMENT,
            G::NO_UNRELATED_CONDUCTORS,
        ],
    )];
    let mut nets: Vec<String> = vec!["vss".to_string(), "clk".to_string()];
    for g in 0..groups {
        let y = g * 4_000;
        let (s, ga, gb) = (format!("t{g}"), format!("pa{g}"), format!("pb{g}"));
        let (da, db) = (format!("oa{g}"), format!("ob{g}"));
        for k in 0..2 * BENCH_FINGERS {
            let (gate, drain) = if k % 2 == 0 { (&ga, &da) } else { (&gb, &db) };
            bench_finger(shapes, x0 + k * 2_000, y, &s, gate, drain);
        }
        let x1 = x0 + 2 * BENCH_FINGERS * 2_000;
        shapes.push(cell_shape("nplus", "", x0 - 300, y - 300, x1, y + 1300));
        shapes.push(cell_shape("m1", &s, x0, y + 200, x1, y + 400));
        shapes.push(cell_shape("m2", "clk", x0, y + 450, x1, y + 550));
        let (a, b) = (format!("MA{g}"), format!("MB{g}"));
        let fingers = BENCH_FINGERS as i32;
        netlist
            .devices
            .push(bench_mosfet(&a, &s, &ga, &da, fingers));
        netlist
            .devices
            .push(bench_mosfet(&b, &s, &gb, &db, fingers));
        netlist.intents.push(bench_group(vec![a, b], &rules));
        nets.extend([s, ga, gb, da, db]);
    }
    let per_row: i64 = 100;
    let logic_y = groups * 4_000 + 10_000;
    for i in 0..logic {
        let (x, y) = (x0 + (i % per_row) * 2_000, logic_y + (i / per_row) * 3_000);
        let (gate, drain) = (format!("lg{i}"), format!("ld{i}"));
        bench_finger(shapes, x, y, "vss", &gate, &drain);
        netlist
            .devices
            .push(bench_mosfet(&format!("D{i}"), "vss", &gate, &drain, 1));
        nets.extend([gate, drain]);
    }
    let rows = (logic + per_row - 1) / per_row;
    let x1 = x0 + per_row * 2_000;
    for row in 0..rows {
        let y = logic_y + row * 3_000;
        shapes.push(cell_shape("nplus", "", x0 - 300, y - 300, x1, y + 1300));
        shapes.push(cell_shape("m1", "vss", x0, y + 300, x1, y + 700));
    }
    for k in 0..per_row / 4 {
        let x = x0 + k * 8_000 + 600;
        let y1 = logic_y + rows * 3_000;
        shapes.push(cell_shape(
            "m2",
            &format!("bus{k}"),
            x,
            logic_y,
            x + 300,
            y1,
        ));
        nets.push(format!("bus{k}"));
    }
    netlist.nets.extend(nets);
    netlist.nets.sort();
    (library, package)
}

/// `matching_report`'s benchmark: the program measures every group of a
/// flat cell of a 1,024-unit MIM array beside matched MOSFET pairs and
/// thousands of unmatched transistors, within the RSS gate, and writes the
/// time it took. With `MATCHING_BENCHMARK_BASE` naming another build of the
/// program (`--test_env`), that one measures the same cell too and must
/// write the same report, to the byte, and both times are written:
/// decisions/signoff.md, "The matching check's measures find a cell's
/// shapes, fingers and units near a rectangle by a tree ...", has the
/// figures.
#[test]
fn matching_report_measures_a_mim_array_beside_mosfet_groups() {
    let dir = scratch_dir("matching_benchmark");
    let (groups, logic) = (BENCH_GROUPS * bench_scale(), BENCH_LOGIC * bench_scale());
    let (library, package) = build_matching_benchmark_fixture(groups, logic);
    let cells_path = dir.join("cells.binpb");
    let circuit_path = dir.join("circuit.binpb");
    std::fs::write(&cells_path, library.encode_to_vec()).expect("write cells");
    std::fs::write(&circuit_path, package.encode_to_vec()).expect("write circuit");
    let descriptor = runfile("GF180MCUD_DESCRIPTOR");
    let config = runfile("GF180MCUD_MATCHING_CONFIG");
    let run = |program: &Path, tag: &str| -> (MeasuredRun, Vec<u8>) {
        let report = dir.join(format!("{tag}.binpb"));
        let mut cmd = Command::new(program);
        cmd.arg("report")
            .arg("--pdk=gf180mcuD")
            .arg(format!("--descriptor={}", descriptor.display()))
            .arg(format!("--cells={}", cells_path.display()))
            .arg(format!("--circuit={}", circuit_path.display()))
            .arg(format!("--config={}", config.display()))
            .arg(format!("--report={}", report.display()));
        let measured = run_measured(&mut cmd, &dir, tag);
        assert!(
            measured.status.success(),
            "{tag} matching_report failed ({}): {}",
            measured.status,
            measured.stderr
        );
        (measured, std::fs::read(&report).expect("read the report"))
    };
    let (this, bytes) = run(&runfile("MATCHING_PROGRAM"), "matching");
    let report: MatchingReport = DecodeOptions::new()
        .with_unknown_field_limit(usize::MAX)
        .decode_from_slice(&bytes)
        .expect("decode matching report");
    assert!(report.error.is_empty(), "{}", report.error);
    assert_eq!(report.groups.len(), 1 + groups as usize);
    for group in &report.groups {
        assert!(
            group.unchecked.is_empty(),
            "{}: {}",
            group.name,
            group.unchecked
        );
        let measured = (group.rules.iter()).filter(|r| r.inapplicable.is_empty());
        assert!(
            measured.count() >= 7,
            "{} measured too few rules",
            group.name
        );
    }
    let crossed = (report.groups.iter())
        .flat_map(|g| &g.rules)
        .any(|r| r.rule == "no_unrelated_conductors" && !r.passed);
    assert!(crossed, "the clock crosses the pairs' gates");
    let mib = |run: &MeasuredRun| run.peak_rss_bytes as f64 / (1024.0 * 1024.0);
    eprintln!(
        "matching_report of a 1,024-unit MIM array, {groups} matched pairs of \
         {BENCH_FINGERS} fingers a member and {logic} unmatched transistors: cpu {:.2} s \
         (wall {:.2} s), peak RSS {:.1} MiB",
        this.cpu.as_secs_f64(),
        this.wall.as_secs_f64(),
        mib(&this),
    );
    if let Some(base) = std::env::var_os("MATCHING_BENCHMARK_BASE") {
        let (other, other_bytes) = run(Path::new(&base), "base");
        eprintln!(
            "  base build ({}): cpu {:.2} s (wall {:.2} s), peak RSS {:.1} MiB",
            Path::new(&base).display(),
            other.cpu.as_secs_f64(),
            other.wall.as_secs_f64(),
            mib(&other),
        );
        assert!(other_bytes == bytes, "the base build's report differs");
    }
    assert!(
        this.peak_rss_bytes < PEAK_RSS_LIMIT_BYTES,
        "matching_report peak RSS {} bytes (limit {PEAK_RSS_LIMIT_BYTES})",
        this.peak_rss_bytes
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The labels of the hierarchical benchmark's targets: its children, the
/// MIM array (`hier_mim_block`), the logic (`hier_logic_block`) and the
/// pairs (`hier_pairs_block`), and their parent (`hier_parent`).
const HIER_MIM: &str = "@@//bench:mim1024";
const HIER_LOGIC_TARGET: &str = "@@//bench:logic";
const HIER_PAIRS_TARGET: &str = "@@//bench:pairs";
const HIER_PARENT: &str = "@@//bench:hier";

/// One target's matching report, measured by `matching_report` with the
/// scoped indices, and the evidence that it writes beside it.
struct Scoped {
    run: MeasuredRun,
    report: MatchingReport,
    evidence: Vec<u8>,
}

fn decoded_report(bytes: &[u8]) -> MatchingReport {
    DecodeOptions::new()
        .with_unknown_field_limit(usize::MAX)
        .decode_from_slice(bytes)
        .expect("decode matching report")
}

/// `matching_report`'s benchmark of a hierarchy
/// (proposals/done/hierarchical_matching.md, step 4): a parent of no group of
/// its own places the 1,024-unit MIM array, whose group asks the unrelated
/// conductors, a block of 2,000 unmatched transistors and a block of
/// matched pairs that shares the parent's `vss` with it. Each child's
/// report and evidence are made with its own tested index, as its action
/// makes them, and the parent's with its index, the children's and their
/// evidence (`--child-evidence`): once with the parent's `clk` clear of
/// every child, where no shortfall is the parent's, and once across the
/// MIM array, where the array's unrelated conductors fall short in the
/// parent alone. It writes each run's time and peak RSS and each evidence
/// file's bytes.
#[test]
fn matching_report_measures_a_parent_of_tested_blocks() {
    let dir = scratch_dir("matching_hierarchy");
    let descriptor = runfile("GF180MCUD_DESCRIPTOR");
    let config = runfile("GF180MCUD_MATCHING_CONFIG");
    let program = runfile("MATCHING_PROGRAM");
    let index_program = runfile("MATCHING_INDEX_PROGRAM");
    let write = |name: &str, bytes: Vec<u8>| -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("write a fixture file");
        path
    };
    let index = |tag: &str, target: &str, cells: &Path, children: &[&str]| -> PathBuf {
        let path = dir.join(format!("{tag}_index.binpb"));
        let mut cmd = Command::new(&index_program);
        cmd.arg("--pdk=gf180mcuD")
            .arg(format!("--target={target}"))
            .arg(format!("--cells={}", cells.display()));
        for child in children {
            cmd.arg(format!("--child={child}"));
        }
        cmd.arg(format!("--index={}", path.display()));
        let ran = run_measured(&mut cmd, &dir, &format!("{tag}_index"));
        assert!(
            ran.status.success(),
            "matching_index of {target} failed ({}): {}",
            ran.status,
            ran.stderr
        );
        path
    };
    let report = |tag: &str, cells: &Path, circuit: &Path, scope: &[String]| -> Scoped {
        let report = dir.join(format!("{tag}_report.binpb"));
        let evidence = dir.join(format!("{tag}_evidence.binpb"));
        let mut cmd = Command::new(&program);
        cmd.arg("report")
            .arg("--pdk=gf180mcuD")
            .arg(format!("--descriptor={}", descriptor.display()))
            .arg(format!("--cells={}", cells.display()))
            .arg(format!("--circuit={}", circuit.display()))
            .arg(format!("--config={}", config.display()))
            .args(scope)
            .arg(format!("--evidence={}", evidence.display()))
            .arg(format!("--report={}", report.display()));
        let run = run_measured(&mut cmd, &dir, tag);
        assert!(
            run.status.success(),
            "{tag} matching_report failed ({}): {}",
            run.status,
            run.stderr
        );
        let found = decoded_report(&std::fs::read(&report).expect("read the report"));
        assert!(found.error.is_empty(), "{tag}: {}", found.error);
        Scoped {
            run,
            report: found,
            evidence: std::fs::read(&evidence).expect("read the evidence"),
        }
    };

    // Each child as its own block: its cells, circuit, index, report and
    // evidence.
    let blocks = [
        ("mim1024", HIER_MIM, hier_mim_block()),
        ("logic", HIER_LOGIC_TARGET, hier_logic_block()),
        ("pairs", HIER_PAIRS_TARGET, hier_pairs_block()),
    ];
    let mut indices = Vec::new();
    let mut evidence = Vec::new();
    let mut measured = Vec::new();
    for (tag, target, (library, package)) in &blocks {
        let cells = write(&format!("{tag}_cells.binpb"), library.encode_to_vec());
        let circuit = write(&format!("{tag}_circuit.binpb"), package.encode_to_vec());
        let own = index(tag, target, &cells, &[]);
        let found = report(
            tag,
            &cells,
            &circuit,
            &[format!("--self-index={}", own.display())],
        );
        indices.push(format!("--tested-index={}", own.display()));
        evidence.push(format!(
            "--child-evidence={}",
            write(&format!("{tag}_given.binpb"), found.evidence.clone()).display()
        ));
        measured.push((*tag, found));
    }
    let child =
        |tag: &str| -> &Scoped { &(measured.iter().find(|(t, _)| *t == tag).expect("a child")).1 };
    // The children's own results: the array's group passes its unrelated
    // conductors and measures its wiring on `top` to its pin, unevenly
    // enough to fall short; the logic has no group; each pair's group
    // measures most of its rules and its wiring on `vss` to its pin, and,
    // interdigitated ABAB without dummies, falls short of the common
    // centroid and the end dummies, which its parent inherits.
    let mim = &child("mim1024").report;
    assert_eq!(mim.groups.len(), 1);
    let mim_group = &mim.groups[0];
    assert!(mim_group.unchecked.is_empty(), "{}", mim_group.unchecked);
    let rule_of = |group: &matching_report_rust_proto::ledare::MatchingGroup, rule: &str| {
        let found = (group.rules.iter()).find(|r| r.rule == rule).cloned();
        found.unwrap_or_else(|| panic!("{} measures {rule}", group.name))
    };
    let conductors = rule_of(mim_group, "no_unrelated_conductors");
    assert!(
        conductors.passed && conductors.inapplicable.is_empty(),
        "the array by itself has no unrelated conductor: {conductors:?}"
    );
    let wiring = rule_of(mim_group, "equal_wiring");
    assert!(
        wiring.inapplicable.is_empty()
            && !wiring.passed
            && wiring.value.is_finite()
            && wiring.value > 0.0
            && wiring
                .detail
                .starts_with("each member's wiring on top to its pin"),
        "the array's wiring is measured: {wiring:?}"
    );
    assert!(child("logic").report.groups.is_empty());
    let pairs = &child("pairs").report;
    assert_eq!(pairs.groups.len(), HIER_PAIRS as usize);
    for group in &pairs.groups {
        assert!(
            group.unchecked.is_empty(),
            "{}: {}",
            group.name,
            group.unchecked
        );
        let applied = (group.rules.iter()).filter(|r| r.inapplicable.is_empty());
        assert!(
            applied.count() >= 7,
            "{} measured too few rules",
            group.name
        );
        let wiring = rule_of(group, "equal_wiring");
        assert!(
            wiring.inapplicable.is_empty()
                && wiring.value > 0.0
                && wiring
                    .detail
                    .starts_with("each member's wiring on vss to its pin"),
            "{}'s wiring on vss is measured: {wiring:?}",
            group.name
        );
        for rule in INHERITED_PAIR_SHORTFALLS {
            assert!(
                !rule_of(group, rule).passed,
                "{} falls short of {rule}",
                group.name
            );
        }
    }

    // The parent, clear of its children and crossing the array.
    let children: Vec<&(Library, Package)> = blocks.iter().map(|(_, _, b)| b).collect();
    let labels = [HIER_MIM, HIER_LOGIC_TARGET, HIER_PAIRS_TARGET];
    let mut parents = Vec::new();
    for crossing in [false, true] {
        let tag = if crossing { "crossed" } else { "clear" };
        let (library, package) = hier_parent(&children, crossing);
        let cells = write(&format!("{tag}_cells.binpb"), library.encode_to_vec());
        let circuit = write(&format!("{tag}_circuit.binpb"), package.encode_to_vec());
        let own = index(tag, HIER_PARENT, &cells, &labels);
        let mut scope = vec![format!("--self-index={}", own.display())];
        scope.extend(indices.iter().cloned());
        scope.extend(evidence.iter().cloned());
        let found = report(tag, &cells, &circuit, &scope);
        assert_eq!(
            found.report.groups.len(),
            1 + HIER_PAIRS as usize,
            "{tag}: the parent reports its children's groups"
        );
        // Each shortfall that the parent owns, by its group and rule.
        let owned: Vec<(String, String)> = (found.report.groups.iter())
            .flat_map(|g| {
                (g.rules.iter())
                    .filter(|r| !r.passed && !r.inner)
                    .map(|r| (g.name.clone(), r.rule.clone()))
            })
            .collect();
        // The pairs' own shortfalls stay theirs, the parent's clk being far
        // from them.
        for group in (found.report.groups.iter()).filter(|g| g.name.starts_with("XA/")) {
            for rule in INHERITED_PAIR_SHORTFALLS {
                let r = rule_of(group, rule);
                assert!(
                    !r.passed && r.inner,
                    "{tag}: {}'s {rule} is inherited: {r:?}",
                    group.name
                );
            }
        }
        let group = (found.report.groups.iter()).find(|g| g.name.starts_with("XM/"));
        let group = group.expect("the array's group in the parent");
        let crossed = rule_of(group, "no_unrelated_conductors");
        assert!(crossed.inapplicable.is_empty(), "{tag}: {crossed:?}");
        if crossing {
            // The parent's 500 nm wire covers the full height of every
            // plate in C07. Its share is the ratio of their widths.
            let expected = 100.0 * 500.0 / PLATE_W as f64;
            assert_eq!(crossed.crossings.len(), 1);
            let clk = &crossed.crossings[0];
            assert_eq!(clk.drawing, "");
            assert!((clk.percent - expected).abs() < 1e-8, "{clk:?}");
            assert!((crossed.value - expected).abs() < 1e-8, "{crossed:?}");
            assert!(
                !crossed.passed && !crossed.inner,
                "the parent's clk across the array is the parent's shortfall: {crossed:?}"
            );
            assert_eq!(
                owned,
                vec![(group.name.clone(), "no_unrelated_conductors".to_string())],
                "the crossing is the parent's only shortfall"
            );
        } else {
            assert!(
                crossed.passed && crossed.crossings.is_empty(),
                "{crossed:?}"
            );
            assert!(owned.is_empty(), "the parent owns no shortfall: {owned:?}");
        }
        parents.push((tag, found));
    }

    let mib = |run: &MeasuredRun| run.peak_rss_bytes as f64 / (1024.0 * 1024.0);
    let mut lines = vec![format!(
        "matching_report of a parent of no group placing the 1,024-unit MIM array, \
         {HIER_LOGIC} unmatched transistors and {HIER_PAIRS} matched pairs:"
    )];
    for (tag, found) in measured.iter().chain(parents.iter()) {
        lines.push(format!(
            "  {tag}: cpu {:.2} s (wall {:.2} s), peak RSS {:.1} MiB, evidence {} bytes",
            found.run.cpu.as_secs_f64(),
            found.run.wall.as_secs_f64(),
            mib(&found.run),
            found.evidence.len(),
        ));
    }
    // The same wiring of the children's groups as each parent reports it
    // is the child's own measurement's, inherited from its evidence: value
    // and verdict, its shortfall the child's.
    for (tag, found) in &parents {
        for (prefix, own) in [("XM", "mim1024"), ("XA", "pairs")] {
            let report = &child(own).report;
            for original in &report.groups {
                let name = format!("{prefix}/{}", original.name);
                let group = found
                    .report
                    .groups
                    .iter()
                    .find(|g| g.name == name)
                    .unwrap_or_else(|| panic!("missing group {name}"));
                let alone = rule_of(original, "equal_wiring");
                let here = rule_of(group, "equal_wiring");
                assert!(
                    here.value == alone.value
                        && here.passed == alone.passed
                        && here.inner == !alone.passed,
                    "{tag}: {}'s same wiring {here:?} is {own}'s by itself {alone:?}",
                    group.name
                );
            }
        }
    }
    eprintln!("{}", lines.join("\n"));
    // Step 4's gate: with the children's evidence given, the parent reads
    // no child's shapes but those its surroundings reach.
    for (tag, found) in &parents {
        assert!(
            found.run.peak_rss_bytes < PARENT_PEAK_RSS_LIMIT_BYTES,
            "{tag} matching_report peak RSS {} bytes (limit {PARENT_PEAK_RSS_LIMIT_BYTES})",
            found.run.peak_rss_bytes
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
