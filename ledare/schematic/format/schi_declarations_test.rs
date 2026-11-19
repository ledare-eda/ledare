//! Runs `schi_declarations` on a fixture that declares, which writes its
//! declarations and exits 0; on one that fails, which writes nothing,
//! prints its errors at their places on stdout and exits 1; and with inputs
//! that don't read, which it says on stderr, exiting 2, as the scripts'
//! host does.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use buffa::Message;
use declarations_rust_proto::ledare::procedural::Declarations;

/// The file that an rlocation path, an argument of the test's, names.
fn runfile(runfiles: &runfiles::Runfiles, flag: &str) -> String {
    let path = std::env::args()
        .find_map(|arg| arg.strip_prefix(&format!("{flag}=")).map(String::from))
        .unwrap_or_else(|| panic!("{flag} is required"));
    runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
        .to_string_lossy()
        .into_owned()
}

/// The program's arguments for `file`, with `extra` after them, and
/// without those whose flag `skip` names.
fn arguments(
    runfiles: &runfiles::Runfiles,
    file: &str,
    output: &Path,
    skip: &[&str],
    extra: &[String],
) -> Vec<String> {
    let path = |flag: &str| runfile(runfiles, flag);
    let mut arguments = vec![
        format!("--script={}", path(file)),
        "--name=blocks/fixture/every_word.schi".to_string(),
        format!("--descriptors={}", path("--descriptors")),
        "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
        format!("--parameters={}", path("--parameters")),
        format!("--child=leg={}", path("--leg")),
        format!("--output={}", output.display()),
    ];
    arguments.retain(|argument| !skip.iter().any(|flag| argument.starts_with(flag)));
    arguments.extend(extra.iter().cloned());
    arguments
}

fn run(runfiles: &runfiles::Runfiles, arguments: &[String]) -> Output {
    Command::new(runfile(runfiles, "--schi_declarations"))
        .args(arguments)
        .output()
        .expect("schi_declarations runs")
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let directory = PathBuf::from(std::env::var("TEST_TMPDIR").expect("a test's directory"));
    let output = directory.join("declarations.binpb");

    let reads = run(
        &runfiles,
        &arguments(&runfiles, "--reads", &output, &[], &[]),
    );
    let err = String::from_utf8_lossy(&reads.stderr);
    assert_eq!(reads.status.code(), Some(0), "{err}");
    assert!(reads.stdout.is_empty(), "{reads:?}");
    let declarations =
        Declarations::decode_from_slice(&std::fs::read(&output).expect("the declarations"))
            .expect("a binary ledare.procedural.Declarations");
    assert_eq!(declarations.module, "every_word");
    assert_eq!(declarations.script, "blocks/fixture/every_word.schi");
    assert_eq!(declarations.ports.len(), 9);
    assert_eq!(declarations.parts.len(), 10);
    assert_eq!(declarations.intents.len(), 38);
    std::fs::remove_file(&output).expect("the declarations removed");

    // A file that fails, under the name that places give.
    let mut fails_arguments = arguments(&runfiles, "--fails", &output, &["--name"], &[]);
    fails_arguments.push("--name=blocks/x/x.schi".to_string());
    let fails = run(&runfiles, &fails_arguments);
    let out = String::from_utf8_lossy(&fails.stdout);
    assert_eq!(fails.status.code(), Some(1), "{out}");
    assert!(
        out.starts_with("blocks/x/x.schi:5:9: the port `z` is on no pin: "),
        "{out}"
    );
    assert!(
        out.contains(
            "blocks/x/x.schi:20:10: the net `vs` is on one pin, `b` of `M2`, and a net that is no \
             port is on two pins at least; the nearest of the module's nets is `vss`\n"
        ),
        "{out}"
    );
    assert!(!output.exists(), "a file that fails writes nothing");

    // Inputs that don't read: a message truncated, which doesn't decode,
    // and an empty package, which has no top module.
    let truncated = directory.join("truncated.binpb");
    std::fs::write(&truncated, [0x0a, 0x05, 0x01]).expect("a file written");
    let empty = directory.join("empty.binpb");
    std::fs::write(&empty, []).expect("a file written");
    for (skip, extra, says) in [
        (vec!["--output"], vec![], "--output is required"),
        (
            vec![],
            vec!["--message=ledare.Nothing".to_string()],
            "--message is given twice",
        ),
        (
            vec!["--message"],
            vec!["--message=ledare.schematic_format_test.Nothing".to_string()],
            "the descriptor set has no ledare.schematic_format_test.Nothing",
        ),
        (
            vec![],
            vec!["--pdk=sky130A".to_string()],
            "--pdk is no flag",
        ),
        (
            vec!["--parameters"],
            vec![format!(
                "--parameters={}",
                directory.join("none.binpb").display()
            )],
            "none.binpb: ",
        ),
        (
            vec!["--descriptors"],
            vec![format!("--descriptors={}", truncated.display())],
            "truncated.binpb: ",
        ),
        (
            vec!["--parameters"],
            vec![format!("--parameters={}", truncated.display())],
            "truncated.binpb: ",
        ),
        (
            vec!["--child=leg"],
            vec![format!("--child=leg={}", empty.display())],
            "the child `leg`'s package has no module \"\", its top",
        ),
        (
            vec![],
            vec![format!("--child=leg={}", runfile(&runfiles, "--leg"))],
            "--child gives the child `leg` twice",
        ),
        (
            vec!["--name"],
            vec!["--name=blocks/x/3x.schi".to_string()],
            "blocks/x/3x.schi: `3x` is no module's name",
        ),
        (
            vec!["--name"],
            vec!["--name=blocks/x/x.star".to_string()],
            "blocks/x/x.star: a drawn schematic's name ends in `.schi`",
        ),
    ] {
        let wrong = run(
            &runfiles,
            &arguments(&runfiles, "--reads", &output, &skip, &extra),
        );
        let err = String::from_utf8_lossy(&wrong.stderr);
        assert_eq!(wrong.status.code(), Some(2), "{extra:?}: {err}");
        assert!(err.starts_with("schi_declarations: "), "{err}");
        assert!(err.contains(says), "{extra:?}: {err}");
        assert!(!output.exists(), "inputs that don't read write nothing");
    }
}
