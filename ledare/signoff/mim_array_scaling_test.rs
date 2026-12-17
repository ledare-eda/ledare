// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reproducible synthetic 1,024-unit GF180MCU MIM array scaling test verifying
//! emitted mesh cell counts (`top` net `< 250,000`, full cell `< 500,000`),
//! production `electromigration_report` peak RSS (`< 1 GiB`), and production
//! `matching_report` peak RSS (`< 1 GiB`).

use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use buffa::{DecodeOptions, Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Pin as CellPin, Rect as CellRect, Shape as CellShape,
    cell::Body as CellBody,
};
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Module, Netlist, Package, PdkCapacitor, Port, device, intent,
    match_group, module, port,
};
use electromigration_report_rust_proto::ledare::ElectromigrationReport;
use matching_report_rust_proto::ledare::MatchingReport;
use readings_rust_proto::ledare::{
    PoolReadings,
    pool_readings::{
        Activity, Condition, Cycled, CycledDevice, CycledTerminal, Declared, Reading, Use,
        reading::Measured,
    },
};

const COLS: i64 = 16;
const ROWS: i64 = 64;
const PITCH: i64 = 12_000;
const PLATE_W: i64 = 10_075;
const PLATE_H: i64 = 10_390;
const TOP_CELL_LIMIT: usize = 250_000;
const TOTAL_CELL_LIMIT: usize = 500_000;
const PEAK_RSS_LIMIT_BYTES: u64 = 1 << 30; // 1 GiB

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

fn cell_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> CellRect {
    CellRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn cell_shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> CellShape {
    CellShape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: cell_rect(x0, y0, x1, y1).into(),
        ..Default::default()
    }
}

fn cell_pin(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> CellPin {
    CellPin {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: cell_rect(x0, y0, x1, y1).into(),
        ..Default::default()
    }
}

/// Builds the 16 × 64 (1,024-unit) GF180MCU MIM array layout (`Library`),
/// matching circuit (`Package` with 16 `m = 64` `cap_mim_2f0fF` devices and a
/// matched group requiring `EQUAL_WIRING`), and switching `PoolReadings`.
fn build_mim_array_fixture() -> (Library, Package, PoolReadings) {
    let mut shapes = Vec::with_capacity(170_000);
    let mut pins = Vec::with_capacity(17);

    // Shared `top` net: 64 horizontal `m5` row bars + `10,000 nm` left spine
    // and `10,000 × 10,000 nm` pin.
    let array_right = (COLS - 1) * PITCH + PLATE_W; // 190,075
    let array_top = (ROWS - 1) * PITCH + PLATE_H; // 766,390
    for row in 0..ROWS {
        let y0 = row * PITCH;
        shapes.push(cell_shape("m5", "top", 0, y0, array_right, y0 + PLATE_H));
    }
    shapes.push(cell_shape("m5", "top", -10_000, 0, 0, array_top));
    pins.push(cell_pin("m5", "top", -10_000, 0, 0, 10_000));

    // 16 bottom-plate column nets (`col0..col15`) on `m4` + `m3`, and 1,024
    // `capm` top plates with 156 `capm_via` cuts each.
    let mut col_names = Vec::with_capacity(COLS as usize);
    for col in 0..COLS {
        let col_net = format!("col{col}");
        let x0 = col * PITCH;
        // Vertical `m3` bus (`2,400 × 767,590 nm`) + `2,400 × 2,400 nm` pin.
        shapes.push(cell_shape(
            "m3",
            &col_net,
            x0 + 3_838,
            -1_200,
            x0 + 6_238,
            array_top,
        ));
        pins.push(cell_pin(
            "m3",
            &col_net,
            x0 + 3_838,
            -1_200,
            x0 + 6_238,
            1_200,
        ));

        for row in 0..ROWS {
            let y0 = row * PITCH;
            // Top plate (`capm`), marker (`cap_mk`), and bottom plate (`m4`).
            shapes.push(cell_shape(
                "capm",
                "top",
                x0,
                y0,
                x0 + PLATE_W,
                y0 + PLATE_H,
            ));
            shapes.push(cell_shape("cap_mk", "", x0, y0, x0 + PLATE_W, y0 + PLATE_H));
            shapes.push(cell_shape(
                "m4",
                &col_net,
                x0,
                y0,
                x0 + PLATE_W,
                y0 + PLATE_H,
            ));
            // `1,000 × 1,200 nm` escape tab on the bottom edge of the `m4` plate.
            shapes.push(cell_shape(
                "m4",
                &col_net,
                x0 + 4_538,
                y0 - 1_200,
                x0 + 5_538,
                y0,
            ));
            // Centered `2 × 2` `via3` array (`260 nm` size, `260 nm` space).
            for vx in 0..2i64 {
                for vy in 0..2i64 {
                    let cx0 = x0 + 4_648 + vx * 520;
                    let cy0 = y0 - 990 + vy * 520;
                    shapes.push(cell_shape("via3", &col_net, cx0, cy0, cx0 + 260, cy0 + 260));
                }
            }
            // Centered `12 × 13` `capm_via` array (`260 nm` size, `500 nm` space).
            for vx in 0..12i64 {
                for vy in 0..13i64 {
                    let cx0 = x0 + 728 + vx * 760;
                    let cy0 = y0 + 505 + vy * 760;
                    shapes.push(cell_shape(
                        "capm_via",
                        "top",
                        cx0,
                        cy0,
                        cx0 + 260,
                        cy0 + 260,
                    ));
                }
            }
        }
        col_names.push(col_net);
    }

    let library = Library {
        top: "mim1024".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "mim1024".to_string(),
            body: Some(CellBody::Geometry(Box::new(Geometry {
                shapes,
                pins,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut nets: Vec<String> = col_names.clone();
    nets.push("top".to_string());
    nets.sort();
    let ports: Vec<Port> = nets
        .iter()
        .map(|name| Port {
            name: name.clone(),
            direction: port::Direction::INOUT.into(),
            role: port::Role::SIGNAL.into(),
            ..Default::default()
        })
        .collect();
    let mut devices: Vec<Device> = (0..COLS as usize)
        .map(|col| Device {
            name: format!("C{col:02}"),
            kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: "top".to_string(),
                b: col_names[col].clone(),
                cell: "cap_mim_2f0fF".to_string(),
                device_class: "mim".to_string(),
                width_nm: PLATE_W,
                length_nm: PLATE_H,
                multiplier: ROWS as i32,
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    let members: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
    let package = Package {
        top: "mim1024".to_string(),
        modules: vec![Module {
            name: "mim1024".to_string(),
            kind: module::Kind::MANUFACTURABLE.into(),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets,
                devices,
                intents: vec![Intent {
                    kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                        members,
                        geometry: vec![
                            match_group::Geometry::UNIT_DEVICES.into(),
                            match_group::Geometry::PROXIMITY.into(),
                            match_group::Geometry::EQUAL_WIRING.into(),
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // 32-point switching activity period with balanced capacitor charging and
    // discharging current across all 16 column banks (1,024 units total).
    let steps = 32usize;
    let times: Vec<f64> = (0..=steps).map(|i| i as f64 * 1e-9).collect();
    let cycled_devices: Vec<CycledDevice> = (0..COLS as usize)
        .map(|col| {
            let angle_offset = (col as f64) * std::f64::consts::TAU / (COLS as f64);
            let amp = 2.0e-4; // 0.2 mA peak per 64-unit column bank
            let a_vals: Vec<f64> = (0..=steps)
                .map(|i| {
                    let theta = (i as f64) * std::f64::consts::TAU / (steps as f64);
                    amp * (theta + angle_offset).sin()
                })
                .collect();
            let b_vals: Vec<f64> = a_vals.iter().map(|v| -*v).collect();
            CycledDevice {
                name: format!("C{col:02}"),
                terminals: vec![
                    CycledTerminal {
                        name: "a".to_string(),
                        values: a_vals,
                        ..Default::default()
                    },
                    CycledTerminal {
                        name: "b".to_string(),
                        values: b_vals,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }
        })
        .collect();
    let cond_desc = "typical, passives typical, 125 °C, vdd 3.3 V".to_string();
    let readings = PoolReadings {
        kind: "electromigration".to_string(),
        spec: true,
        declared: MessageField::some(Declared {
            activities: vec![Activity {
                name: "switching".to_string(),
                ..Default::default()
            }],
            no_operating_point: Some("capacitive array has no DC path".to_string()),
            ..Default::default()
        }),
        r#use: MessageField::some(Use {
            temperature_c: 125.0,
            conditions: vec![Condition {
                corner: "typical".to_string(),
                passive_corner: "typical".to_string(),
                temperature_c: 125.0,
                supply_scale: 1.0,
                supply_class: "core".to_string(),
                vdd: 3.3,
                described: cond_desc.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        read: true,
        currents: vec![Reading {
            state: "switching".to_string(),
            condition: cond_desc,
            measured: Some(Measured::Cycled(Box::new(Cycled {
                times,
                devices: cycled_devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    (library, package, readings)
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
/// benchmark, and their fingers per member, and the unmatched transistors
/// around them, as a converter's logic stands beside its array; the groups
/// and the transistors each times `MATCHING_BENCHMARK_SCALE`, 1 unless the
/// run sets it (`--test_env`).
const BENCH_GROUPS: i64 = 32;
const BENCH_FINGERS: i64 = 8;
const BENCH_LOGIC: i64 = 8_000;

fn bench_scale() -> i64 {
    std::env::var("MATCHING_BENCHMARK_SCALE").map_or(1, |n| n.parse().expect("a whole number"))
}

/// One n-channel finger at (x, y): its source, channel and drain diffusion
/// side by side along x, its gate's poly across them, and a contact on its
/// source and on its drain.
fn bench_finger(shapes: &mut Vec<CellShape>, x: i64, y: i64, s: &str, g: &str, d: &str) {
    shapes.push(cell_shape("diff", s, x, y, x + 500, y + 1000));
    shapes.push(cell_shape("diff", "", x + 500, y, x + 780, y + 1000));
    shapes.push(cell_shape("diff", d, x + 780, y, x + 1280, y + 1000));
    shapes.push(cell_shape("poly", g, x + 500, y - 300, x + 780, y + 1300));
    shapes.push(cell_shape("contact", s, x + 140, y + 390, x + 360, y + 610));
    shapes.push(cell_shape(
        "contact",
        d,
        x + 920,
        y + 390,
        x + 1140,
        y + 610,
    ));
}

fn bench_mosfet(name: &str, s: &str, g: &str, d: &str, fingers: i32) -> Device {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 280,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn bench_group(members: Vec<String>, geometry: &[match_group::Geometry]) -> Intent {
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members,
            geometry: geometry.iter().map(|&g| g.into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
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
