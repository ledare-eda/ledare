// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `passive_corner_reports`, of the tests that hold each check
//! that reads the electromigration check's pool to treat the conditions
//! that differ only in their passive corner alike, on which a pool relies
//! where it stores one entry for them and gives each of them that entry's
//! readings (signoff/measure/layout_pool.rs's `pooled`): its selection of
//! conditions, its limits and its verdict the same at each.
//!
//! Of a fixture of the check, its program, the check's action's, is run on
//! the fixture's readings at one condition, its use's first, the use and
//! the readings at that condition alone, relabelled to each passive corner
//! in turn, the same values at each (`at_each_passive_corner`); each report,
//! decoded and written out by its `Debug`, names the condition in one
//! placeholder, its words as a reading names it and as the use's conditions
//! are described. The reports are then the same where the check's
//! selection, its limits and its verdict at a condition don't depend on its
//! passive corner (`alike`): a check that left out a passive corner's
//! conditions, held them to other limits or judged them otherwise would
//! write another report there.

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use buffa::{Message, MessageField};
use channel_readings_rust_proto::ledare::HotCarriersReadings;
use readings_rust_proto::ledare::PoolReadings;
use readings_rust_proto::ledare::pool_readings::{Condition, Reading};
use signoff_readings::{describe, described, holding};

/// Every passive corner of a use, the typical one first
/// (spec_fixtures::conditions' `ALL_PASSIVE_CORNERS`).
pub const PASSIVE_CORNERS: [&str; 5] = ["tt", "ll", "hh", "hl", "lh"];

/// The placeholder of the condition in a report's words.
pub const AT: &str = "<the condition>";

/// A check's program and a fixture of it: the program's path; its command
/// line beside its readings and its report (`report` and each
/// `--<flag>=<value>`, as its action gives them); the fixture's readings,
/// as its generator wrote them, the hot carrier check's of its own message
/// (`hot`); the check's key, the kind of readings that its program reads
/// (readings.proto's `PoolReadings.kind`), which the readings that it is
/// given state, as the readings action writes each check's file and
/// fixture_files.py's `invocation` gives a fixture's, which may serve more
/// than one check; and a directory of the test's own to write in.
pub struct Check {
    pub program: PathBuf,
    pub arguments: Vec<String>,
    pub readings: PathBuf,
    pub hot: bool,
    pub kind: String,
    pub scratch: PathBuf,
}

/// Each reading of `readings`, a repeated field of a file's, that is at the
/// condition `at`, given its values where it shares an earlier one's
/// (`holding`), at the condition `to`.
fn relabelled(readings: &[Reading], at: &str, to: &str) -> Vec<Reading> {
    (0..readings.len())
        .filter(|&index| readings[index].condition == at)
        .map(|index| Reading {
            condition: to.to_string(),
            measured: holding(readings, index)
                .expect("a reading of values")
                .measured
                .clone(),
            ..readings[index].clone()
        })
        .collect()
}

/// `pool`, a check's readings of the pool, at `condition` alone, the
/// condition `from` relabelled to it: its use's one condition, and the
/// readings at `from`, each at `condition`. How many readings it keeps.
fn at_one(pool: &mut PoolReadings, from: &str, condition: &Condition) -> usize {
    let to = condition.described.as_str();
    if let Some(stated) = pool.r#use.as_option_mut() {
        stated.conditions = vec![condition.clone()];
    }
    pool.currents = relabelled(&pool.currents, from, to);
    pool.voltages = relabelled(&pool.voltages, from, to);
    pool.currents.len() + pool.voltages.len()
}

/// Runs `check`'s program on `readings`, written as `<name>.readings.binpb`
/// in its scratch directory, its report decoded as `R`; panics, with its
/// words, where the program fails.
fn report<R: Message + Default>(check: &Check, name: &str, readings: &[u8]) -> R {
    let input = check.scratch.join(format!("{name}.readings.binpb"));
    let output = check.scratch.join(format!("{name}.report.binpb"));
    std::fs::write(&input, readings).expect("the readings");
    let ran = std::process::Command::new(&check.program)
        .args(&check.arguments)
        .arg(format!("--readings={}", input.display()))
        .arg(format!("--report={}", output.display()))
        .output()
        .expect("the check's program");
    assert!(
        ran.status.success(),
        "{} at {name}: {}: {}",
        check.program.display(),
        ran.status,
        String::from_utf8_lossy(&ran.stderr)
    );
    R::decode_from_slice(&std::fs::read(&output).expect("the report")).expect("the report")
}

/// `report`'s words, by its `Debug`, each naming of `condition` the
/// placeholder `AT`: as the use's conditions are described, then as a
/// reading names it.
fn named<R: Debug>(report: &R, condition: &Condition) -> String {
    let at = [condition.clone()].map(|c| signoff_readings::Condition {
        corner: c.corner,
        passive_corner: c.passive_corner,
        temperature_c: c.temperature_c,
        supply_scale: c.supply_scale,
        vdd: c.vdd,
        described: c.described,
    });
    format!("{report:?}")
        .replace(&described(&at), AT)
        .replace(&condition.described, AT)
}

/// The report of `check`'s program, decoded as `R`, of its fixture's
/// readings at its use's first condition alone, relabelled to each of
/// `PASSIVE_CORNERS`, the same values at each, by the passive corner, its
/// words naming the condition `AT` (`named`). Panics where the fixture
/// holds no reading at that condition.
pub fn at_each_passive_corner<R: Message + Default + Debug>(
    check: &Check,
) -> Vec<(&'static str, String)> {
    let bytes = std::fs::read(&check.readings).expect("the fixture's readings");
    let hot = check
        .hot
        .then(|| HotCarriersReadings::decode_from_slice(&bytes).expect("the readings"));
    let pool = match &hot {
        Some(found) => found.pool.as_option().cloned().unwrap_or_default(),
        None => PoolReadings::decode_from_slice(&bytes).expect("the readings"),
    };
    let first = pool
        .r#use
        .as_option()
        .and_then(|stated| stated.conditions.first())
        .cloned()
        .expect("a condition of the fixture's use");
    let mut found = Vec::new();
    for passive_corner in PASSIVE_CORNERS {
        let condition = Condition {
            passive_corner: passive_corner.to_string(),
            described: describe(
                &first.corner,
                passive_corner,
                first.temperature_c,
                first.vdd,
            ),
            ..first.clone()
        };
        let mut at = pool.clone();
        let mut kept = at_one(&mut at, &first.described, &condition);
        let readings = match &hot {
            Some(found) => {
                let channels = relabelled(&found.channels, &first.described, &condition.described);
                kept += channels.len();
                HotCarriersReadings {
                    pool: MessageField::some(at),
                    channels,
                    kind: check.kind.clone(),
                    ..found.clone()
                }
                .encode_to_vec()
            }
            None => PoolReadings {
                kind: check.kind.clone(),
                ..at
            }
            .encode_to_vec(),
        };
        assert!(kept > 0, "the fixture reads nothing at {}", first.described);
        found.push((
            passive_corner,
            named(&report::<R>(check, passive_corner, &readings), &condition),
        ));
    }
    found
}

/// Holds `found`, the reports of `check` at each passive corner
/// (`at_each_passive_corner`), alike: each the typical passive corner's,
/// word for word, which names the condition at which the check read.
pub fn alike(check: &str, found: &[(&str, String)]) {
    let (typical, first) = &found[0];
    for (passive_corner, report) in &found[1..] {
        assert_eq!(
            report, first,
            "{check}: its report at the passive corner {passive_corner} isn't its report at \
             {typical}: its selection of conditions, its limits or its verdict depend on the \
             passive corner, on which a pool's groups of conditions rely \
             (signoff/measure/layout_pool.rs's `pooled`)"
        );
    }
    assert!(
        first.contains(AT),
        "{check}: its report names no condition at which it read: {first}"
    );
}

/// The path of the runfile that the environment's `variable` names.
pub fn runfile(variable: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is BUILD.bazel's"));
    runfiles.rlocation(&path).expect("the runfile")
}

/// A directory of the test's own, named `name`, new.
pub fn scratch(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR").expect("a test's directory");
    let found = Path::new(&root).join(name);
    std::fs::create_dir_all(&found).expect("the directory");
    found
}

/// The file `name` of a check's fixtures, among those whose paths in the
/// runfiles the environment's `variable` gives, apart with spaces, as a
/// BUILD file gives a generator's files (`$(rlocationpaths ...)`).
pub fn fixture(variable: &str, name: &str) -> PathBuf {
    let given = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is BUILD.bazel's"));
    let suffix = format!("/fixtures/{name}");
    let location = given
        .split_whitespace()
        .find(|location| location.ends_with(&suffix))
        .unwrap_or_else(|| panic!("no fixture {name} in {variable}"));
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    runfiles.rlocation(location).expect("the fixture")
}

/// What the program of a pool check reads of a fixture beside its own
/// files: the layout's cells (`cells`), the PDK's sign-off file
/// (`signoff`), the check's own answers file, the PDK's, where it reads one
/// (`answers`), and the answers of the pool's programs, the PDK's, where it
/// reads them (`pool_answers`), as fixture_files.py's `Program` says.
#[derive(Default)]
pub struct Reads {
    pub cells: bool,
    pub signoff: bool,
    pub answers: Option<PathBuf>,
    pub pool_answers: Option<PathBuf>,
    pub configs: Vec<PathBuf>,
}

/// The check of the program at `program` on the fixture `case` on `pdk`,
/// `<case>_<pdk>`, of the generator's files that the environment's
/// `variable` gives, of a block `//t`, as fixture_files.py's `invocation`
/// runs it, reading `reads`; `name`, the check's key, its kind of readings
/// and its scratch directory.
pub fn on_fixture(
    program: PathBuf,
    variable: &str,
    (case, pdk): (&str, &str),
    reads: Reads,
    name: &str,
) -> Check {
    let file = |part: &str| fixture(variable, &format!("{case}_{pdk}.{part}.binpb"));
    let mut arguments = vec![
        "report".to_string(),
        format!("--circuit={}", file("circuit").display()),
        format!("--pdk={pdk}"),
        format!("--descriptor={}", file("descriptor").display()),
        "--block=//t".to_string(),
    ];
    if reads.cells {
        arguments.push(format!("--cells={}", file("cells").display()));
    }
    if reads.signoff {
        arguments.push(format!("--signoff={}", file("signoff_file").display()));
    }
    if let Some(path) = &reads.answers {
        arguments.push(format!("--answers={}", path.display()));
    }
    if let Some(path) = &reads.pool_answers {
        arguments.push(format!("--pool-answers={}", path.display()));
    }
    for path in &reads.configs {
        arguments.push(format!("--config={}", path.display()));
    }
    Check {
        program,
        arguments,
        readings: file("readings"),
        hot: false,
        kind: name.to_string(),
        scratch: scratch(name),
    }
}
