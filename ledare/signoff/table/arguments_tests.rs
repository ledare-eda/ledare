//! The command line, as table_test.py's ParseTest and MainTest's argument
//! cases hold table.py's `parse` and `main` to it, and the Rust table's own
//! arguments.

use std::path::PathBuf;

use super::*;

const TARGET: &str = "//blocks/toy:toy_signoff_table";
const BLOCK: &str = "//blocks/toy:toy";

fn strings(argv: &[&str]) -> Vec<String> {
    argv.iter().map(|arg| arg.to_string()).collect()
}

fn parsed(argv: &[&str]) -> Result<(Options, Block), String> {
    parse(&strings(argv))
}

fn refused(argv: &[&str]) -> String {
    parsed(argv).expect_err("refused")
}

fn reports(of: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    of.iter()
        .map(|(check, paths)| (check.to_string(), strings(paths)))
        .collect()
}

/// ParseTest.test_a_process_holds_the_lines_after_it.
#[test]
fn a_process_holds_the_lines_after_it() {
    let (options, block) = parsed(&[
        &format!("--target={TARGET}"),
        "--output=tables/toy_signoff.md",
        &format!("--block={BLOCK}"),
        "--layout",
        "--diagram",
        "--check=drc",
        "--unfinishing=drc",
        "--transient-figure=sky130A|core|1.1|0.05|why, with | in it",
        "--process=gf180mcuD",
        "--report=spec|a_0.txtpb",
        "--report=spec|a_1.txtpb",
        "--listed=drc|drc.binpb",
        "--listed-guidelines=guidelines.binpb",
        "--process=sky130A",
        "--report=drc|b.binpb",
    ])
    .expect("parsed");
    assert_eq!(
        (options.target.as_str(), options.output.as_str()),
        (TARGET, "tables/toy_signoff.md")
    );
    assert_eq!(
        (
            block.label.as_str(),
            block.layout,
            block.spec,
            block.diagram
        ),
        (BLOCK, true, false, true)
    );
    assert_eq!(block.checks, BTreeSet::from(["drc".to_string()]));
    assert_eq!(block.unfinishing, BTreeSet::from(["drc".to_string()]));
    // The block's own figures for its transients, of every process, as its
    // sign-off table reads them, whole.
    assert_eq!(
        block.transient_figures,
        strings(&["sky130A|core|1.1|0.05|why, with | in it"])
    );
    let found: Vec<_> = block
        .processes
        .iter()
        .map(|p| {
            (
                p.pdk.as_str(),
                p.reports.clone(),
                p.listed.clone(),
                p.listed_guidelines.clone(),
            )
        })
        .collect();
    assert_eq!(
        found,
        vec![
            (
                "gf180mcuD",
                reports(&[("spec", &["a_0.txtpb", "a_1.txtpb"])]),
                strings(&["drc|drc.binpb"]),
                strings(&["guidelines.binpb"]),
            ),
            ("sky130A", reports(&[("drc", &["b.binpb"])]), vec![], vec![]),
        ]
    );
    assert_eq!(
        block.processes[0].reports("spec"),
        &strings(&["a_0.txtpb", "a_1.txtpb"])[..]
    );
    assert!(block.processes[1].reports("spec").is_empty());
}

/// ParseTest.test_it_refuses_what_it_doesnt_take, with the words whole.
#[test]
fn it_refuses_what_it_doesnt_take() {
    assert_eq!(
        refused(&["--report=drc|a"]),
        "--report=drc|a names no process: give --process first"
    );
    assert_eq!(
        refused(&["--process=sky130A", "--report=a"]),
        "--report=a isn't --report=<check>|<rlocation>"
    );
    assert_eq!(
        refused(&["--process=sky130A", "--report=a|"]),
        "--report=a| isn't --report=<check>|<rlocation>"
    );
    assert_eq!(refused(&["--layouts"]), "--layouts: no such argument");
    assert_eq!(refused(&["--layout=1"]), "--layout=1: no such argument");
    assert_eq!(refused(&["--check="]), "--check= names no check");
    assert_eq!(refused(&["--check"]), "--check names no check");
}

/// MainTest.test_guideline_decline_argument_has_a_process.
#[test]
fn guideline_decline_argument_has_a_process() {
    assert!(refused(&["--listed-guidelines=guidelines.binpb"]).contains("names no process"));
    let (_, block) = parsed(&[
        "--process=gf180mcuD",
        "--listed-guidelines=guidelines.binpb",
    ])
    .expect("parsed");
    assert_eq!(
        block.processes[0].listed_guidelines,
        strings(&["guidelines.binpb"])
    );
}

/// MainTest.test_listed_rejects_unknown_check_key, its parsing; its case of
/// a block that names no check reaches `inputs::read_process`'s test.
#[test]
fn listed_rejects_unknown_check_key() {
    assert_eq!(
        refused(&["--process=sky130A", "--listed=drc|/tmp/drc.binpb"]),
        "--listed requires --check=<check> to declare valid check keys"
    );
    assert_eq!(
        refused(&[
            "--check=drc",
            "--check=electromigration",
            "--process=sky130A",
            "--listed=bogus|/tmp/bogus.binpb",
        ]),
        "--listed=bogus|/tmp/bogus.binpb names 'bogus', which isn't a known check: drc, \
         electromigration"
    );
    assert_eq!(
        refused(&["--check=drc", "--process=sky130A", "--listed=drc"]),
        "--listed=drc isn't <check>|<rlocation>"
    );
    let (_, block) = parsed(&[
        "--check=drc",
        "--check=electromigration",
        "--process=sky130A",
        "--listed=drc|/tmp/drc.binpb",
    ])
    .expect("parsed");
    assert_eq!(
        block.checks,
        BTreeSet::from(["drc".to_string(), "electromigration".to_string()])
    );
    assert_eq!(block.processes[0].listed, strings(&["drc|/tmp/drc.binpb"]));
}

/// A check's name is written as Python's repr writes it.
#[test]
fn an_unknown_checks_name_is_its_repr() {
    assert!(
        refused(&["--check=drc", "--process=p", "--listed=it's|x"])
            .contains("names \"it's\", which isn't a known check: drc")
    );
}

/// MainTest.test_it_needs_its_target, of the command line's reading.
#[test]
fn it_needs_its_target() {
    let none = |_: &str| None;
    assert_eq!(
        read_command(&strings(&[&format!("--block={BLOCK}")]), &none),
        Err("give --target".to_string())
    );
    let (options, _) =
        read_command(&strings(&[&format!("--target={TARGET}")]), &none).expect("read");
    assert_eq!(options.target, TARGET);
}

/// The estimates of a check's figures and their readers, each reader's
/// listing those of its fields, in the names' order, and every reader's
/// together, `_ESTIMATED`.
#[test]
fn the_estimates_and_their_readers() {
    let (_, block) = parsed(&[
        "--estimate=estimated_a|gf180mcuD|tap_contacts|%",
        "--estimate=estimated_b|gf180mcuD,sky130A|voltages|V",
        "--estimate=estimated_c|sky130A|nothing_reads|",
        "--estimate-reader=diode_bias|voltages",
        "--estimate-reader=signoff|tap_contacts,well_bias",
        "--estimate-reader=voltages|voltages",
    ])
    .expect("parsed");
    assert_eq!(
        block.estimates[1],
        Estimate {
            name: "estimated_b".into(),
            pdks: strings(&["gf180mcuD", "sky130A"]),
            answers: "voltages".into(),
            unit: "V".into(),
        }
    );
    assert_eq!(block.estimates[2].unit, "");
    let names =
        |found: Vec<&Estimate>| -> Vec<String> { found.iter().map(|e| e.name.clone()).collect() };
    assert_eq!(names(block.read_by("signoff")), strings(&["estimated_a"]));
    assert_eq!(
        names(block.read_by("diode_bias")),
        strings(&["estimated_b"])
    );
    assert!(block.read_by("matching").is_empty());
    assert_eq!(
        names(block.read()),
        strings(&["estimated_a", "estimated_b"])
    );
    assert_eq!(
        refused(&["--estimate=estimated_a|gf180mcuD|tap_contacts"]),
        "--estimate=estimated_a|gf180mcuD|tap_contacts isn't \
         --estimate=<name>|<pdk>,...|<answers>|<unit>"
    );
    assert_eq!(
        refused(&["--estimate-reader=signoff"]),
        "--estimate-reader=signoff isn't --estimate-reader=<reader>|<answers>"
    );
}

/// A process's answers and descriptor, each once, after its --process.
#[test]
fn a_processs_answers_and_descriptor() {
    let (_, block) = parsed(&[
        "--process=sky130A",
        "--answers=_main/ledare/pdk/sky130A_table_answers.binpb",
        "--descriptor=_main/ledare/pdk/sky130A.binpb",
    ])
    .expect("parsed");
    assert_eq!(
        block.processes[0].answers.as_deref(),
        Some("_main/ledare/pdk/sky130A_table_answers.binpb")
    );
    assert_eq!(
        block.processes[0].descriptor.as_deref(),
        Some("_main/ledare/pdk/sky130A.binpb")
    );
    assert!(refused(&["--answers=a"]).contains("names no process"));
    assert_eq!(
        refused(&["--process=sky130A", "--descriptor=a", "--descriptor=b"]),
        "--descriptor=b: --descriptor of sky130A is given already"
    );
}

/// A file of arguments is read in place, its lines split as Python's
/// `str.splitlines` splits them; a bare `@`, and a file that isn't there,
/// are refused in the Python's words.
#[test]
fn files_of_arguments_are_read_in_place() {
    let directory = std::env::var("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let file = directory.join("arguments_tests.args");
    std::fs::write(&file, "--layout\r\n--block=a\u{2028}b\n--spec\n").expect("written");
    let find = |rlocation: &str| (rlocation == "_main/x.args").then(|| file.clone());
    assert_eq!(
        expanded(
            &strings(&["--target=t", "@_main/x.args", "--diagram"]),
            &find
        ),
        Ok(strings(&[
            "--target=t",
            "--layout",
            "--block=a",
            "b",
            "--spec",
            "--diagram"
        ]))
    );
    assert_eq!(
        expanded(&strings(&["@"]), &find),
        Err("@ names no file of arguments: give its path, @<rlocation>".to_string())
    );
    assert_eq!(
        expanded(&strings(&["@_main/y.args"]), &find),
        Err("_main/y.args is not in the runfiles".to_string())
    );
}
