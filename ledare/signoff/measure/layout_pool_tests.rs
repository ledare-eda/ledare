// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! layout_pool.rs's tests: a planner's command line and its refusals, and
//! a pool's identity of its inputs.

use signoff_measure::identity::pool_identity::Kind;

use super::{Flags, Planning};
use crate::pools_testing::given;

fn argv(given: &[&str]) -> Vec<String> {
    given.iter().map(|a| a.to_string()).collect()
}

/// A planner's command line, as simulation.bzl writes it, and what it
/// refuses in argparse's words: a flag it doesn't take, one given twice,
/// one that it needs missing, and a number that isn't one.
#[test]
fn a_planners_command_line() {
    let base = [
        "--block=//t:mirror",
        "--pdk=gf180mcuD",
        "--descriptor=d.binpb",
        "--circuit=c.binpb",
        "--parameters-file=p.binpb",
        "--answers=a.binpb",
        "--simulation-plan-out=plan.binpb",
        "--simulation-requests-out=requests",
    ];
    let run = Planning::parse(&argv(&base), "answers", 2).expect("the run");
    assert_eq!(run.stages, 2);
    assert!(!run.last);
    assert_eq!(run.paths.spec, None);
    assert_eq!(run.paths.max_conditions, None);
    let mut more = base.to_vec();
    more.extend([
        "--spec-file=s.binpb",
        "--requirements-file=r.binpb",
        "--simulation-stages=3",
        "--simulation-previous=stage_0.binpb",
        "--simulation-results=results_0",
        "--simulation-results=results_1",
        "--simulation-mismatch-results=mismatch_0",
        "--stress-coefficients=one.binpb",
        "--stress-coefficients=two.binpb",
        "--max-conditions=2",
        "--simulation-final",
    ]);
    let run = Planning::parse(&argv(&more), "answers", 2).expect("the run");
    assert_eq!(run.stages, 3);
    assert!(run.last);
    let paths =
        |given: &[&str]| -> Vec<std::path::PathBuf> { given.iter().map(Into::into).collect() };
    assert_eq!(run.results, paths(&["results_0", "results_1"]));
    assert_eq!(run.mismatch_results, paths(&["mismatch_0"]));
    assert_eq!(run.paths.stress, paths(&["one.binpb", "two.binpb"]));
    assert_eq!(run.paths.max_conditions, Some(2));
    assert_eq!(run.paths.requirements, Some("r.binpb".into()));
    let refused = |extra: &[&str], answers: &str| {
        let mut given = base.to_vec();
        given.extend(extra);
        Planning::parse(&argv(&given), answers, 2).err()
    };
    assert_eq!(
        refused(&["--generator=m:f"], "answers"),
        Some("unrecognized arguments: --generator=m:f".to_string())
    );
    assert_eq!(
        refused(&["stray"], "answers"),
        Some("unrecognized arguments: stray".to_string())
    );
    // `--input-paths`, which simulation.bzl's `_pool` gave every planner
    // until step 8 of proposals/done/measurement_api.md, as any other.
    assert_eq!(
        refused(&["--input-paths"], "answers"),
        Some("unrecognized arguments: --input-paths".to_string())
    );
    assert_eq!(
        refused(&["--block=//t:other"], "answers"),
        Some("argument --block: given more than once".to_string())
    );
    assert_eq!(
        refused(&[], "pool-answers"),
        Some("unrecognized arguments: --answers=a.binpb".to_string())
    );
    assert_eq!(
        refused(&["--max-conditions=two"], "answers"),
        Some("argument --max-conditions: invalid int value: 'two'".to_string())
    );
    let without: Vec<&str> = base
        .iter()
        .copied()
        .filter(|a| !a.starts_with("--circuit"))
        .collect();
    assert_eq!(
        Planning::parse(&argv(&without), "answers", 2).err(),
        Some("the following arguments are required: --circuit".to_string())
    );
    assert_eq!(
        Flags::parse(&argv(&["--x"]), &[], &["x"]).map(|f| f.given("x")),
        Ok(true)
    );
}

/// A pool's identity binds its every input: the pool's kind, its circuit
/// and its answers among them.
#[test]
fn a_pools_identity_of_its_inputs() {
    let mirror = given(None);
    let electromigration = mirror.identity(Kind::ELECTROMIGRATION);
    assert_eq!(electromigration.len(), 64);
    assert_eq!(mirror.identity(Kind::ELECTROMIGRATION), electromigration);
    assert_ne!(mirror.identity(Kind::CHANNELS), electromigration);
    let mut other = given(None);
    other.answers_bytes.push(0);
    assert_ne!(other.identity(Kind::ELECTROMIGRATION), electromigration);
    let mut other = given(None);
    other.circuit_bytes.push(0);
    assert_ne!(other.identity(Kind::ELECTROMIGRATION), electromigration);
    let mut other = given(None);
    other.block = "//t:other".to_string();
    assert_ne!(other.identity(Kind::ELECTROMIGRATION), electromigration);
    // `--max-conditions` isn't of the identity: a plan of other conditions
    // fails its entries' coverage.
    assert_eq!(
        given(Some(1)).identity(Kind::ELECTROMIGRATION),
        electromigration
    );
}
