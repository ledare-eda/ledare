//! A made-up draw program for the search's own tests (search_binary_test.rs),
//! which the search runs as it runs ic/framework_tests' `stick_draw_report`:
//! it takes the same flags and writes a draw report in binary, without
//! drawing anything.
//!
//! Each track labelled `t1`, `t2`, ... and written as `tN := track(wire(...`
//! stands at a height by its place in the text, top to bottom, its one wire
//! at x 0 to 10 on m2. A strict draw passes, with an area of 1,000,000 nm²,
//! or 900,000 where `t3` is written above `t2`; a freed draw fails, so that
//! the single edits alone propose.
//!
//! The environment steers it: `FAKE_DRAW_LOG` names a file that each draw
//! appends its diagram's path to; `FAKE_DRAW_MUTATE` names a file that the
//! draw of a proposal (its output named `proposal_*`) appends a line to, as
//! another's edit of the diagram during the search; and with
//! `FAKE_DRAW_RAISE=<label>`, a freed draw passes, at 800,000 nm², with that
//! track's wire on top, above every other.

use std::collections::BTreeMap;
use std::io::Write as _;

use buffa::{Message, MessageField};
use draw_report_rust_proto::ledare::stick::search::{
    Cell, DrawReport, FrameReport, Outcome, TrackReport, WireReport,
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
        let end = start + text[start..].find(')').expect("the wire's end") + 1;
        tracks.push((label, start as u32, end as u32));
        from = end;
    }
    let place = |label: &str| tracks.iter().position(|(l, ..)| l == label);
    let better = matches!((place("t3"), place("t2")), (Some(a), Some(b)) if a < b);
    let freed = flags.contains_key("--free");
    let raise = std::env::var("FAKE_DRAW_RAISE").ok().filter(|_| freed);
    let passed = !freed || raise.is_some();
    let area = match (freed, better) {
        (true, _) => 800_000,
        (false, true) => 900_000,
        (false, false) => 1_000_000,
    };
    let report = DrawReport {
        outcome: MessageField::some(Outcome {
            passed,
            ..Default::default()
        }),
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
                        y: if raise.as_deref() == Some(label.as_str()) {
                            2000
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
}
