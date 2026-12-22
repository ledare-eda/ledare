// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A made-up draw program for the search's own tests (search_binary_test.rs),
//! which the search runs as it runs framework_tests' `stick_draw_report`:
//! it takes the same flags and writes a draw report in binary, without
//! drawing anything.
//!
//! Each track labelled `t1`, `t2`, ... and written as `tN := track(wire(...`
//! stands at a height by its place in the text, top to bottom, its one wire
//! at x 0 to 10 on m2. A strict draw passes, with an area of 1,000,000 nm²,
//! or 900,000 where `t3` is written above `t2`; a freed draw fails in the
//! lowering at a solve's work limit, as the lowering's record of it says,
//! so that the single edits alone propose.
//! Every report names the limits that it was given (`--limits`), or the
//! build's, 50, 100,000 and 200, as the lowering's result names them.
//!
//! The environment steers it: `FAKE_DRAW_LOG` names a file that each draw
//! appends its diagram's path to; `FAKE_DRAW_ARGS` one that each appends
//! its arguments to, a line each, tab-separated; `FAKE_DRAW_MUTATE` names a
//! file that the
//! draw of a proposal (its output named `proposal_*`) appends a line to, as
//! another's edit of the diagram during the search; `FAKE_DRAW_PLANT`
//! names a file that the draw of a candidate links names that the search
//! writes later to, as another's links made during the search: each
//! output's in `--output`, each output's staged name in its work directory
//! (`output_<i>.staged`), and the proposal's text there (`proposal_0.stk`);
//! and with
//! `FAKE_DRAW_RAISE=<label>,...`, a freed draw passes, at 800,000 nm², with
//! those tracks' wires on top, above every other, in the order given.

use std::collections::BTreeMap;
use std::io::Write as _;

use buffa::{Message, MessageField};
use draw_report_rust_proto::ledare::stick::search::{
    Cell, DrawReport, FailureKind, FrameReport, Freed, LimitMet, Limits, Outcome, Stage,
    TrackReport, WireReport, limit_met::Limit,
};

fn main() {
    let flags: BTreeMap<String, String> = std::env::args()
        .skip(1)
        .filter_map(|a| {
            a.split_once('=')
                .map(|(f, v)| (f.to_string(), v.to_string()))
        })
        .collect();
    let diagram = &flags["--diagram"];
    let output = std::path::Path::new(&flags["--output"]);
    let text = std::fs::read_to_string(diagram).expect("the diagram");
    if let Ok(log) = std::env::var("FAKE_DRAW_ARGS") {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .expect("the arguments' log");
        let given: Vec<String> = std::env::args().skip(1).collect();
        let line = format!("{}\n", given.join("\t"));
        file.write_all(line.as_bytes()).expect("a line");
    }
    // Optional concurrency probe: record +<workers> on entry, pause briefly so
    // concurrent draws overlap, and record -<workers> on exit (short single
    // O_APPEND write_all calls are atomic on POSIX).
    let active_workers = flags
        .get("--workers")
        .map(|w| w.parse::<i32>().expect("a worker count"))
        .unwrap_or(1);
    let overlap_log = std::env::var("FAKE_DRAW_OVERLAP").ok();
    if let Some(log) = &overlap_log {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .expect("the overlap log");
        file.write_all(format!("+{active_workers}\n").as_bytes())
            .expect("entry");
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    if let Ok(log) = std::env::var("FAKE_DRAW_LOG") {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .expect("the log");
        writeln!(file, "{diagram}").expect("a line");
    }
    let proposal = output
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("proposal_"));
    let candidate = output
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("candidate_"));
    if candidate && let Ok(target) = std::env::var("FAKE_DRAW_PLANT") {
        // The draw's report is in the search's work directory, in its
        // output. Each name once, by the first candidate's draw.
        let work = output.parent().expect("the work directory");
        let searched = work.parent().expect("the output");
        let names = ["proposal.stk", "proposal.diff", "report.binpb", "table.md"]
            .map(|n| searched.join(n))
            .into_iter()
            .chain((0..5).map(|i| work.join(format!("output_{i}.staged"))))
            .chain([work.join("proposal_0.stk")]);
        for name in names {
            match std::os::unix::fs::symlink(&target, &name) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                found => found.expect("a link"),
            }
        }
    }
    if proposal && let Ok(path) = std::env::var("FAKE_DRAW_MUTATE") {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .expect("the diagram to change");
        writeln!(file).expect("a line");
    }
    // Each track and its wire's range, in the order of the text.
    let mut tracks = Vec::new();
    let marker = " := track(wire(";
    let mut from = 0;
    while let Some(at) = text[from..].find(marker) {
        let at = from + at;
        let label_start = text[..at]
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |i| i + 1);
        let label = text[label_start..at].to_string();
        let start = at + marker.len() - "wire(".len();
        let mut depth = 0;
        let end = start
            + text[start..]
                .find(|c: char| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    c == ')' && depth == 0
                })
                .expect("the wire's end")
            + 1;
        tracks.push((label, start as u32, end as u32));
        from = end;
    }
    let place = |label: &str| tracks.iter().position(|(l, ..)| l == label);
    let better = matches!((place("t3"), place("t2")), (Some(a), Some(b)) if a < b);
    let freed = flags.contains_key("--free");
    let raise: Option<Vec<String>> = std::env::var("FAKE_DRAW_RAISE")
        .ok()
        .filter(|_| freed)
        .map(|r| r.split(',').map(String::from).collect());
    let passed = !freed || raise.is_some();
    let area = match (freed, better) {
        (true, _) => 800_000,
        (false, true) => 900_000,
        (false, false) => 1_000_000,
    };
    let workers = flags
        .get("--workers")
        .map(|w| w.parse::<i32>().expect("a worker count"))
        .filter(|&w| w > 1)
        .unwrap_or(0);
    let limits = match flags.get("--limits") {
        Some(given) => {
            let parts: Vec<&str> = given.split(',').collect();
            Limits {
                work: parts[0].parse().expect("a work limit"),
                conflicts: parts[1].parse().expect("a conflict limit"),
                budget: parts[2].parse().expect("a budget"),
                workers,
                ..Default::default()
            }
        }
        None => Limits {
            work: 50.0,
            conflicts: 100_000,
            budget: 200.0,
            workers,
            ..Default::default()
        },
    };
    let report = DrawReport {
        outcome: MessageField::some(if passed {
            Outcome {
                passed,
                ..Default::default()
            }
        } else {
            Outcome {
                stage: Stage::LOWERING.into(),
                kind: FailureKind::WORK_LIMIT.into(),
                limit_met: MessageField::some(LimitMet {
                    lowering_pass: "decide".into(),
                    what: "the wire length".into(),
                    limit: Some(Limit::Work(limits.work)),
                    ..Default::default()
                }),
                ..Default::default()
            }
        }),
        limits: MessageField::some(limits),
        // What it freed, as the draw program records it.
        freed: match flags.get("--free").map(String::as_str) {
            None => MessageField::none(),
            Some("*") => MessageField::some(Freed {
                all: true,
                ..Default::default()
            }),
            Some(tracks) => MessageField::some(Freed {
                tracks: tracks.split(',').map(String::from).collect(),
                ..Default::default()
            }),
        },
        cell: MessageField::some(Cell {
            width: 1000,
            height: area / 1000,
            area,
            ..Default::default()
        }),
        frames: vec![FrameReport {
            tracks: tracks
                .iter()
                .enumerate()
                .map(|(i, (label, start, end))| TrackReport {
                    label: label.clone(),
                    wires: vec![WireReport {
                        start: *start,
                        end: *end,
                        y: if let Some(k) = raise
                            .as_ref()
                            .and_then(|r| r.iter().position(|l| l == label))
                        {
                            2000 - 100 * k as i64
                        } else {
                            1000 - 100 * i as i64
                        },
                        x_low: 0,
                        x_high: 10,
                        layer: "m2".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    std::fs::write(output, report.encode_to_vec()).expect("the report");
    if let Some(log) = &overlap_log {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .expect("the overlap log");
        file.write_all(format!("-{active_workers}\n").as_bytes())
            .expect("exit");
    }
}
