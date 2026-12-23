// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `script_layout` on a fixture that places its rows and routes them,
//! which writes every output and exits 0; on one that fails, which writes nothing, prints
//! its error at its place on stdout and exits 1, a gap past what the rows'
//! placement holds among them; and with inputs that don't read, which it
//! says on stderr, exiting 2.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use buffa::Message;
use expansion_rust_proto::ledare::stick::Expanded;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::Declarations;
use statements_rust_proto::ledare::Statements;

/// The outputs' flags, each its file's name in the test's directory.
const OUTPUTS: [(&str, &str); 5] = [
    ("--declarations", "declarations.binpb"),
    ("--rows-statements", "statements.binpb"),
    ("--rows", "rows.binpb"),
    ("--expanded", "expanded.binpb"),
    ("--text", "expanded.txt"),
];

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

/// The program's arguments for `script`, its outputs in `directory`, with
/// `extra` after them, and without those whose flag `skip` names.
fn arguments(
    runfiles: &runfiles::Runfiles,
    script: &str,
    directory: &Path,
    skip: &[&str],
    extra: &[String],
) -> Vec<String> {
    let file = |flag: &str| runfile(runfiles, flag);
    let mut arguments = vec![
        format!("--script={}", file(script)),
        "--name=blocks/fixture/fixture.stk.star".to_string(),
        format!("--descriptors={}", file("--descriptors")),
        format!("--parameters-text={}", file("--parameters-text")),
        format!("--parameters={}", file("--parameters")),
        format!("--circuit={}", file("--circuit")),
        format!("--pdk-descriptor={}", file("--pdk-descriptor")),
    ];
    for (flag, name) in OUTPUTS {
        arguments.push(format!("{flag}={}", directory.join(name).display()));
    }
    arguments.retain(|argument| {
        !skip
            .iter()
            .any(|flag| argument.starts_with(&format!("{flag}=")))
    });
    arguments.extend(extra.iter().cloned());
    arguments
}

fn run(runfiles: &runfiles::Runfiles, arguments: &[String]) -> Output {
    Command::new(runfile(runfiles, "--script_layout"))
        .args(arguments)
        .output()
        .expect("script_layout runs")
}

fn read(directory: &Path, name: &str) -> Vec<u8> {
    std::fs::read(directory.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let directory = PathBuf::from(std::env::var("TEST_TMPDIR").expect("a test's directory"));

    // A script that omits ports' exports is refused before lowering.
    let unpinned = run(
        &runfiles,
        &arguments(&runfiles, "--places", &directory, &[], &[]),
    );
    let out = String::from_utf8_lossy(&unpinned.stdout);
    assert_eq!(unpinned.status.code(), Some(1), "{out}");
    for missing in ["bias", "outn", "outp", "vdd"] {
        assert!(
            out.contains(&format!(
                "port \"{missing}\" of module \"fixture\" has no `expose(...)` or `forward(...)` \
                 declaration in the returned `interface`"
            )),
            "{out}"
        );
    }
    for (_, name) in OUTPUTS {
        assert!(
            !directory.join(name).exists(),
            "a script that omits exports writes nothing"
        );
    }

    // Complete script with every port of the fixture declared in its interface.
    let complete = directory.join("complete.stk.star");
    let script = std::fs::read_to_string(runfile(&runfiles, "--places")).unwrap();
    let target = "            expose(port(\"inn\"), inn),\n        ],\n    )\n";
    let replacement = "            expose(port(\"inn\"), inn),\n\
         \x20           expose(port(\"outp\"), contacts(loads, net(\"outp\"))[0]),\n\
         \x20           expose(port(\"outn\"), contacts(loads, net(\"outn\"))[0]),\n\
         \x20           expose(port(\"bias\"), bias),\n\
         \x20           expose(port(\"vdd\"), route_point(\"top_pin\", source = \"top.rail\")),\n\
         \x20       ],\n\
         \x20   )\n";
    assert!(
        script.contains(target),
        "unexpected routing_defaults.stk.star:\n{script}"
    );
    let script = script.replacen(target, replacement, 1);
    std::fs::write(&complete, script).unwrap();
    let mut places_args = arguments(&runfiles, "--places", &directory, &["--script"], &[]);
    places_args.push(format!("--script={}", complete.display()));
    let places = run(&runfiles, &places_args);
    let err = String::from_utf8_lossy(&places.stderr);
    assert_eq!(places.status.code(), Some(0), "{err}");
    assert!(places.stdout.is_empty(), "{places:?}");
    let declarations = Declarations::decode_from_slice(&read(&directory, "declarations.binpb"))
        .expect("a binary ledare.rows.Declarations");
    assert_eq!(declarations.frames.len(), 1);
    assert_eq!(declarations.frames[0].rows.len(), 5);
    let statements = Statements::decode_from_slice(&read(&directory, "statements.binpb"))
        .expect("a binary ledare.Statements");
    assert_eq!(statements.statements.len(), 2);
    let rows = Rows::decode_from_slice(&read(&directory, "rows.binpb"))
        .expect("a binary ledare.rows.Rows");
    assert_eq!(rows.rows.len(), 5);
    assert!(!rows.pins.is_empty());
    let expanded = Expanded::decode_from_slice(&read(&directory, "expanded.binpb"))
        .expect("a binary ledare.stick.Expanded");
    let graph = expanded.graph.as_option().expect("a graph");
    assert!(!graph.nodes.is_empty() && !graph.segments.is_empty());
    assert!(!graph.correspondences.is_empty() && !graph.orders.is_empty());
    // Each name of the graph with its place, the rows' bound that an order
    // names among them.
    assert!(
        expanded.provenance.iter().any(|o| o.name == "row.tail"),
        "{:?}",
        expanded.provenance
    );
    let text = String::from_utf8(read(&directory, "expanded.txt")).expect("UTF-8");
    assert!(text.starts_with("declarations:\n  frame \"\"\n"), "{text}");
    assert!(text.contains(" at fixture.stk.star:12\n"), "{text}");
    assert!(
        text.contains("  ground_pin: fixture.stk.star:23:16: the route point `ground_pin`"),
        "{text}"
    );
    for (_, name) in OUTPUTS {
        std::fs::remove_file(directory.join(name)).expect("an output removed");
    }

    // A script that fails, under the name that places give.
    let fails = run(
        &runfiles,
        &arguments(&runfiles, "--fails", &directory, &[], &[]),
    );
    let out = String::from_utf8_lossy(&fails.stdout);
    assert_eq!(fails.status.code(), Some(1), "{out}");
    assert!(
        out.starts_with("blocks/fixture/fixture.stk.star:8:5: "),
        "{out}"
    );
    assert!(out.contains("fixture.stk.star:9: "), "{out}");
    for (_, name) in OUTPUTS {
        assert!(
            !directory.join(name).exists(),
            "a script that fails writes nothing"
        );
    }

    // A gap whose sum with the rows' heights would pass 64 bits, which the
    // rows' placement once ended in a panic, exit 101 and no diagnostic:
    // refused at `place_rows`, exit 1, writing nothing.
    let overflows = run(
        &runfiles,
        &arguments(&runfiles, "--overflows", &directory, &[], &[]),
    );
    let out = String::from_utf8_lossy(&overflows.stdout);
    assert_eq!(overflows.status.code(), Some(1), "{out}{overflows:?}");
    assert!(
        out.starts_with("blocks/fixture/fixture.stk.star:10:5: a row would stand "),
        "{out}"
    );
    for (_, name) in OUTPUTS {
        assert!(
            !directory.join(name).exists(),
            "a script that fails writes nothing"
        );
    }

    // Inputs that don't read: a message truncated, which doesn't decode, a
    // text of no head, and an empty package, which has no top module.
    let truncated = directory.join("truncated.binpb");
    std::fs::write(&truncated, [0x0a, 0x05, 0x01]).expect("a file written");
    let empty = directory.join("empty.binpb");
    std::fs::write(&empty, []).expect("a file written");
    let headless = directory.join("headless.txtpb");
    std::fs::write(&headless, "units: 2\n").expect("a file written");
    for (skip, extra, says) in [
        (vec!["--text"], vec![], "--text is required".to_string()),
        (
            vec![],
            vec!["--name=x.stk.star".to_string()],
            "--name is given twice".to_string(),
        ),
        (
            vec![],
            vec!["--message=x".to_string()],
            "--message is no flag of script_layout".to_string(),
        ),
        (
            vec!["--parameters-text"],
            vec![format!("--parameters-text={}", headless.display())],
            format!("{} has no `# proto-message:` header", headless.display()),
        ),
        (
            vec!["--parameters"],
            vec![format!("--parameters={}", truncated.display())],
            format!("{}: ", truncated.display()),
        ),
        (
            vec!["--circuit"],
            vec![format!("--circuit={}", empty.display())],
            "the circuit has no module \"\", its top".to_string(),
        ),
        (
            vec!["--pdk-descriptor"],
            vec![format!("--pdk-descriptor={}", empty.display())],
            "the PDK's rules: ".to_string(),
        ),
        (
            vec!["--script"],
            vec![format!(
                "--script={}",
                directory.join("absent.stk.star").display()
            )],
            "absent.stk.star: ".to_string(),
        ),
        (
            vec![],
            vec![
                "--allow-unpinned-ports".to_string(),
                format!("--part={}", empty.display()),
            ],
            "--allow-unpinned-ports with --plan or --part".to_string(),
        ),
        (
            OUTPUTS.iter().map(|(flag, _)| *flag).collect(),
            vec![
                "--allow-unpinned-ports".to_string(),
                format!("--plan={}", directory.join("plan.binpb").display()),
            ],
            "--allow-unpinned-ports with --plan or --part".to_string(),
        ),
    ] {
        let unread = run(
            &runfiles,
            &arguments(&runfiles, "--places", &directory, &skip, &extra),
        );
        let err = String::from_utf8_lossy(&unread.stderr);
        assert_eq!(unread.status.code(), Some(2), "{says}: {err}");
        assert!(err.starts_with("script_layout: "), "{err}");
        assert!(err.contains(&says), "{says}: {err}");
        assert!(unread.stdout.is_empty(), "{unread:?}");
    }
}
