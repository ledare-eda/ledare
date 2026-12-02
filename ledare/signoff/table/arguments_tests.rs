// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
        "--process=gf180mcuD",
        "--report=spec|a_0.txtpb",
        "--report=spec|a_1.txtpb",
        "--listed=drc|drc.binpb",
        "--listed-guidelines=guidelines.binpb",
        "--transient-figures=transient_figures.binpb",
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
    let found: Vec<_> = block
        .processes
        .iter()
        .map(|p| {
            (
                p.pdk.as_str(),
                p.reports.clone(),
                p.listed.clone(),
                p.listed_guidelines.clone(),
                p.transient_figures.clone(),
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
                strings(&["transient_figures.binpb"]),
            ),
            (
                "sky130A",
                reports(&[("drc", &["b.binpb"])]),
                vec![],
                vec![],
                vec![],
            ),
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

/// MainTest.test_guideline_decline_argument_has_a_process, and the same
/// for `--transient-figures`.
#[test]
fn guideline_decline_argument_has_a_process() {
    assert!(refused(&["--listed-guidelines=guidelines.binpb"]).contains("names no process"));
    assert!(refused(&["--transient-figures=tf.binpb"]).contains("names no process"));
    let (_, block) = parsed(&[
        "--process=gf180mcuD",
        "--listed-guidelines=guidelines.binpb",
        "--transient-figures=tf.binpb",
    ])
    .expect("parsed");
    assert_eq!(
        block.processes[0].listed_guidelines,
        strings(&["guidelines.binpb"])
    );
    assert_eq!(block.processes[0].transient_figures, strings(&["tf.binpb"]));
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
            .contains("names 'it\\'s', which isn't a known check: drc")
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

/// Where the Rust table writes its data, an option of its own.
#[test]
fn where_its_data_goes() {
    let (options, _) = parsed(&["--target=t", "--data=tables/toy.binpb"]).expect("parsed");
    assert_eq!(options.data, "tables/toy.binpb");
}

/// `--only-process` keeps only the named PDKs, in the block's order, and
/// refuses empty values or PDKs not present in the block.
#[test]
fn only_process_filters_processes_in_order() {
    let (options, block) = parsed(&[
        "--target=t",
        &format!("--block={BLOCK}"),
        "--only-process=sky130A",
        "--only-process=gf180mcuD",
        "--only-process=sky130A",
        "--process=gf180mcuD",
        "--process=sky130A",
    ])
    .expect("parsed");
    assert_eq!(
        options.only_processes,
        strings(&["sky130A", "gf180mcuD", "sky130A"])
    );
    let kept = block
        .only_processes(&options.only_processes)
        .expect("filtered");
    let pdks: Vec<&str> = kept.processes.iter().map(|p| p.pdk.as_str()).collect();
    assert_eq!(pdks, ["gf180mcuD", "sky130A"]);

    let single = block.only_processes(&strings(&["sky130A"])).expect("one");
    let pdks: Vec<&str> = single.processes.iter().map(|p| p.pdk.as_str()).collect();
    assert_eq!(pdks, ["sky130A"]);

    assert_eq!(block.only_processes(&[]).expect("all"), block);
    assert_eq!(
        block.only_processes(&strings(&["unknown"])),
        Err(format!(
            "--only-process=unknown names no process of {BLOCK}: gf180mcuD, sky130A"
        ))
    );
    assert_eq!(
        refused(&["--only-process="]),
        "--only-process= names no process"
    );
    assert_eq!(
        refused(&["--only-process"]),
        "--only-process names no process"
    );
}

/// A scalar flag given again takes its last value, an empty one too, as
/// table.py's `setattr` keeps it: `--target` so is refused as none.
#[test]
fn a_repeated_flags_last_value_empty_too() {
    let (options, block) = parsed(&[
        "--target=t",
        "--target=",
        "--output=o",
        "--output=",
        "--data=d",
        "--data=",
        "--block=//a:b",
        "--block=",
    ])
    .expect("parsed");
    assert_eq!(
        (
            options.target.as_str(),
            options.output.as_str(),
            options.data.as_str()
        ),
        ("", "", "")
    );
    assert_eq!(block.label, "");
    let none = |_: &str| None;
    assert_eq!(
        read_command(&strings(&["--target=t", "--target="]), &none),
        Err("give --target".to_string())
    );
}

/// What follows a flag's `=` is its value whole, its later `=` and `|`
/// kept, as `str.partition` splits at the first alone; a process's
/// `--report` splits at its first `|`, its path keeping the rest.
#[test]
fn delimiters_in_values_are_kept() {
    let (options, block) = parsed(&[
        "--target=//t:x=y|z",
        "--output=o=p|q",
        "--block=//a:b=c|d",
        "--check=drc",
        "--check=a=b|c",
        "--unfinishing=u=v|w",
        "--unsimulated=monte_carlo|why = a|b",
        "--declined-estimate=e|why|with=pipes",
        "--estimate-override=sky130A|e|why=a|b",
        "--estimate-figure=sky130A|e||2.5",
        "--estimate=n|p,q|a|u|v=w",
        "--estimate-reader=r|a,b=c",
        "--process=p=q|r",
        "--report=drc|path=a|b",
        "--listed=drc|l=a|b",
        "--listed-guidelines=g=a|b",
        "--transient-figures=t=a|b",
        "--answers=a=b|c",
        "--descriptor=d=e|f",
    ])
    .expect("parsed");
    assert_eq!(
        (options.target.as_str(), options.output.as_str()),
        ("//t:x=y|z", "o=p|q")
    );
    assert_eq!(block.label, "//a:b=c|d");
    assert!(block.checks.contains("a=b|c") && block.unfinishing.contains("u=v|w"));
    assert_eq!(block.unsimulated, strings(&["monte_carlo|why = a|b"]));
    assert_eq!(block.declined, strings(&["e|why|with=pipes"]));
    assert_eq!(block.overridden, strings(&["sky130A|e|why=a|b"]));
    assert_eq!(block.figures, strings(&["sky130A|e||2.5"]));
    assert_eq!(block.estimates[0].unit, "u|v=w");
    assert_eq!(block.readers[0].1, strings(&["a", "b=c"]));
    let process = &block.processes[0];
    assert_eq!(process.pdk, "p=q|r");
    assert_eq!(process.reports("drc"), &strings(&["path=a|b"])[..]);
    assert_eq!(process.listed, strings(&["drc|l=a|b"]));
    assert_eq!(process.listed_guidelines, strings(&["g=a|b"]));
    assert_eq!(process.transient_figures, strings(&["t=a|b"]));
    assert_eq!(process.answers.as_deref(), Some("a=b|c"));
    assert_eq!(process.descriptor.as_deref(), Some("d=e|f"));
}

/// A file of arguments isn't read within another: its `@` line is an
/// argument as it is, which the parse refuses, as ledare/arguments.py's
/// `expanded` reads only the command line's.
#[test]
fn files_of_arguments_arent_read_within_files() {
    let directory = std::env::var("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let outer = directory.join("outer.args");
    let inner = directory.join("inner.args");
    std::fs::write(&outer, "--layout\n@_main/inner.args\n").expect("written");
    std::fs::write(&inner, "--spec\n").expect("written");
    let asked = std::cell::RefCell::new(Vec::new());
    let find = |rlocation: &str| {
        asked.borrow_mut().push(rlocation.to_string());
        match rlocation {
            "_main/outer.args" => Some(outer.clone()),
            "_main/inner.args" => Some(inner.clone()),
            _ => None,
        }
    };
    let found = expanded(&strings(&["@_main/outer.args"]), &find).expect("read");
    assert_eq!(found, strings(&["--layout", "@_main/inner.args"]));
    assert_eq!(*asked.borrow(), strings(&["_main/outer.args"]));
    assert_eq!(
        parse(&found),
        Err("@_main/inner.args: no such argument".to_string())
    );
}
