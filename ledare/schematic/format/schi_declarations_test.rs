// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `schi_declarations` on a fixture that declares, which writes its
//! declarations and exits 0; on one that fails, which writes nothing,
//! prints its errors at their places on stdout and exits 1; and with inputs
//! that don't read, which it says on stderr, exiting 2, as the scripts'
//! host does.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use buffa::Message;
use declarations_rust_proto::ledare::procedural::Declarations;
use schematic_format::{Scene, Symbol};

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
    assert_eq!(declarations.port_groups.len(), 1);
    assert_eq!(declarations.port_groups[0].name, "clocks");
    assert!(declarations.port_groups[0].place.as_option().is_some());
    assert_eq!(
        declarations.ports[4]
            .port
            .as_option()
            .expect("clk port")
            .group,
        "clocks"
    );
    assert_eq!(
        declarations.ports[5]
            .port
            .as_option()
            .expect("clkb port")
            .group,
        "clocks"
    );
    assert_eq!(declarations.parts.len(), 10);
    assert_eq!(declarations.intents.len(), 38);
    std::fs::remove_file(&output).expect("the declarations removed");

    // Geometry file with --scene and --symbol writes all three protos, exits 0,
    // and reports non-fatal style notes to stderr.
    let geom_file = directory.join("styled.schi");
    std::fs::write(
        &geom_file,
        r#"schematic(
    ports = [
        inp("a", at = (4, 10)),
        out("y", at = (18, 14)),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "M1": nmos("core", w = 1000, l = 500, at = (10, 10), flip = True, turn = 180),
        "R1": resistor("poly_high", l = 5000, at = (10, 18)),
    },
    wires = [
        wire(net("a"), [port("a"), term("M1.g")]),
        wire(net("y"), [term("M1.d"), term("R1.a")]),
        wire(net("y"), [(10, 14), port("y")]),
    ],
    labels = [
        label(net("vdd"), at = term("M1.s")),
        label(net("vss"), at = term("M1.b")),
        label(net("vss"), at = term("R1.b")),
        label(net("vss"), at = term("R1.body")),
    ],
)
"#,
    )
    .expect("write styled.schi");
    let scene_out = directory.join("styled_scene.binpb");
    let symbol_out = directory.join("styled_symbol.binpb");
    let geom_args = vec![
        format!("--script={}", geom_file.display()),
        "--name=blocks/styled/styled.schi".to_string(),
        format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
        "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
        format!("--parameters={}", runfile(&runfiles, "--parameters")),
        format!("--output={}", output.display()),
        format!("--scene={}", scene_out.display()),
        format!("--symbol={}", symbol_out.display()),
    ];
    let geom_run = run(&runfiles, &geom_args);
    let geom_err = String::from_utf8_lossy(&geom_run.stderr);
    let geom_stdout = String::from_utf8_lossy(&geom_run.stdout);
    assert_eq!(
        geom_run.status.code(),
        Some(0),
        "stdout:\n{geom_stdout}\nstderr:\n{geom_err}"
    );
    assert!(
        geom_err.contains("note [CURRENT_FLOW] blocks/styled/styled.schi:"),
        "expected non-fatal CURRENT_FLOW style note on stderr, got:\n{geom_err}"
    );
    let scene = Scene::decode_from_slice(&std::fs::read(&scene_out).expect("scene written"))
        .expect("decode Scene");
    assert_eq!(scene.parts.len(), 2);
    assert!(!scene.notes.is_empty());
    let symbol = Symbol::decode_from_slice(&std::fs::read(&symbol_out).expect("symbol written"))
        .expect("decode Symbol");
    assert_eq!(symbol.pins.len(), 4);
    std::fs::remove_file(&output).expect("remove output");

    // A missing parent directory for --scene must fail with exit 2 and leave
    // --output and --symbol uncreated (no partial writes).
    let atomic_out = directory.join("atomic_decl.binpb");
    let atomic_symbol = directory.join("atomic_symbol.binpb");
    let missing_scene = directory.join("no_such_dir").join("scene.binpb");
    let bad_dir_args = vec![
        format!("--script={}", geom_file.display()),
        "--name=blocks/styled/styled.schi".to_string(),
        format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
        "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
        format!("--parameters={}", runfile(&runfiles, "--parameters")),
        format!("--output={}", atomic_out.display()),
        format!("--scene={}", missing_scene.display()),
        format!("--symbol={}", atomic_symbol.display()),
    ];
    let bad_dir = run(&runfiles, &bad_dir_args);
    let bad_dir_err = String::from_utf8_lossy(&bad_dir.stderr);
    assert_eq!(bad_dir.status.code(), Some(2), "{bad_dir_err}");
    assert!(!atomic_out.exists(), "must not partially write --output");
    assert!(!atomic_symbol.exists(), "must not partially write --symbol");

    // Duplicate output destinations (--output and --scene pointing to the same
    // file) must be refused cleanly with exit 2 and write nothing.
    let dup_target = directory.join("dup_out.binpb");
    let dup_args = vec![
        format!("--script={}", geom_file.display()),
        "--name=blocks/styled/styled.schi".to_string(),
        format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
        "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
        format!("--parameters={}", runfile(&runfiles, "--parameters")),
        format!("--output={}", dup_target.display()),
        format!("--scene={}", dup_target.display()),
    ];
    let dup_run = run(&runfiles, &dup_args);
    let dup_err = String::from_utf8_lossy(&dup_run.stderr);
    assert_eq!(dup_run.status.code(), Some(2), "{dup_err}");
    assert!(
        dup_err.contains("given more than once"),
        "expected duplicate-destination error, got:\n{dup_err}"
    );
    assert!(!dup_target.exists(), "must not write colliding outputs");

    // Existing --output must remain untouched when --scene points to a directory.
    let sentinel = b"keep-me-intact";
    let preserved_out = directory.join("preserved_decl.binpb");
    let existing_dir = directory.join("scene_is_a_dir");
    std::fs::write(&preserved_out, sentinel).expect("write sentinel");
    std::fs::create_dir(&existing_dir).expect("create dir");
    let dir_target_args = vec![
        format!("--script={}", geom_file.display()),
        "--name=blocks/styled/styled.schi".to_string(),
        format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
        "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
        format!("--parameters={}", runfile(&runfiles, "--parameters")),
        format!("--output={}", preserved_out.display()),
        format!("--scene={}", existing_dir.display()),
    ];
    let dir_run = run(&runfiles, &dir_target_args);
    let dir_err = String::from_utf8_lossy(&dir_run.stderr);
    assert_eq!(dir_run.status.code(), Some(2), "{dir_err}");
    assert!(
        dir_err.contains("directory"),
        "expected directory error, got:\n{dir_err}"
    );
    assert_eq!(
        std::fs::read(&preserved_out).expect("sentinel still readable"),
        sentinel,
        "must not overwrite existing --output when --scene is a directory"
    );

    // A path ending in `/.` (e.g. `existing.binpb/.`) must be refused rather
    // than normalized to `existing.binpb` and overwriting the existing file.
    let dot_target = format!("{}/.", preserved_out.display());
    let dot_args = vec![
        format!("--script={}", geom_file.display()),
        "--name=blocks/styled/styled.schi".to_string(),
        format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
        "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
        format!("--parameters={}", runfile(&runfiles, "--parameters")),
        format!("--output={dot_target}"),
    ];
    let dot_run = run(&runfiles, &dot_args);
    assert_eq!(
        dot_run.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&dot_run.stderr)
    );
    assert_eq!(
        std::fs::read(&preserved_out).expect("existing file preserved after /. target"),
        sentinel
    );

    // A symlink to a directory as --output with --scene inside it must be
    // rejected upfront without replacing the symlink or leaving an empty
    // reservation inside the directory.
    #[cfg(unix)]
    {
        let alias = directory.join("dir_alias");
        std::os::unix::fs::symlink(&existing_dir, &alias).expect("create dir symlink");
        let alias_scene = alias.join("scene.binpb");
        let alias_args = vec![
            format!("--script={}", geom_file.display()),
            "--name=blocks/styled/styled.schi".to_string(),
            format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
            "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
            format!("--parameters={}", runfile(&runfiles, "--parameters")),
            format!("--output={}", alias.display()),
            format!("--scene={}", alias_scene.display()),
        ];
        let alias_run = run(&runfiles, &alias_args);
        let alias_err = String::from_utf8_lossy(&alias_run.stderr);
        assert_eq!(alias_run.status.code(), Some(2), "{alias_err}");
        assert!(
            std::fs::symlink_metadata(&alias)
                .expect("symlink preserved")
                .file_type()
                .is_symlink(),
            "symlink to directory must remain intact"
        );
        assert!(
            !existing_dir.join("scene.binpb").exists(),
            "must not leave an empty reserved scene file inside the directory"
        );
    }

    // On case-insensitive filesystems, Case.binpb and case.binpb must be
    // rejected as duplicate destinations (both when brand-new and when
    // pre-existing), leaving neither written nor modified.
    let probe_upper = directory.join("CaseProbe_A");
    let probe_lower = directory.join("caseprobe_a");
    std::fs::write(&probe_upper, b"x").expect("probe write");
    let case_insensitive = probe_lower.exists();
    std::fs::remove_file(&probe_upper).expect("probe remove");
    if case_insensitive {
        let upper = directory.join("CaseNew.binpb");
        let lower = directory.join("casenew.binpb");
        let ci_new_args = vec![
            format!("--script={}", geom_file.display()),
            "--name=blocks/styled/styled.schi".to_string(),
            format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
            "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
            format!("--parameters={}", runfile(&runfiles, "--parameters")),
            format!("--output={}", upper.display()),
            format!("--scene={}", lower.display()),
        ];
        let ci_new = run(&runfiles, &ci_new_args);
        assert_eq!(ci_new.status.code(), Some(2));
        assert!(
            !upper.exists(),
            "must not leave reserved case-colliding file"
        );

        let upper_exist = directory.join("CaseExist.binpb");
        let lower_exist = directory.join("caseexist.binpb");
        std::fs::write(&upper_exist, sentinel).expect("write existing case file");
        let ci_exist_args = vec![
            format!("--script={}", geom_file.display()),
            "--name=blocks/styled/styled.schi".to_string(),
            format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
            "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
            format!("--parameters={}", runfile(&runfiles, "--parameters")),
            format!("--output={}", upper_exist.display()),
            format!("--scene={}", lower_exist.display()),
        ];
        let ci_exist = run(&runfiles, &ci_exist_args);
        assert_eq!(ci_exist.status.code(), Some(2));
        assert_eq!(
            std::fs::read(&upper_exist).expect("existing case file untouched"),
            sentinel
        );
    }

    // On macOS, if an existing --scene destination is immutable (`uchg`), the
    // failed rename must roll back so an existing --output is not overwritten.
    #[cfg(target_os = "macos")]
    {
        let rb_out = directory.join("rollback_decl.binpb");
        let rb_scene = directory.join("rollback_scene.binpb");
        std::fs::write(&rb_out, sentinel).expect("write rollback sentinel");
        std::fs::write(&rb_scene, b"locked-scene").expect("write locked scene");
        let locked = Command::new("chflags")
            .arg("uchg")
            .arg(&rb_scene)
            .status()
            .is_ok_and(|s| s.success());
        if locked {
            let rb_args = vec![
                format!("--script={}", geom_file.display()),
                "--name=blocks/styled/styled.schi".to_string(),
                format!("--descriptors={}", runfile(&runfiles, "--descriptors")),
                "--message=ledare.schematic_format_test.FormatTestParameters".to_string(),
                format!("--parameters={}", runfile(&runfiles, "--parameters")),
                format!("--output={}", rb_out.display()),
                format!("--scene={}", rb_scene.display()),
            ];
            let rb_run = run(&runfiles, &rb_args);
            let _ = Command::new("chflags")
                .arg("nouchg")
                .arg(&rb_scene)
                .status();
            assert_eq!(
                rb_run.status.code(),
                Some(2),
                "stderr: {}",
                String::from_utf8_lossy(&rb_run.stderr)
            );
            assert_eq!(
                std::fs::read(&rb_out).expect("rollback --output readable"),
                sentinel,
                "existing --output must be rolled back when --scene cannot be replaced"
            );
            assert_eq!(
                std::fs::read(&rb_scene).expect("locked --scene readable"),
                b"locked-scene"
            );
        }
    }

    // A file that fails, under the name that places give.
    let mut fails_arguments = arguments(&runfiles, "--fails", &output, &["--name"], &[]);
    fails_arguments.push("--name=blocks/x/x.schi".to_string());
    let fails = run(&runfiles, &fails_arguments);
    let out = String::from_utf8_lossy(&fails.stdout);
    assert_eq!(fails.status.code(), Some(1), "{out}");
    assert!(
        out.starts_with("blocks/x/x.schi:8:9: port `z` joins no connection: "),
        "{out}"
    );
    assert!(
        out.contains(
            "blocks/x/x.schi:15:9: net `vs` joins one connection, `b` of `M2`, and a net that is no \
             port must join two connections at least; the nearest net is `vss`\n"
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
