// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `script_circuit` on declarations that `script_declarations` writes,
//! as the build's actions do: of a script that the finish finishes, which
//! writes the circuit and the images, and the intents' sources where asked,
//! and exits 0; of one that it refuses, which writes nothing, prints its
//! error at its place on stdout and exits 1; and on declarations that
//! aren't the host's and inputs that don't read, which it says on stderr,
//! exiting 2.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use declarations_rust_proto::ledare::procedural::{IntentSources, SchematicBindings};
use net_images_rust_proto::ledare::NetImages;
use symbol_rust_proto::ledare::schematic::Symbol;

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

fn run(program: &str, arguments: &[String]) -> Output {
    Command::new(program)
        .args(arguments)
        .output()
        .expect("the program runs")
}

/// The declarations of the script that `flag` names, which the host
/// writes at `output`.
fn declare(runfiles: &runfiles::Runfiles, flag: &str, output: &Path) {
    let file = |flag: &str| runfile(runfiles, flag);
    let declared = run(
        &file("--script_declarations"),
        &[
            format!("--script={}", file(flag)),
            "--name=blocks/fixture/fixture.schi.star".to_string(),
            format!("--descriptors={}", file("--descriptors")),
            "--message=ledare.procedural_test.ProceduralTestParameters".to_string(),
            format!("--parameters={}", file("--parameters")),
            format!("--child=left={}", file("--left")),
            format!("--child=right={}", file("--right")),
            format!("--output={}", output.display()),
        ],
    );
    assert_eq!(
        declared.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&declared.stdout)
    );
}

/// The finish's arguments for `declarations`, its outputs in `directory`,
/// with `extra` after them, and without those whose flag `skip` names.
fn arguments(
    runfiles: &runfiles::Runfiles,
    declarations: &Path,
    script: &str,
    directory: &Path,
    skip: &[&str],
    extra: &[String],
) -> Vec<String> {
    let file = |flag: &str| runfile(runfiles, flag);
    let mut arguments = vec![
        format!("--declarations={}", declarations.display()),
        format!("--script={}", file(script)),
        format!("--pdk-descriptor={}", file("--pdk")),
        format!("--child=left={}", file("--left")),
        format!("--child=right={}", file("--right")),
        format!("--circuit={}", directory.join("circuit.binpb").display()),
        format!("--images={}", directory.join("images.binpb").display()),
    ];
    arguments.retain(|argument| !skip.iter().any(|flag| argument.starts_with(flag)));
    arguments.extend(extra.iter().cloned());
    arguments
}

/// Whether the finish wrote none of its outputs in `directory`.
fn wrote_nothing(directory: &Path) -> bool {
    ["circuit.binpb", "images.binpb", "sources.binpb"]
        .iter()
        .all(|name| !directory.join(name).exists())
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let temporary = PathBuf::from(std::env::var("TEST_TMPDIR").expect("a test's directory"));
    let finish = runfile(&runfiles, "--script_circuit");
    let outputs = temporary.join("outputs");
    std::fs::create_dir_all(&outputs).expect("a directory");

    // A script that the finish finishes, without the sources and with them.
    let reads = temporary.join("reads.binpb");
    declare(&runfiles, "--reads", &reads);
    let base = arguments(&runfiles, &reads, "--reads", &outputs, &[], &[]);
    let finished = run(&finish, &base);
    let err = String::from_utf8_lossy(&finished.stderr);
    assert_eq!(finished.status.code(), Some(0), "{err}");
    assert!(finished.stdout.is_empty(), "{finished:?}");
    let circuit = std::fs::read(outputs.join("circuit.binpb")).expect("the circuit");
    let package = Package::decode_from_slice(&circuit).expect("a binary ledare.Package");
    assert!(package.top.starts_with("fixture_"), "{}", package.top);
    let images_bytes = std::fs::read(outputs.join("images.binpb")).expect("the images");
    let images = NetImages::decode_from_slice(&images_bytes).expect("a binary ledare.NetImages");
    let mapped: Vec<(&str, &str)> = images
        .images
        .iter()
        .map(|image| (image.net.as_str(), image.image.as_str()))
        .collect();
    assert_eq!(
        mapped,
        [
            ("inn", "inp"),
            ("inp", "inn"),
            ("outn", "outp"),
            ("outp", "outn")
        ]
    );
    assert!(!outputs.join("sources.binpb").exists());
    assert!(!outputs.join("bindings.binpb").exists());
    let sources = outputs.join("sources.binpb");
    let bindings = outputs.join("bindings.binpb");
    let mut asked = base.clone();
    asked.push(format!("--sources={}", sources.display()));
    asked.push(format!("--bindings={}", bindings.display()));
    let finished = run(&finish, &asked);
    assert_eq!(finished.status.code(), Some(0));
    assert_eq!(
        std::fs::read(outputs.join("circuit.binpb")).expect("the circuit"),
        circuit,
        "the sources and bindings change no circuit"
    );
    let bindings_bytes = std::fs::read(&bindings).expect("bindings");
    let decoded_bindings = SchematicBindings::decode_from_slice(&bindings_bytes)
        .expect("a binary ledare.procedural.SchematicBindings");
    assert_eq!(decoded_bindings.module, package.top);
    let port_names: Vec<&str> = decoded_bindings
        .ports
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(
        port_names,
        ["inp", "inn", "outp", "outn", "bias", "vdd", "vss"]
    );
    let sources_bytes = std::fs::read(&sources).expect("sources");
    let written = IntentSources::decode_from_slice(&sources_bytes)
        .expect("a binary ledare.procedural.IntentSources");
    let given: Vec<&str> = written
        .intents
        .iter()
        .map(|sourced| sourced.source.as_str())
        .collect();
    assert_eq!(given.len(), 37, "{given:?}");
    assert_eq!(given[0], "precise_match");
    assert_eq!(given[36], "CommonCentroid");

    // Prepending `symbol(...)` before `ports(...)` shifts line numbers in
    // `Declarations` (changing `Declarations`'s bytes), yet `script_circuit`
    // must produce byte-identical `circuit.binpb`, `images.binpb`, and
    // `sources.binpb`.
    let reads_source = std::fs::read_to_string(runfile(&runfiles, "--reads")).expect("read script");
    let shifted_script = temporary.join("with_symbol_before.schi.star");
    std::fs::write(
        &shifted_script,
        format!(
            "symbol(box(\n\
                 left = [port(\"inp\"), port(\"inn\"), port(\"bias\")],\n\
                 right = [port(\"outp\"), port(\"outn\")],\n\
                 top = [port(\"vdd\")],\n\
                 bottom = [port(\"vss\")],\n\
                 label = \"DIFF\",\n\
             ))\n\n\
             {reads_source}"
        ),
    )
    .expect("write shifted script");
    let shifted_reads = temporary.join("shifted_reads.binpb");
    let shifted_symbol = temporary.join("shifted_symbol.binpb");
    let shifted_declared = run(
        &runfile(&runfiles, "--script_declarations"),
        &[
            format!("--script={}", shifted_script.display()),
            "--name=blocks/fixture/fixture.schi.star".to_string(),
            format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
            "--message=ledare.procedural_test.ProceduralTestParameters".to_string(),
            format!("--parameters={}", runfile(&runfiles, "--parameters")),
            format!("--child=left={}", runfile(&runfiles, "--left")),
            format!("--child=right={}", runfile(&runfiles, "--right")),
            format!("--output={}", shifted_reads.display()),
            format!("--symbol={}", shifted_symbol.display()),
        ],
    );
    assert_eq!(
        shifted_declared.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&shifted_declared.stdout),
        String::from_utf8_lossy(&shifted_declared.stderr),
    );
    assert_ne!(
        std::fs::read(&shifted_reads).expect("shifted declarations"),
        std::fs::read(&reads).expect("baseline declarations"),
        "prepending symbol(...) must shift source spans in Declarations"
    );
    let decoded_symbol =
        Symbol::decode_from_slice(&std::fs::read(&shifted_symbol).expect("shifted symbol"))
            .expect("a binary ledare.schematic.Symbol");
    assert_eq!(decoded_symbol.pins.len(), 7);
    assert_eq!(decoded_symbol.texts[0].text, "DIFF");

    let shifted_outputs = temporary.join("shifted_outputs");
    std::fs::create_dir_all(&shifted_outputs).expect("shifted output directory");
    let shifted_sources = shifted_outputs.join("sources.binpb");
    let shifted_bindings = shifted_outputs.join("bindings.binpb");
    let shifted_finished = run(
        &finish,
        &arguments(
            &runfiles,
            &shifted_reads,
            "--reads",
            &shifted_outputs,
            &["--script"],
            &[
                format!("--script={}", shifted_script.display()),
                format!("--sources={}", shifted_sources.display()),
                format!("--bindings={}", shifted_bindings.display()),
            ],
        ),
    );
    assert_eq!(
        shifted_finished.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&shifted_finished.stderr)
    );
    assert_eq!(
        std::fs::read(shifted_outputs.join("circuit.binpb")).expect("shifted circuit"),
        circuit,
        "prepending symbol(...) must keep finished Package bytes identical"
    );
    assert_eq!(
        std::fs::read(shifted_outputs.join("images.binpb")).expect("shifted images"),
        images_bytes,
        "prepending symbol(...) must keep finished NetImages bytes identical"
    );
    assert_eq!(
        std::fs::read(&shifted_sources).expect("shifted sources"),
        sources_bytes,
        "prepending symbol(...) must keep finished IntentSources bytes identical"
    );
    assert_eq!(
        std::fs::read(&shifted_bindings).expect("shifted bindings"),
        bindings_bytes,
        "prepending symbol(...) and comments/whitespace must keep SchematicBindings bytes identical"
    );

    for name in [
        "circuit.binpb",
        "images.binpb",
        "sources.binpb",
        "bindings.binpb",
    ] {
        std::fs::remove_file(outputs.join(name)).expect("an output removed");
    }

    // A script that the finish refuses, at its place in the script.
    let fails = temporary.join("fails.binpb");
    declare(&runfiles, "--fails", &fails);
    let refused = run(
        &finish,
        &arguments(&runfiles, &fails, "--fails", &outputs, &[], &[]),
    );
    let out = String::from_utf8_lossy(&refused.stdout);
    assert_eq!(refused.status.code(), Some(1), "{out}");
    assert_eq!(
        out,
        "blocks/fixture/fixture.schi.star:8:1: sky130A has no capacitor class 'mimm' (mim)\n\
         capacitor(\"C1\", \"mimm\", a = net(\"a\"), b = net(\"b\"), w = 6000, l = 6000)\n\
         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    );
    assert!(refused.stderr.is_empty(), "{refused:?}");
    assert!(
        wrote_nothing(&outputs),
        "a script that fails writes nothing"
    );

    // Declarations that aren't the host's, and inputs that don't read: a
    // message truncated, which doesn't decode, and a PDK of no grid.
    let caller = PathBuf::from(runfile(&runfiles, "--caller"));
    let truncated = temporary.join("truncated.binpb");
    std::fs::write(&truncated, [0x0a, 0x05, 0x01]).expect("a file written");
    let gridless = temporary.join("gridless.binpb");
    std::fs::write(&gridless, [0x0a, 0x01, b'x']).expect("a file written");
    let latin1 = temporary.join("latin1.schi.star");
    std::fs::write(&latin1, [b'#', 0xb5, b'\n']).expect("a file written");
    for (declarations, skip, extra, says) in [
        (
            &caller,
            vec![],
            vec![],
            "child_not_given.binpb: XD places the child `dac`, which the finish isn't given",
        ),
        (&reads, vec!["--images"], vec![], "--images is required"),
        (
            &reads,
            vec![],
            vec![format!("--circuit={}", outputs.join("again").display())],
            "--circuit is given twice",
        ),
        (
            &reads,
            vec![],
            vec!["--pdk=sky130A".to_string()],
            "--pdk is no flag",
        ),
        (
            &reads,
            vec![],
            vec![format!("--child=left={}", runfile(&runfiles, "--left"))],
            "--child gives the child `left` twice",
        ),
        (
            &reads,
            vec![],
            vec!["--child=left".to_string()],
            "not --child=<field>=",
        ),
        (&truncated, vec![], vec![], "truncated.binpb: "),
        (
            &reads,
            vec!["--pdk-descriptor"],
            vec![format!("--pdk-descriptor={}", gridless.display())],
            "gridless.binpb: ",
        ),
        (
            &reads,
            vec!["--child=right"],
            vec![format!("--child=right={}", truncated.display())],
            "truncated.binpb: ",
        ),
        (
            &reads,
            vec!["--script"],
            vec![format!("--script={}", latin1.display())],
            "latin1.schi.star: ",
        ),
    ] {
        let wrong = run(
            &finish,
            &arguments(&runfiles, declarations, "--reads", &outputs, &skip, &extra),
        );
        let err = String::from_utf8_lossy(&wrong.stderr);
        assert_eq!(wrong.status.code(), Some(2), "{extra:?}: {err}");
        assert!(err.starts_with("script_circuit: "), "{err}");
        assert!(err.contains(says), "{says}: {err}");
        assert!(wrong.stdout.is_empty(), "{wrong:?}");
        assert!(
            wrote_nothing(&outputs),
            "inputs that don't read write nothing"
        );
    }
}
