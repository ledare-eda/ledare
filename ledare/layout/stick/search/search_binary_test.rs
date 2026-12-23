// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `stick_search` run as the designer runs it, its draws a made-up program's
//! (fake_draw.rs), on a diagram of the frontend's check fixtures' block whose
//! swap of `t2` and `t3` the made-up draws find better:
//!
//! - an `--output` that holds the diagram is refused, before anything is
//!   written;
//! - the draws read a copy of the text read at the start, never the
//!   diagram's file, and `--apply` is refused where the file changed since,
//!   keeping the change; else it writes the confirmed proposal;
//! - an earlier search's outputs are replaced whole, a stale proposal
//!   removed, and an `--output` that holds anything else is refused;
//! - `--limits` reaches the freed draws alone, never a strict one, and the
//!   report and the table say the limits that each met; limits that the
//!   lowering wouldn't take are refused before anything is written.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The diagram: three tracks of one net, `t3` written below `t2`.
const DIAGRAM: &str = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, bottom),
                a := column(net(\"vss\")),
                b := column(net(\"vss\")),
                right_end(top, bottom),
            ],
            rows = [
                top := rail(net(\"vss\"), a, b),
                t1 := track(wire(net(\"vss\"), a, b)),
                t2 := track(wire(net(\"vss\"), a, b)),
                t3 := track(wire(net(\"vss\"), a, b)),
                bottom := rail(net(\"vss\"), a, b),
            ],
        ),
    ],
)
";

fn runfile(variable: &str) -> String {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable}"));
    runfiles
        .rlocation(&path)
        .expect("the file")
        .to_string_lossy()
        .into_owned()
}

/// A directory of the test's own, named `name`, empty.
fn directory(name: &str) -> PathBuf {
    let path = Path::new(&std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory");
    path
}

/// The search of `diagram` into `output`, with `extra` flags and `env`.
fn search(diagram: &Path, output: &Path, extra: &[&str], env: &[(&str, &Path)]) -> Output {
    let variant = format!(
        "--variant=fixture:gf180mcuD:{}:{}:{}:{}",
        runfile("PARAMETERS"),
        runfile("CIRCUIT"),
        runfile("IMAGES"),
        runfile("PDK")
    );
    let mut command = Command::new(runfile("SEARCH"));
    command
        .arg("--block=fixture")
        .arg(format!("--diagram={}", diagram.display()))
        .arg(format!("--draw={}", runfile("FAKE_DRAW")))
        .arg(format!("--descriptors={}", runfile("DESCRIPTORS")))
        .arg("--message=ledare.stick_search_test.SearchTestParameters")
        .arg("--pdks=gf180mcuD")
        .arg(format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS")))
        .arg(variant)
        .arg(format!("--output={}", output.display()))
        .arg("--jobs=1")
        .args(extra);
    for (name, value) in env {
        command.env(name, value);
    }
    command.output().expect("stick_search runs")
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn names(directory: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(directory)
        .expect("the directory")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    found.sort();
    found
}

#[test]
fn an_output_that_holds_the_diagram_is_refused_before_anything_is_written() {
    let output = directory("alias");
    let diagram = output.join("proposal.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    let ran = search(&diagram, &output, &[], &[]);
    assert_eq!(ran.status.code(), Some(2), "{}", said(&ran));
    assert!(said(&ran).contains("is within --output"), "{}", said(&ran));
    assert_eq!(std::fs::read_to_string(&diagram).unwrap(), DIAGRAM);
    assert_eq!(names(&output), ["proposal.stk"]);
}

#[test]
fn apply_writes_the_confirmed_proposal_of_the_text_read_or_is_refused() {
    let place = directory("apply");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    let log = place.join("draws.log");
    // Another's edit of the diagram while the proposal is drawn: refused,
    // and the edit kept.
    let output = place.join("changed");
    let ran = search(
        &diagram,
        &output,
        &["--apply"],
        &[("FAKE_DRAW_MUTATE", &diagram), ("FAKE_DRAW_LOG", &log)],
    );
    assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
    assert!(
        said(&ran).contains("changed since the search read it"),
        "{}",
        said(&ran)
    );
    assert_eq!(
        std::fs::read_to_string(&diagram).unwrap(),
        format!("{DIAGRAM}\n")
    );
    // No draw read the diagram's file: a copy of the text read at the start.
    let drawn = std::fs::read_to_string(&log).unwrap();
    assert!(!drawn.is_empty());
    assert!(
        drawn.lines().all(|path| Path::new(path) != diagram),
        "{drawn}"
    );
    // Unchanged, the confirmed proposal is written, and it is the
    // proposal's text.
    std::fs::write(&diagram, DIAGRAM).unwrap();
    let output = place.join("applied");
    let ran = search(&diagram, &output, &["--apply"], &[]);
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let applied = std::fs::read_to_string(&diagram).unwrap();
    assert_ne!(applied, DIAGRAM);
    assert_eq!(
        applied,
        std::fs::read_to_string(output.join("proposal.stk")).unwrap()
    );
    assert!(
        applied.find("t3 :=").unwrap() < applied.find("t2 :=").unwrap(),
        "{applied}"
    );
}

#[test]
fn an_earlier_searchs_outputs_are_replaced_and_others_refused() {
    let place = directory("outputs");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    let output = place.join("out");
    let ran = search(&diagram, &output, &[], &[]);
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    assert_eq!(
        names(&output),
        ["proposal.diff", "proposal.stk", "report.binpb", "table.md"]
    );
    // The proposal's text, searched again into the same output: no
    // proposal, and none of the earlier one's files stay.
    std::fs::copy(output.join("proposal.stk"), &diagram).unwrap();
    let ran = search(&diagram, &output, &[], &[]);
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    assert_eq!(names(&output), ["report.binpb", "table.md"]);
    assert!(said(&ran).contains("No proposal"), "{}", said(&ran));
    // A file that no search writes: refused, and left as it is.
    std::fs::write(output.join("notes.txt"), "mine").unwrap();
    let ran = search(&diagram, &output, &[], &[]);
    assert_eq!(ran.status.code(), Some(2), "{}", said(&ran));
    assert!(said(&ran).contains("holds notes.txt"), "{}", said(&ran));
    assert_eq!(names(&output), ["notes.txt", "report.binpb", "table.md"]);
}

/// What makes a case's output.
type Make = Box<dyn Fn(&Path)>;

#[test]
fn an_output_with_anything_the_search_didnt_write_is_refused_whole() {
    let place = directory("owned");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    // Each beside an earlier search's own file, which a refusal leaves too.
    let cases: Vec<(&str, Make, &str)> = vec![
        (
            "a file in the work directory that it doesn't write",
            Box::new(|out: &Path| {
                std::fs::create_dir_all(out.join(".work")).unwrap();
                std::fs::write(out.join(".work/strict_0.binpb"), "draw").unwrap();
                std::fs::write(out.join(".work/notes.txt"), "mine").unwrap();
            }),
            "holds .work/notes.txt",
        ),
        (
            "a directory under a file's name",
            Box::new(|out: &Path| {
                std::fs::create_dir_all(out.join("report.binpb")).unwrap();
                std::fs::write(out.join("report.binpb/keep.txt"), "mine").unwrap();
            }),
            "holds report.binpb, a directory",
        ),
        (
            "a symbolic link under a file's name, to a file outside",
            Box::new(|out: &Path| {
                let target = out.parent().unwrap().join("outside.txt");
                std::fs::write(&target, "mine").unwrap();
                std::os::unix::fs::symlink(&target, out.join("table.md")).unwrap();
            }),
            "holds table.md, a symbolic link",
        ),
        (
            "a text of a batch with a variant's number, which only a report has",
            Box::new(|out: &Path| {
                std::fs::create_dir_all(out.join(".work")).unwrap();
                std::fs::write(out.join(".work/candidate_0_0.stk"), "mine").unwrap();
            }),
            "holds .work/candidate_0_0.stk",
        ),
    ];
    for (k, (what, make, says)) in cases.iter().enumerate() {
        let output = place.join(format!("out{k}"));
        std::fs::create_dir_all(&output).unwrap();
        std::fs::write(output.join("proposal.stk"), "an earlier proposal").unwrap();
        make(&output);
        let before = tree(&output);
        let ran = search(&diagram, &output, &[], &[]);
        assert_eq!(ran.status.code(), Some(2), "{what}: {}", said(&ran));
        assert!(said(&ran).contains(says), "{what}: {}", said(&ran));
        assert_eq!(tree(&output), before, "{what}: nothing is removed");
        let outside = place.join("outside.txt");
        if outside.exists() {
            assert_eq!(std::fs::read_to_string(&outside).unwrap(), "mine", "{what}");
        }
    }
}

/// Every path under `directory`, with what each holds: a file's text, a
/// link's target, or nothing for a directory; links not followed.
fn tree(directory: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut stack = vec![directory.to_path_buf()];
    while let Some(here) = stack.pop() {
        for entry in std::fs::read_dir(&here).unwrap() {
            let path = entry.unwrap().path();
            let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
            let name = path.strip_prefix(directory).unwrap().display().to_string();
            if kind.is_symlink() {
                found.push((
                    name,
                    format!("-> {}", std::fs::read_link(&path).unwrap().display()),
                ));
            } else if kind.is_dir() {
                found.push((name, String::new()));
                stack.push(path);
            } else {
                found.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

/// A run track above a row and the row's own track: two lists of one
/// channel, which the made-up freed draws reverse.
const CROSSING: &str = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, pair, bottom),
                a := column(net(\"vss\")),
                b := column(net(\"vss\")),
                right_end(top, pair, bottom),
            ],
            rows = [
                top := rail(net(\"vss\"), a, b),
                t1 := track(wire(net(\"vss\"), a, b)),
                pair := row(\"M1 M2\", above = [ta := track(wire(net(\"vss\"), a, b))], sd = \"up\"),
                bottom := rail(net(\"vss\"), a, b),
            ],
        ),
    ],
)
";

#[test]
fn what_a_freed_solve_can_t_express_is_reported_where_it_writes_back_nothing() {
    use buffa::Message;
    use search_report_rust_proto::ledare::stick::search::SearchReport;
    // The freed draws stand `ta`, of the row's `above`, above `t1`, of the
    // run: each list holds one track, so nothing writes back, but the report
    // and the table say what was left behind, 1.0 less 0.8 µm².
    let place = directory("crossing");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, CROSSING).unwrap();
    let output = place.join("out");
    let ta = PathBuf::from("ta");
    let ran = search(
        &diagram,
        &output,
        &["--singles=none"],
        &[("FAKE_DRAW_RAISE", &ta)],
    );
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let report =
        SearchReport::decode_from_slice(&std::fs::read(output.join("report.binpb")).unwrap())
            .unwrap();
    assert!(report.candidates.is_empty(), "{:?}", report.candidates);
    assert!(!report.freed.is_empty());
    for run in &report.freed {
        let parts: Vec<(&str, &str, &str, Option<i64>)> = run
            .inexpressible
            .iter()
            .map(|p| {
                (
                    p.track.as_str(),
                    p.list.as_str(),
                    p.beyond.as_str(),
                    p.area_left,
                )
            })
            .collect();
        assert_eq!(
            parts,
            [("ta", "`pair`'s `above`", "t1", Some(200_000))],
            "{}",
            run.what
        );
    }
    let table = std::fs::read_to_string(output.join("table.md")).unwrap();
    assert!(
        table.contains(
            "`ta` of `pair`'s `above` stood above `t1` on a common layer; what it writes back \
             leaves +0.2 µm² of the freed solve behind"
        ),
        "{table}"
    );
}

/// Each draw's arguments, as the made-up draw logged them, a draw a line.
fn drawn_with(log: &Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(|l| l.split('\t').map(String::from).collect())
        .collect()
}

#[test]
fn limits_reach_the_freed_draws_alone_and_the_report_says_them() {
    use buffa::Message;
    use search_report_rust_proto::ledare::stick::search::SearchReport;
    let place = directory("limits");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    for (given, words) in [
        (
            None,
            "needs raised limits at work=50 (the `decide` pass's solve of the wire length)",
        ),
        (
            Some("1000,10000000,11000.5"),
            "needs limits beyond `--limits` at work=1000 (the `decide` pass's solve of the \
             wire length)",
        ),
    ] {
        let output = place.join(format!("out{}", given.is_some()));
        let log = place.join(format!("args{}.log", given.is_some()));
        let flag = given.map(|l| format!("--limits={l}"));
        let ran = search(
            &diagram,
            &output,
            flag.as_slice()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice(),
            &[("FAKE_DRAW_ARGS", &log)],
        );
        assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
        // Every freed draw is given the limits, and no strict one: the
        // diagram's, the candidates', the rounds' and the proposal's.
        let draws = drawn_with(&log);
        let freed = |d: &Vec<String>| d.iter().any(|a| a.starts_with("--free="));
        let limits: Vec<Option<&str>> = draws
            .iter()
            .map(|d| d.iter().find_map(|a| a.strip_prefix("--limits=")))
            .collect();
        assert!(draws.iter().any(freed), "{draws:?}");
        assert!(draws.iter().any(|d| !freed(d)), "{draws:?}");
        for (draw, limits) in draws.iter().zip(&limits) {
            let expected = if freed(draw) { given } else { None };
            assert_eq!(*limits, expected, "{draw:?}");
        }
        // The report: the freed draws' limits, each freed run's limit met
        // at its value, and each strict draw at the build's.
        let report =
            SearchReport::decode_from_slice(&std::fs::read(output.join("report.binpb")).unwrap())
                .unwrap();
        assert_eq!(
            report
                .freed_limits
                .as_option()
                .map(|l| (l.work, l.conflicts, l.budget)),
            given.map(|_| (1000.0, 10_000_000, 11_000.5))
        );
        assert!(!report.freed.is_empty());
        for run in &report.freed {
            let result = run.result.as_option().unwrap();
            assert_eq!(result.said, words, "{}", run.what);
        }
        for result in report
            .strict
            .iter()
            .chain(report.proposal.as_option().unwrap().results.iter())
        {
            let l = result.limits.as_option().unwrap();
            assert_eq!((l.work, l.conflicts, l.budget), (50.0, 100_000, 200.0));
        }
        let table = std::fs::read_to_string(output.join("table.md")).unwrap();
        let at = match given {
            None => "Drawn at the build's limits; every strict draw at the build's.".to_string(),
            Some(_) => "Drawn at `--limits`, a work limit of 1000 of CP-SAT's units and a \
                        conflict limit of 10000000 a solve, and a budget of 11000.5 units a \
                        metric; every strict draw at the build's."
                .to_string(),
        };
        assert!(table.contains(&at), "{table}");
        assert!(table.contains(words), "{table}");
    }
}

#[test]
fn limits_that_the_lowering_wouldnt_take_are_refused_before_anything_is_written() {
    let place = directory("wrong_limits");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    let output = place.join("out");
    for (given, says) in [
        ("1000,10000000", "not WORK,CONFLICTS,BUDGET, three numbers"),
        ("0,1,1", "its work, 0, is not a positive, finite number"),
        (
            "1,1,inf",
            "its budget, inf, is not a positive, finite number",
        ),
        (
            "1,0,1",
            "its conflicts, 0, are not a whole number from 1 to",
        ),
        (
            "1,-5,1",
            "its conflicts, -5, are not a whole number from 1 to",
        ),
        (
            "1,1.5,1",
            "its conflicts, 1.5, are not a whole number from 1 to",
        ),
    ] {
        let ran = search(&diagram, &output, &[&format!("--limits={given}")], &[]);
        assert_eq!(ran.status.code(), Some(2), "{given}: {}", said(&ran));
        assert!(said(&ran).contains(says), "{given}: {}", said(&ran));
        assert!(!output.exists(), "{given}");
    }
}

/// [`DIAGRAM`] with a statement that stands `t1` above `t3`, which a
/// write-back that moves `t3` above `t1` breaks.
fn held() -> String {
    DIAGRAM.replacen(
        "    ],\n)\n",
        "    ],\n    statements = [\n        top_to_bottom(t1, t3),\n    ],\n)\n",
        1,
    )
}

#[test]
fn a_refused_write_back_leaves_its_edits_to_the_single_edits() {
    use buffa::Message;
    use search_report_rust_proto::ledare::stick::search::{SearchReport, Verdict};
    // The freed draws stand `t3` above `t2` above `t1`, whose write-back,
    // `t3` and `t2` each moved above `t1`, the statement refuses. The
    // single edit that moves `t2` above `t1` is one of its edits, but a
    // refused write-back proposes nothing, so the single edit is still
    // tried, and judged.
    let place = directory("refused_write_back");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, held()).unwrap();
    let output = place.join("out");
    let raise = PathBuf::from("t3,t2");
    let ran = search(&diagram, &output, &[], &[("FAKE_DRAW_RAISE", &raise)]);
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let report =
        SearchReport::decode_from_slice(&std::fs::read(output.join("report.binpb")).unwrap())
            .unwrap();
    let written_back = report
        .candidates
        .iter()
        .find(|c| c.sources != ["a single edit"])
        .unwrap_or_else(|| panic!("{:?}", report.candidates));
    assert_eq!(
        written_back.edits,
        ["move t3 --above=t1", "move t2 --above=t1"]
    );
    assert_eq!(
        written_back.verdict.as_known(),
        Some(Verdict::EDITS_REFUSED)
    );
    let single = report
        .candidates
        .iter()
        .find(|c| c.sources == ["a single edit"] && c.edits == ["move t2 --above=t1"])
        .unwrap_or_else(|| panic!("{:?}", report.candidates));
    assert_eq!(single.verdict.as_known(), Some(Verdict::NO_GAIN));
}

#[test]
fn limits_that_the_lowering_takes_are_taken_and_handed_on_as_numbers() {
    // `lower` takes `+5` conflicts and `+0.5` units, as Rust reads them;
    // so does the search, which hands the draws each number as it reads
    // back.
    let place = directory("signed_limits");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    let output = place.join("out");
    let log = place.join("args.log");
    let ran = search(
        &diagram,
        &output,
        &["--limits=1e3,+5,+0.5"],
        &[("FAKE_DRAW_ARGS", &log)],
    );
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let given: Vec<String> = drawn_with(&log)
        .into_iter()
        .flatten()
        .filter(|a| a.starts_with("--limits="))
        .collect();
    assert!(!given.is_empty());
    assert!(
        given.iter().all(|a| a == "--limits=1000,5,0.5"),
        "{given:?}"
    );
}

#[test]
fn nothing_under_the_output_is_written_through_a_link() {
    // Links to a file outside, made while the candidates are drawn under
    // names that the search writes later: the outputs', their staged names
    // in the work directory and the proposal's text there. The search
    // replaces each, and the file keeps its text.
    let place = directory("planted");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    let target = place.join("outside.txt");
    std::fs::write(&target, "mine").unwrap();
    let output = place.join("out");
    let ran = search(&diagram, &output, &[], &[("FAKE_DRAW_PLANT", &target)]);
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "mine");
    assert_eq!(std::fs::read_to_string(&diagram).unwrap(), DIAGRAM);
    for name in ["proposal.stk", "proposal.diff", "report.binpb", "table.md"] {
        let kind = std::fs::symlink_metadata(output.join(name))
            .unwrap()
            .file_type();
        assert!(kind.is_file(), "{name}: {kind:?}");
    }
    assert_eq!(
        names(&output),
        ["proposal.diff", "proposal.stk", "report.binpb", "table.md"]
    );
}

#[test]
fn workers_reach_freed_draws_alone_and_auto_widen_every_track() {
    use buffa::Message;
    use search_report_rust_proto::ledare::stick::search::SearchReport;
    let place = directory("workers");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();

    // Helper: search with custom --jobs (overriding search()'s --jobs=1 via
    // last-flag-wins in stick_search's flags map), plus overlap log to verify
    // active worker slots stay within --jobs.
    let run_case = |name: &str, extra: &[&str]| {
        let output = place.join(name);
        let log = place.join(format!("{name}.log"));
        let overlap = place.join(format!("{name}.overlap"));
        let ran = search(
            &diagram,
            &output,
            extra,
            &[("FAKE_DRAW_ARGS", &log), ("FAKE_DRAW_OVERLAP", &overlap)],
        );
        assert_eq!(ran.status.code(), Some(0), "{name}: {}", said(&ran));
        let report =
            SearchReport::decode_from_slice(&std::fs::read(output.join("report.binpb")).unwrap())
                .unwrap();
        let table = std::fs::read_to_string(output.join("table.md")).unwrap();
        let mut active: i32 = 0;
        let mut peak: i32 = 0;
        for line in std::fs::read_to_string(&overlap).unwrap().lines() {
            let delta: i32 = line.parse().unwrap();
            active += delta;
            assert!(active >= 0, "{name}: negative active workers");
            peak = peak.max(active);
        }
        assert_eq!(active, 0, "{name}: leaked worker slots");
        (drawn_with(&log), report, table, peak)
    };

    // 1. Default with --jobs=4: every-track (`*`) frees auto-use 4 workers;
    //    channel frees and all strict draws stay on 1 (no --workers flag), and
    //    active worker slots never exceed 4.
    let (draws, report, table, peak) = run_case("auto4", &["--jobs=4"]);
    assert!(peak <= 4, "peak active workers {peak} exceeded --jobs=4");
    assert_eq!(report.freed_workers, None);
    assert!(
        table.contains("Drawn at the build's limits, with 4 workers on every-track solves;"),
        "{table}"
    );
    let mut saw_star = false;
    let mut saw_channel = false;
    let mut saw_strict = false;
    for draw in &draws {
        let free = draw.iter().find_map(|a| a.strip_prefix("--free="));
        let workers = draw.iter().find_map(|a| a.strip_prefix("--workers="));
        match free {
            Some("*") => {
                saw_star = true;
                assert_eq!(workers, Some("4"), "{draw:?}");
            }
            Some(_) => {
                saw_channel = true;
                assert_eq!(workers, None, "{draw:?}");
            }
            None => {
                saw_strict = true;
                assert_eq!(workers, None, "{draw:?}");
            }
        }
    }
    assert!(saw_star && saw_channel && saw_strict, "{draws:?}");

    // 2. Explicit --workers=1 with --jobs=4 disables auto-widening.
    let (draws, report, table, peak) = run_case("explicit1", &["--jobs=4", "--workers=1"]);
    assert!(peak <= 4, "peak active workers {peak} exceeded --jobs=4");
    assert_eq!(report.freed_workers, Some(1));
    assert!(
        table.contains("Drawn at the build's limits; every strict draw at the build's."),
        "{table}"
    );
    assert!(
        draws
            .iter()
            .all(|d| !d.iter().any(|a| a.starts_with("--workers="))),
        "{draws:?}"
    );

    // 3. Explicit --workers=2 with --jobs=4 gives all freed draws 2 workers
    //    and strict draws none, keeping combined active workers <= 4.
    let (draws, report, table, peak) = run_case("explicit2", &["--jobs=4", "--workers=2"]);
    assert!(peak <= 4, "peak active workers {peak} exceeded --jobs=4");
    assert_eq!(report.freed_workers, Some(2));
    assert!(
        table.contains("Drawn at the build's limits, with `--workers=2`;"),
        "{table}"
    );
    for draw in &draws {
        let freed = draw.iter().any(|a| a.starts_with("--free="));
        let workers = draw.iter().find_map(|a| a.strip_prefix("--workers="));
        assert_eq!(workers, freed.then_some("2"), "{draw:?}");
    }
    for run in &report.freed {
        let l = run.result.as_option().unwrap().limits.as_option().unwrap();
        assert_eq!(l.workers, 2, "{}", run.what);
    }
    for result in &report.strict {
        let l = result.limits.as_option().unwrap();
        assert_eq!(l.workers, 0);
    }
}

#[test]
fn workers_that_the_lowering_wouldnt_take_are_refused_before_anything_is_written() {
    let place = directory("wrong_workers");
    let diagram = place.join("fixture.stk");
    std::fs::write(&diagram, DIAGRAM).unwrap();
    let output = place.join("out");
    for given in ["0", "-1", "1.5", "four", "2147483648"] {
        let ran = search(&diagram, &output, &[&format!("--workers={given}")], &[]);
        assert_eq!(ran.status.code(), Some(2), "{given}: {}", said(&ran));
        assert!(
            said(&ran).contains(&format!("--workers={given}: not a whole number from 1 to")),
            "{given}: {}",
            said(&ran)
        );
        assert!(!output.exists(), "{given}");
    }
    // --workers exceeding --jobs and --jobs=0 are refused before writing.
    let ran = search(&diagram, &output, &["--jobs=2", "--workers=3"], &[]);
    assert_eq!(ran.status.code(), Some(2), "{}", said(&ran));
    assert!(
        said(&ran).contains("--workers=3 exceeds --jobs=2"),
        "{}",
        said(&ran)
    );
    assert!(!output.exists());

    let ran = search(&diagram, &output, &["--jobs=0"], &[]);
    assert_eq!(ran.status.code(), Some(2), "{}", said(&ran));
    assert!(
        said(&ran).contains("--jobs=0: not a positive count"),
        "{}",
        said(&ran)
    );
    assert!(!output.exists());
}
