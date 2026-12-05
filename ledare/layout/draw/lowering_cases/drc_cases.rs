// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The DRC of a case's cell, as the drawing's lowering cases check one
//! (capacitor_units.rs, plate_reach_check.rs), where their Python tests
//! checked it with drc_check.py's `drc_report`: the case's cells written as
//! a GDS by the layout's own writer (`cell_gds::write`), or the GDS that the
//! drawing wrote of a cell that it finished, checked by the DRC package's
//! program (`//third_party/drc:check`), its report adapted for Ledare as drc_check.py's
//! `adapt` adapted it (`drc_adapter::adapt`). A test's library, which no
//! action's program links.

use std::path::{Path, PathBuf};

use buffa::Message;
use cell_rust_proto::ledare::Library;
use drc_report_rust_proto::ledare::{DrcDeck, DrcReport};
use pdk_rust_proto::ledare::deck_rules::Deck as Kind;
use tech::Tech;

/// The DRC package's program, from the runfiles, by the variable
/// DRC_CHECK.
pub fn program() -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var("DRC_CHECK").expect("the DRC program's rlocation");
    runfiles
        .rlocation(&rlocation)
        .expect("the DRC program in the runfiles")
}

/// The directory of `pdk`'s checks' files: under the test's undeclared
/// outputs, where a failing test leaves them to read, or else its own
/// temporary directory.
pub fn outputs(pdk: &str) -> PathBuf {
    std::env::var_os("TEST_UNDECLARED_OUTPUTS_DIR")
        .or_else(|| std::env::var_os("TEST_TMPDIR"))
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(pdk)
}

/// The DRC report of `library`'s top cell and the cells that it places,
/// written as a GDS by the layout's own writer, the GDS as `violations_of`
/// checks it.
pub fn violations(
    tech: &Tech,
    library: &Library,
    name: &str,
    program: &Path,
    directory: &Path,
) -> DrcReport {
    let gds = cell_gds::write(library, tech, cell_gds::FRACTURED)
        .unwrap_or_else(|_| panic!("{name}: the cell written as a GDS"));
    violations_of(tech, &gds, name, program, directory)
}

/// The DRC report of the GDS `gds`, whole, as drc_check.py's
/// `drc_report` gave it: its files written under `directory`, named
/// `name`, checked by the DRC package's program at `program` and its
/// report adapted for Ledare, its violations of the mandatory rules apart
/// from its guidelines' findings, by rule and by deck.
pub fn violations_of(
    tech: &Tech,
    gds: &[u8],
    name: &str,
    program: &Path,
    directory: &Path,
) -> DrcReport {
    let at = directory.join(name);
    std::fs::create_dir_all(&at).expect("the case's directory");
    let path = at.join(format!("{name}.gds"));
    std::fs::write(&path, gds).expect("the GDS written");
    let report = at.join("report.binpb");
    let prefix = tech.pdk().name.to_ascii_uppercase();
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let resolve = |suffix: &str| {
        let var = format!("{prefix}_{suffix}");
        let rlocation = std::env::var(&var).unwrap_or_else(|_| panic!("missing env var {var}"));
        runfiles
            .rlocation(&rlocation)
            .unwrap_or_else(|| panic!("missing runfile {rlocation} ({var})"))
    };
    let config = resolve("DRC_CONFIG");
    let output_kinds = resolve("DRC_OUTPUT_KINDS");
    let pdk_root = resolve("PDK_ROOT")
        .parent()
        .expect("PDK_ROOT parent")
        .to_path_buf();
    let package_root = resolve("DRC_OWN")
        .parent()
        .and_then(Path::parent)
        .expect("own.drc grandparent")
        .to_path_buf();
    let ran = std::process::Command::new(program)
        .arg(format!("--config={}", config.display()))
        .arg(format!("--output-kinds={}", output_kinds.display()))
        .arg(format!("--pdk-root={}", pdk_root.display()))
        .arg(format!("--package-root={}", package_root.display()))
        .arg(format!("--gds={}", path.display()))
        .arg(format!("--report={}", report.display()))
        .arg(format!("--files={}", at.join("drc").display()))
        .output()
        .expect("the DRC program runs");
    assert!(
        ran.status.success(),
        "{name}: the DRC program: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let found = report_rust_proto::drc::Report::decode_from_slice(
        &std::fs::read(&report).expect("the report"),
    )
    .expect("the report read");
    drc_adapter::adapt(&found, None)
        .unwrap_or_else(|raised| panic!("{name}: the report adapted: {raised:?}"))
}

/// What `report` says of the mandatory rules, whole: its cell, PDK, decks'
/// description, violations and the rules that it found violated, and of
/// each deck its kind, options, violations, the rules that it found
/// violated and its antennas. Left out are the own deck's list of each rule
/// that it ran and found nothing of, which the adapter writes into a
/// report whatever it found, and the guidelines, which bind no layout and
/// which no Python test held.
pub fn mandatory(mut report: DrcReport) -> DrcReport {
    for deck in &mut report.decks {
        deck.rules.retain(|rule| rule.violations != 0);
    }
    report.guidelines.clear();
    report.guideline_findings = 0;
    report.guideline_origins.clear();
    report
}

/// The mandatory part (`mandatory`) of the DRC report of the cell `cell`
/// that DRC finds clean on `pdk`: no violation, of no rule, in either of
/// the PDK's decks, each run with its options, as drc_check.py's
/// `drc_report` gave the Python's clean cells at the base.
pub fn clean(pdk: &str, cell: &str) -> DrcReport {
    let (deck, options): (&str, &[&str]) = match pdk {
        "gf180mcuD" => ("gf180mcu.drc", &["variant=D", "decks=all,-density"]),
        "sky130A" => (
            "sky130A_mr.drc",
            &[
                "feol=true",
                "beol=true",
                "offgrid=true",
                "seal=false",
                "thr=1",
            ],
        ),
        _ => panic!("a PDK of the cases': {pdk}"),
    };
    DrcReport {
        cell: cell.into(),
        pdk: pdk.into(),
        deck: format!("klayout {deck} {}; klayout own.drc", options.join(" ")),
        violations: 0,
        decks: vec![
            DrcDeck {
                kind: Kind::KLAYOUT_DRC.into(),
                deck: deck.into(),
                options: options.iter().map(|&option| option.into()).collect(),
                ..Default::default()
            },
            DrcDeck {
                kind: Kind::OWN.into(),
                deck: "own.drc".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}
