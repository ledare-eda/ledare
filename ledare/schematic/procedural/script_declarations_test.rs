// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs `script_declarations` on a fixture that reads, which writes its
//! declarations and exits 0; on one that fails, which writes nothing, prints
//! its error at its place on stdout and exits 1; and with inputs that don't
//! read, which it says on stderr, exiting 2.

#[cfg(unix)]
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Barrier;

use buffa::Message;
use declarations_rust_proto::ledare::procedural::Declarations;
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

/// The program's arguments for `script`, with `extra` after them, and
/// without those whose flag `skip` names.
fn arguments(
    runfiles: &runfiles::Runfiles,
    script: &str,
    output: &Path,
    skip: &[&str],
    extra: &[String],
) -> Vec<String> {
    let file = |flag: &str| runfile(runfiles, flag);
    let mut arguments = vec![
        format!("--script={}", file(script)),
        "--name=blocks/fixture/every_word.schi.star".to_string(),
        format!("--descriptors={}", file("--descriptors")),
        "--message=ledare.procedural_test.ProceduralTestParameters".to_string(),
        format!("--parameters={}", file("--parameters")),
        format!("--child=left={}", file("--left")),
        format!("--child=right={}", file("--right")),
        format!("--output={}", output.display()),
    ];
    arguments.retain(|argument| !skip.iter().any(|flag| argument.starts_with(flag)));
    arguments.extend(extra.iter().cloned());
    arguments
}

fn run(runfiles: &runfiles::Runfiles, arguments: &[String]) -> Output {
    Command::new(runfile(runfiles, "--script_declarations"))
        .args(arguments)
        .output()
        .expect("script_declarations runs")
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
    assert_eq!(declarations.script, "blocks/fixture/every_word.schi.star");
    assert_eq!(declarations.ports.len(), 9);
    assert_eq!(declarations.port_groups.len(), 1);
    assert_eq!(declarations.port_groups[0].name, "clocks");
    assert!(declarations.port_groups[0].place.as_option().is_some());
    assert_eq!(
        declarations.ports[3]
            .port
            .as_option()
            .expect("clk port")
            .group,
        "clocks"
    );
    assert_eq!(
        declarations.ports[4]
            .port
            .as_option()
            .expect("clkb port")
            .group,
        "clocks"
    );
    assert_eq!(declarations.parts.len(), 10);
    assert_eq!(declarations.intents.len(), 33);
    std::fs::remove_file(&output).expect("the declarations removed");

    // With `--symbol`, writes the default box Symbol beside the declarations.
    let symbol_out = directory.join("symbol.binpb");
    let with_symbol = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &output,
            &[],
            &[format!("--symbol={}", symbol_out.display())],
        ),
    );
    let err = String::from_utf8_lossy(&with_symbol.stderr);
    assert_eq!(with_symbol.status.code(), Some(0), "{err}");
    assert!(with_symbol.stdout.is_empty(), "{with_symbol:?}");
    let symbol = Symbol::decode_from_slice(&std::fs::read(&symbol_out).expect("the symbol"))
        .expect("a binary ledare.schematic.Symbol");
    assert_eq!(symbol.pins.len(), 9);
    assert!(symbol.r#box.as_option().is_some());
    std::fs::remove_file(&output).expect("the declarations removed");
    std::fs::remove_file(&symbol_out).expect("the symbol removed");

    // A missing parent directory for `--symbol` must fail with exit 2 and
    // leave `--output` uncreated (no partial write).
    let atomic_out = directory.join("atomic_decl.binpb");
    let missing_symbol = directory.join("no_such_dir").join("symbol.binpb");
    let bad_dir = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &atomic_out,
            &[],
            &[format!("--symbol={}", missing_symbol.display())],
        ),
    );
    assert_eq!(
        bad_dir.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&bad_dir.stderr)
    );
    assert!(!atomic_out.exists(), "must not partially write --output");

    // `--symbol` pointing to an existing directory must exit 2 without
    // creating a new `--output` or modifying a pre-existing `--output`.
    let existing_dir = directory.join("symbol_is_a_dir");
    std::fs::create_dir(&existing_dir).expect("create dir");
    let dir_fresh = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &atomic_out,
            &[],
            &[format!("--symbol={}", existing_dir.display())],
        ),
    );
    let dir_fresh_err = String::from_utf8_lossy(&dir_fresh.stderr);
    assert_eq!(dir_fresh.status.code(), Some(2), "{dir_fresh_err}");
    assert!(
        dir_fresh_err.contains("directory"),
        "expected directory error, got:\n{dir_fresh_err}"
    );
    assert!(
        !atomic_out.exists(),
        "must not create --output when --symbol is a directory"
    );

    let sentinel = b"keep-me-intact";
    let preserved_out = directory.join("preserved_decl.binpb");
    std::fs::write(&preserved_out, sentinel).expect("write sentinel");
    let dir_existing = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &preserved_out,
            &[],
            &[format!("--symbol={}", existing_dir.display())],
        ),
    );
    let dir_existing_err = String::from_utf8_lossy(&dir_existing.stderr);
    assert_eq!(dir_existing.status.code(), Some(2), "{dir_existing_err}");
    assert!(
        dir_existing_err.contains("directory"),
        "expected directory error, got:\n{dir_existing_err}"
    );
    assert_eq!(
        std::fs::read(&preserved_out).expect("sentinel still readable"),
        sentinel,
        "must not overwrite existing --output when --symbol is a directory"
    );

    // Passing the same path (fresh, pre-existing, relative `./` alias, or
    // symlink alias) for `--output` and `--symbol` must exit 2 without
    // creating or clobbering either file.
    let dup_target = directory.join("dup_out.binpb");
    let dup_new = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &dup_target,
            &[],
            &[format!("--symbol={}", dup_target.display())],
        ),
    );
    let dup_new_err = String::from_utf8_lossy(&dup_new.stderr);
    assert_eq!(dup_new.status.code(), Some(2), "{dup_new_err}");
    assert!(
        dup_new_err.contains("given more than once"),
        "expected duplicate-destination error, got:\n{dup_new_err}"
    );
    assert!(!dup_target.exists(), "must not write colliding outputs");

    let dup_exist = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &preserved_out,
            &[],
            &[format!("--symbol={}", preserved_out.display())],
        ),
    );
    let dup_exist_err = String::from_utf8_lossy(&dup_exist.stderr);
    assert_eq!(dup_exist.status.code(), Some(2), "{dup_exist_err}");
    assert!(
        dup_exist_err.contains("given more than once"),
        "expected duplicate-destination error, got:\n{dup_exist_err}"
    );
    assert_eq!(
        std::fs::read(&preserved_out).expect("sentinel preserved on same path"),
        sentinel
    );

    let rel_alias = directory.join(".").join("preserved_decl.binpb");
    let rel_run = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &preserved_out,
            &[],
            &[format!("--symbol={}", rel_alias.display())],
        ),
    );
    let rel_err = String::from_utf8_lossy(&rel_run.stderr);
    assert_eq!(rel_run.status.code(), Some(2), "{rel_err}");
    assert!(
        rel_err.contains("given more than once"),
        "expected duplicate-destination error for relative alias, got:\n{rel_err}"
    );
    assert_eq!(
        std::fs::read(&preserved_out).expect("sentinel preserved on relative alias"),
        sentinel
    );

    // A path ending in `/.` must be refused rather than normalized onto the
    // existing file.
    let dot_target = format!("{}/.", preserved_out.display());
    let dot_run = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &preserved_out,
            &["--output"],
            &[format!("--output={dot_target}")],
        ),
    );
    assert_eq!(
        dot_run.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&dot_run.stderr)
    );
    assert_eq!(
        std::fs::read(&preserved_out).expect("sentinel preserved after /. target"),
        sentinel
    );

    #[cfg(unix)]
    {
        // Directory-symlink alias and file-symlink alias between `--output`
        // and `--symbol` must both be refused without clobbering either.
        let dir_alias = directory.join("dir_alias");
        std::os::unix::fs::symlink(&directory, &dir_alias).expect("create dir symlink");
        let via_dir_alias = dir_alias.join("preserved_decl.binpb");
        let dir_alias_run = run(
            &runfiles,
            &arguments(
                &runfiles,
                "--reads",
                &preserved_out,
                &[],
                &[format!("--symbol={}", via_dir_alias.display())],
            ),
        );
        let dir_alias_err = String::from_utf8_lossy(&dir_alias_run.stderr);
        assert_eq!(dir_alias_run.status.code(), Some(2), "{dir_alias_err}");
        assert!(
            dir_alias_err.contains("given more than once"),
            "expected duplicate-destination error for dir symlink alias, got:\n{dir_alias_err}"
        );
        assert_eq!(
            std::fs::read(&preserved_out).expect("sentinel preserved after dir symlink alias"),
            sentinel
        );

        let file_alias = directory.join("file_alias.binpb");
        std::os::unix::fs::symlink(&preserved_out, &file_alias).expect("create file symlink");
        let file_alias_run = run(
            &runfiles,
            &arguments(
                &runfiles,
                "--reads",
                &preserved_out,
                &[],
                &[format!("--symbol={}", file_alias.display())],
            ),
        );
        let file_alias_err = String::from_utf8_lossy(&file_alias_run.stderr);
        assert_eq!(file_alias_run.status.code(), Some(2), "{file_alias_err}");
        assert!(
            file_alias_err.contains("given more than once"),
            "expected duplicate-destination error for file symlink alias, got:\n{file_alias_err}"
        );
        assert_eq!(
            std::fs::read(&preserved_out).expect("sentinel preserved after file symlink alias"),
            sentinel
        );
        assert!(
            std::fs::symlink_metadata(&file_alias)
                .expect("file symlink preserved")
                .file_type()
                .is_symlink(),
            "file symlink must remain intact"
        );

        // Dangling symlink `--output=dangling_alias.binpb -> real_target.binpb`
        // paired with `--symbol=real_target.binpb` must be refused as a
        // duplicate destination without touching the symlink or creating
        // `real_target.binpb`.
        let real_target = directory.join("real_target.binpb");
        let dangling_alias = directory.join("dangling_alias.binpb");
        std::os::unix::fs::symlink(&real_target, &dangling_alias).expect("create dangling symlink");
        let dangling_run = run(
            &runfiles,
            &arguments(
                &runfiles,
                "--reads",
                &dangling_alias,
                &[],
                &[format!("--symbol={}", real_target.display())],
            ),
        );
        let dangling_err = String::from_utf8_lossy(&dangling_run.stderr);
        assert_eq!(dangling_run.status.code(), Some(2), "{dangling_err}");
        assert!(
            dangling_err.contains("given more than once"),
            "expected duplicate-destination error for dangling symlink alias, got:\n{dangling_err}"
        );
        assert!(
            std::fs::symlink_metadata(&dangling_alias)
                .expect("dangling symlink preserved")
                .file_type()
                .is_symlink(),
            "dangling symlink must remain intact"
        );
        assert!(
            !real_target.exists(),
            "must not create dangling symlink target on duplicate failure"
        );

        // Symlink loop must fail cleanly with exit 2 and leave symlinks intact.
        let loop_a = directory.join("loop_a.binpb");
        let loop_b = directory.join("loop_b.binpb");
        std::os::unix::fs::symlink(&loop_b, &loop_a).expect("create loop_a");
        std::os::unix::fs::symlink(&loop_a, &loop_b).expect("create loop_b");
        let loop_run = run(
            &runfiles,
            &arguments(&runfiles, "--reads", &loop_a, &[], &[]),
        );
        let loop_err = String::from_utf8_lossy(&loop_run.stderr);
        assert_eq!(loop_run.status.code(), Some(2), "{loop_err}");
        assert!(
            loop_err.contains("symbolic links"),
            "expected symlink-loop error, got:\n{loop_err}"
        );
        assert!(
            std::fs::symlink_metadata(&loop_a)
                .expect("loop_a preserved")
                .file_type()
                .is_symlink()
        );

        // Single `--output=link.binpb -> target.binpb` must follow the symlink:
        // updating `target.binpb` (both when pre-existing and when initially
        // dangling) while keeping `link.binpb` as a symlink.
        let live_target = directory.join("live_target.binpb");
        let live_link = directory.join("live_link.binpb");
        std::fs::write(&live_target, b"old-target").expect("write old target");
        std::os::unix::fs::symlink(&live_target, &live_link).expect("create live symlink");
        let live_run = run(
            &runfiles,
            &arguments(&runfiles, "--reads", &live_link, &[], &[]),
        );
        let live_err = String::from_utf8_lossy(&live_run.stderr);
        assert_eq!(live_run.status.code(), Some(0), "{live_err}");
        assert!(
            std::fs::symlink_metadata(&live_link)
                .expect("live link remains a symlink")
                .file_type()
                .is_symlink(),
            "writing through a symlink must keep the symlink intact"
        );
        let live_decl = Declarations::decode_from_slice(
            &std::fs::read(&live_target).expect("live target updated"),
        )
        .expect("valid Declarations written through symlink");
        assert_eq!(live_decl.module, "every_word");

        // Writing through an initially dangling symlink creates the target and
        // preserves the symlink.
        let dangling_ok = run(
            &runfiles,
            &arguments(&runfiles, "--reads", &dangling_alias, &[], &[]),
        );
        let dangling_ok_err = String::from_utf8_lossy(&dangling_ok.stderr);
        assert_eq!(dangling_ok.status.code(), Some(0), "{dangling_ok_err}");
        assert!(
            std::fs::symlink_metadata(&dangling_alias)
                .expect("dangling link remains a symlink")
                .file_type()
                .is_symlink()
        );
        let dangling_decl = Declarations::decode_from_slice(
            &std::fs::read(&real_target).expect("dangling target created"),
        )
        .expect("valid Declarations written through dangling symlink");
        assert_eq!(dangling_decl.module, "every_word");

        // Special files (such as FIFOs) must be rejected for both `--output`
        // and `--symbol` (directly or through a symlink) with exit 2 and left
        // intact.
        let fifo_path = directory.join("special.fifo");
        let mkfifo = Command::new("mkfifo")
            .arg(&fifo_path)
            .status()
            .expect("mkfifo runs");
        assert!(mkfifo.success(), "mkfifo failed");
        let fifo_link = directory.join("fifo_link.binpb");
        std::os::unix::fs::symlink(&fifo_path, &fifo_link).expect("create fifo symlink");

        let fifo_as_output = run(
            &runfiles,
            &arguments(&runfiles, "--reads", &fifo_path, &[], &[]),
        );
        let fifo_out_err = String::from_utf8_lossy(&fifo_as_output.stderr);
        assert_eq!(fifo_as_output.status.code(), Some(2), "{fifo_out_err}");
        assert!(
            fifo_out_err.contains("not a regular file"),
            "expected special-file error for --output FIFO, got:\n{fifo_out_err}"
        );
        assert!(
            std::fs::symlink_metadata(&fifo_path)
                .expect("FIFO preserved after --output refusal")
                .file_type()
                .is_fifo(),
            "FIFO must remain intact"
        );

        let fifo_as_symbol = run(
            &runfiles,
            &arguments(
                &runfiles,
                "--reads",
                &preserved_out,
                &[],
                &[format!("--symbol={}", fifo_path.display())],
            ),
        );
        let fifo_sym_err = String::from_utf8_lossy(&fifo_as_symbol.stderr);
        assert_eq!(fifo_as_symbol.status.code(), Some(2), "{fifo_sym_err}");
        assert!(
            fifo_sym_err.contains("not a regular file"),
            "expected special-file error for --symbol FIFO, got:\n{fifo_sym_err}"
        );
        assert_eq!(
            std::fs::read(&preserved_out).expect("sentinel preserved after --symbol FIFO"),
            sentinel
        );
        assert!(
            std::fs::symlink_metadata(&fifo_path)
                .expect("FIFO preserved after --symbol refusal")
                .file_type()
                .is_fifo()
        );

        let fifo_via_link = run(
            &runfiles,
            &arguments(&runfiles, "--reads", &fifo_link, &[], &[]),
        );
        let fifo_link_err = String::from_utf8_lossy(&fifo_via_link.stderr);
        assert_eq!(fifo_via_link.status.code(), Some(2), "{fifo_link_err}");
        assert!(
            fifo_link_err.contains("not a regular file"),
            "expected special-file error for symlink to FIFO, got:\n{fifo_link_err}"
        );
        assert!(
            std::fs::symlink_metadata(&fifo_link)
                .expect("fifo symlink preserved")
                .file_type()
                .is_symlink()
        );
        assert!(
            std::fs::symlink_metadata(&fifo_path)
                .expect("FIFO preserved after symlink refusal")
                .file_type()
                .is_fifo()
        );

        // Overwriting pre-existing `0o600` outputs (both multi-output and
        // single-output) must update in place, preserving both mode `0o600`
        // and the existing `(dev, ino)` inode.
        let perm_out = directory.join("perm_decl.binpb");
        let perm_sym = directory.join("perm_sym.binpb");
        std::fs::write(&perm_out, b"old-decl").expect("write perm_out");
        std::fs::write(&perm_sym, b"old-sym").expect("write perm_sym");
        std::fs::set_permissions(&perm_out, std::fs::Permissions::from_mode(0o600))
            .expect("chmod perm_out 0600");
        std::fs::set_permissions(&perm_sym, std::fs::Permissions::from_mode(0o600))
            .expect("chmod perm_sym 0600");
        let perm_out_meta = std::fs::metadata(&perm_out).expect("perm_out initial meta");
        let perm_sym_meta = std::fs::metadata(&perm_sym).expect("perm_sym initial meta");
        let perm_out_id = (perm_out_meta.dev(), perm_out_meta.ino());
        let perm_sym_id = (perm_sym_meta.dev(), perm_sym_meta.ino());

        let perm_multi = run(
            &runfiles,
            &arguments(
                &runfiles,
                "--reads",
                &perm_out,
                &[],
                &[format!("--symbol={}", perm_sym.display())],
            ),
        );
        assert_eq!(
            perm_multi.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&perm_multi.stderr)
        );
        let after_out = std::fs::metadata(&perm_out).expect("perm_out metadata");
        let after_sym = std::fs::metadata(&perm_sym).expect("perm_sym metadata");
        assert_eq!(
            after_out.permissions().mode() & 0o777,
            0o600,
            "multi-output overwrite must preserve --output mode 0600"
        );
        assert_eq!(
            (after_out.dev(), after_out.ino()),
            perm_out_id,
            "multi-output overwrite must update --output inode in place"
        );
        assert_eq!(
            after_sym.permissions().mode() & 0o777,
            0o600,
            "multi-output overwrite must preserve --symbol mode 0600"
        );
        assert_eq!(
            (after_sym.dev(), after_sym.ino()),
            perm_sym_id,
            "multi-output overwrite must update --symbol inode in place"
        );
        assert_eq!(
            Declarations::decode_from_slice(&std::fs::read(&perm_out).expect("read perm_out"))
                .expect("decode perm_out")
                .module,
            "every_word"
        );
        assert_eq!(
            Symbol::decode_from_slice(&std::fs::read(&perm_sym).expect("read perm_sym"))
                .expect("decode perm_sym")
                .pins
                .len(),
            9
        );

        let perm_single = run(
            &runfiles,
            &arguments(&runfiles, "--reads", &perm_out, &[], &[]),
        );
        assert_eq!(
            perm_single.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&perm_single.stderr)
        );
        let after_single =
            std::fs::metadata(&perm_out).expect("perm_out metadata after single overwrite");
        assert_eq!(
            after_single.permissions().mode() & 0o777,
            0o600,
            "single-output overwrite must preserve --output mode 0600"
        );
        assert_eq!(
            (after_single.dev(), after_single.ino()),
            perm_out_id,
            "single-output overwrite must update --output inode in place"
        );

        // Read-only `0o444` files must not be bypassed via rename: both
        // multi-output (where `--symbol` is `0o444` and `--output` is
        // writable) and single-output (`--output` is `0o444`) must fail with
        // exit 2 and leave every file untouched.
        let ro_out = directory.join("ro_decl.binpb");
        let ro_sym = directory.join("ro_sym.binpb");
        std::fs::write(&ro_out, sentinel).expect("write ro_out");
        std::fs::write(&ro_sym, b"readonly-symbol").expect("write ro_sym");
        std::fs::set_permissions(&ro_sym, std::fs::Permissions::from_mode(0o444))
            .expect("chmod ro_sym 0444");
        if std::fs::OpenOptions::new()
            .write(true)
            .open(&ro_sym)
            .is_err()
        {
            let ro_multi = run(
                &runfiles,
                &arguments(
                    &runfiles,
                    "--reads",
                    &ro_out,
                    &[],
                    &[format!("--symbol={}", ro_sym.display())],
                ),
            );
            assert_eq!(
                ro_multi.status.code(),
                Some(2),
                "stderr: {}",
                String::from_utf8_lossy(&ro_multi.stderr)
            );
            assert_eq!(
                std::fs::read(&ro_out).expect("ro_out preserved"),
                sentinel,
                "writable --output must stay untouched when --symbol is read-only"
            );
            assert_eq!(
                std::fs::read(&ro_sym).expect("ro_sym preserved"),
                b"readonly-symbol"
            );

            let ro_single = run(
                &runfiles,
                &arguments(&runfiles, "--reads", &ro_sym, &[], &[]),
            );
            assert_eq!(
                ro_single.status.code(),
                Some(2),
                "stderr: {}",
                String::from_utf8_lossy(&ro_single.stderr)
            );
            assert_eq!(
                std::fs::read(&ro_sym).expect("ro_sym preserved after single run"),
                b"readonly-symbol"
            );
        }
        let _ = std::fs::set_permissions(&ro_sym, std::fs::Permissions::from_mode(0o600));
    }

    // Concurrent invocations writing two distinct valid scripts to the same
    // `--output` and `--symbol` (both fresh and pre-existing) are serialized by
    // parent-directory `File::lock()`: both succeed cleanly and never leave a
    // mismatched `(declarations, symbol)` pair or drop a pre-existing file.
    let alpha_script = directory.join("alpha.schi.star");
    std::fs::write(
        &alpha_script,
        "ports([inp(\"a\"), out(\"y\"), ground(\"vss\")])\n\
         resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"y\"), body = net(\"vss\"), l = 2000)\n\
         symbol(box(left = [port(\"a\")], right = [port(\"y\")], bottom = [port(\"vss\")], label = \"ALPHA\"))\n",
    )
    .expect("write alpha script");
    let beta_script = directory.join("beta.schi.star");
    std::fs::write(
        &beta_script,
        "ports([inp(\"a\"), out(\"y\"), ground(\"vss\")])\n\
         resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"y\"), body = net(\"vss\"), l = 4000)\n\
         symbol(box(left = [port(\"a\")], right = [port(\"y\")], bottom = [port(\"vss\")], label = \"BETA\"))\n",
    )
    .expect("write beta script");

    let conc_dir = directory.join("concurrent");
    std::fs::create_dir(&conc_dir).expect("create concurrent dir");
    let conc_decl = conc_dir.join("shared_decl.binpb");
    let conc_sym = conc_dir.join("shared_sym.binpb");
    let bin = runfile(&runfiles, "--script_declarations");
    let desc = runfile(&runfiles, "--descriptors");
    let params = runfile(&runfiles, "--parameters");
    let left_child = runfile(&runfiles, "--left");
    let right_child = runfile(&runfiles, "--right");

    let make_conc_args = |script: &Path, name: &str, out: &Path, sym: &Path| -> Vec<String> {
        vec![
            format!("--script={}", script.display()),
            format!("--name={name}"),
            format!("--descriptors={desc}"),
            "--message=ledare.procedural_test.ProceduralTestParameters".to_string(),
            format!("--parameters={params}"),
            format!("--child=left={left_child}"),
            format!("--child=right={right_child}"),
            format!("--output={}", out.display()),
            format!("--symbol={}", sym.display()),
        ]
    };

    for round in 0..8 {
        let alpha_args = make_conc_args(
            &alpha_script,
            "blocks/alpha/alpha.schi.star",
            &conc_decl,
            &conc_sym,
        );
        let beta_args = make_conc_args(
            &beta_script,
            "blocks/beta/beta.schi.star",
            &conc_decl,
            &conc_sym,
        );
        let barrier = Barrier::new(2);
        let (out_a, out_b) = std::thread::scope(|scope| {
            let ta = scope.spawn(|| {
                barrier.wait();
                Command::new(&bin)
                    .args(&alpha_args)
                    .output()
                    .expect("alpha runs")
            });
            let tb = scope.spawn(|| {
                barrier.wait();
                Command::new(&bin)
                    .args(&beta_args)
                    .output()
                    .expect("beta runs")
            });
            (
                ta.join().expect("alpha join"),
                tb.join().expect("beta join"),
            )
        });
        assert_eq!(
            out_a.status.code(),
            Some(0),
            "round {round} alpha stderr: {}",
            String::from_utf8_lossy(&out_a.stderr)
        );
        assert_eq!(
            out_b.status.code(),
            Some(0),
            "round {round} beta stderr: {}",
            String::from_utf8_lossy(&out_b.stderr)
        );
        let decl = Declarations::decode_from_slice(
            &std::fs::read(&conc_decl).expect("concurrent decl readable"),
        )
        .expect("concurrent decl decodes");
        let sym =
            Symbol::decode_from_slice(&std::fs::read(&conc_sym).expect("concurrent sym readable"))
                .expect("concurrent sym decodes");
        let label = sym.texts.first().map(|t| t.text.as_str());
        assert!(
            (decl.module == "alpha" && label == Some("ALPHA"))
                || (decl.module == "beta" && label == Some("BETA")),
            "round {round}: mismatched concurrent pair: module={} label={label:?}",
            decl.module
        );
    }

    // Multi-directory sorted lock ordering: two concurrent invocations targeting
    // `(dir_a, dir_b)` and `(dir_b, dir_a)` must never deadlock.
    let dir_a = directory.join("lock_dir_a");
    let dir_b = directory.join("lock_dir_b");
    std::fs::create_dir(&dir_a).expect("create dir_a");
    std::fs::create_dir(&dir_b).expect("create dir_b");
    for round in 0..4 {
        let ab_args = make_conc_args(
            &alpha_script,
            "blocks/alpha/alpha.schi.star",
            &dir_a.join("a_decl.binpb"),
            &dir_b.join("a_sym.binpb"),
        );
        let ba_args = make_conc_args(
            &beta_script,
            "blocks/beta/beta.schi.star",
            &dir_b.join("b_decl.binpb"),
            &dir_a.join("b_sym.binpb"),
        );
        let barrier = Barrier::new(2);
        let (out_ab, out_ba) = std::thread::scope(|scope| {
            let t1 = scope.spawn(|| {
                barrier.wait();
                Command::new(&bin).args(&ab_args).output().expect("ab runs")
            });
            let t2 = scope.spawn(|| {
                barrier.wait();
                Command::new(&bin).args(&ba_args).output().expect("ba runs")
            });
            (t1.join().expect("ab join"), t2.join().expect("ba join"))
        });
        assert_eq!(
            out_ab.status.code(),
            Some(0),
            "multi-dir round {round} ab stderr: {}",
            String::from_utf8_lossy(&out_ab.stderr)
        );
        assert_eq!(
            out_ba.status.code(),
            Some(0),
            "multi-dir round {round} ba stderr: {}",
            String::from_utf8_lossy(&out_ba.stderr)
        );
    }

    // Disjoint-directory hardlinks to the same existing `(declarations, symbol)`
    // inodes must serialize cleanly via level-2 file locks (sorted by `(dev, ino)`),
    // never mixing pairs or replacing the shared inodes.
    #[cfg(unix)]
    {
        let hl_dir_a = directory.join("hl_dir_a");
        let hl_dir_b = directory.join("hl_dir_b");
        let hl_dir_c = directory.join("hl_dir_c");
        let hl_dir_d = directory.join("hl_dir_d");
        for dir in [&hl_dir_a, &hl_dir_b, &hl_dir_c, &hl_dir_d] {
            std::fs::create_dir(dir).expect("create hardlink test dir");
        }
        let hl_a_out = hl_dir_a.join("out_link.binpb");
        let hl_b_sym = hl_dir_b.join("sym_link.binpb");
        let hl_c_out = hl_dir_c.join("out_link.binpb");
        let hl_d_sym = hl_dir_d.join("sym_link.binpb");
        std::fs::write(&hl_a_out, b"init-decl").expect("write init decl");
        std::fs::write(&hl_b_sym, b"init-sym").expect("write init sym");
        std::fs::hard_link(&hl_a_out, &hl_c_out).expect("hardlink decl");
        std::fs::hard_link(&hl_b_sym, &hl_d_sym).expect("hardlink sym");
        let out_meta = std::fs::metadata(&hl_a_out).expect("hl out meta");
        let sym_meta = std::fs::metadata(&hl_b_sym).expect("hl sym meta");
        let out_id = (out_meta.dev(), out_meta.ino());
        let sym_id = (sym_meta.dev(), sym_meta.ino());

        for round in 0..8 {
            let alpha_args = make_conc_args(
                &alpha_script,
                "blocks/alpha/alpha.schi.star",
                &hl_a_out,
                &hl_b_sym,
            );
            let beta_args = make_conc_args(
                &beta_script,
                "blocks/beta/beta.schi.star",
                &hl_c_out,
                &hl_d_sym,
            );
            let barrier = Barrier::new(2);
            let (out_a, out_b) = std::thread::scope(|scope| {
                let ta = scope.spawn(|| {
                    barrier.wait();
                    Command::new(&bin)
                        .args(&alpha_args)
                        .output()
                        .expect("hardlink alpha runs")
                });
                let tb = scope.spawn(|| {
                    barrier.wait();
                    Command::new(&bin)
                        .args(&beta_args)
                        .output()
                        .expect("hardlink beta runs")
                });
                (
                    ta.join().expect("hardlink alpha join"),
                    tb.join().expect("hardlink beta join"),
                )
            });
            assert_eq!(
                out_a.status.code(),
                Some(0),
                "hardlink round {round} alpha stderr: {}",
                String::from_utf8_lossy(&out_a.stderr)
            );
            assert_eq!(
                out_b.status.code(),
                Some(0),
                "hardlink round {round} beta stderr: {}",
                String::from_utf8_lossy(&out_b.stderr)
            );
            let after_out = std::fs::metadata(&hl_a_out).expect("hl out after");
            let after_sym = std::fs::metadata(&hl_b_sym).expect("hl sym after");
            assert_eq!((after_out.dev(), after_out.ino()), out_id);
            assert_eq!((after_sym.dev(), after_sym.ino()), sym_id);
            let decl = Declarations::decode_from_slice(
                &std::fs::read(&hl_a_out).expect("hardlink decl readable"),
            )
            .expect("hardlink decl decodes");
            let sym = Symbol::decode_from_slice(
                &std::fs::read(&hl_b_sym).expect("hardlink sym readable"),
            )
            .expect("hardlink sym decodes");
            let label = sym.texts.first().map(|t| t.text.as_str());
            assert!(
                (decl.module == "alpha" && label == Some("ALPHA"))
                    || (decl.module == "beta" && label == Some("BETA")),
                "hardlink round {round}: mismatched concurrent pair: module={} label={label:?}",
                decl.module
            );
        }

        // Under a tight `RLIMIT_FSIZE` where `old_bytes` and `--output` fit
        // while `--symbol` exceeds the limit, `script_declarations` must not
        // die on SIGXFSZ or leave `--output` overwritten: it must exit 2 and
        // preserve both pre-existing files cleanly with no stray temp files.
        let fsize_dir = directory.join("fsize_limit");
        std::fs::create_dir(&fsize_dir).expect("create fsize_dir");
        let big_sym_script = directory.join("big_sym.schi.star");
        let mut art_lines = String::new();
        for k in 0..40 {
            art_lines.push_str(&format!(
                "<line x1=\"-1\" y1=\"{y:.2}\" x2=\"1\" y2=\"{y:.2}\" class=\"mark\"/>",
                y = -1.5 + (k as f64) * 0.05
            ));
        }
        std::fs::write(
            &big_sym_script,
            format!(
                "ports([inp(\"a\"), out(\"y\"), ground(\"vss\")])\n\
                 resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"y\"), body = net(\"vss\"), l = 2000)\n\
                 symbol(box(left = [port(\"a\")], right = [port(\"y\")], bottom = [port(\"vss\")], size = (6, 4), art = '{art_lines}'))\n"
            ),
        )
        .expect("write big_sym script");
        let probe_decl = directory.join("big_sym_probe_decl.binpb");
        let probe_sym = directory.join("big_sym_probe_sym.binpb");
        let probe_run = Command::new(&bin)
            .args(make_conc_args(
                &big_sym_script,
                "blocks/big_sym/big_sym.schi.star",
                &probe_decl,
                &probe_sym,
            ))
            .output()
            .expect("probe big_sym runs");
        assert_eq!(
            probe_run.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&probe_run.stderr)
        );
        let decl_len = std::fs::metadata(&probe_decl)
            .expect("probe decl meta")
            .len();
        let sym_len = std::fs::metadata(&probe_sym).expect("probe sym meta").len();
        assert!(
            decl_len + 64 < sym_len,
            "expected symbol ({sym_len}) to exceed declarations ({decl_len})"
        );

        let fsize_out = fsize_dir.join("decl.binpb");
        let fsize_sym = fsize_dir.join("sym.binpb");
        std::fs::write(&fsize_out, sentinel).expect("write fsize_out");
        std::fs::write(&fsize_sym, b"keep-sym").expect("write fsize_sym");
        let fsize_limit = decl_len + 64;
        let mut fsize_cmd = Command::new(&bin);
        fsize_cmd.args(make_conc_args(
            &big_sym_script,
            "blocks/big_sym/big_sym.schi.star",
            &fsize_out,
            &fsize_sym,
        ));
        // SAFETY: after fork this calls only setrlimit on a live C-layout value.
        unsafe {
            fsize_cmd.pre_exec(move || {
                let limit = libc::rlimit {
                    rlim_cur: fsize_limit as libc::rlim_t,
                    rlim_max: fsize_limit as libc::rlim_t,
                };
                if libc::setrlimit(libc::RLIMIT_FSIZE, &limit) == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            });
        }
        let fsize_res = fsize_cmd.output().expect("fsize-limited run executes");
        assert_eq!(
            fsize_res.status.signal(),
            None,
            "must not terminate on SIGXFSZ: {:?}",
            fsize_res.status
        );
        assert_eq!(
            fsize_res.status.code(),
            Some(2),
            "stderr: {}",
            String::from_utf8_lossy(&fsize_res.stderr)
        );
        assert_eq!(
            std::fs::read(&fsize_out).expect("fsize_out preserved"),
            sentinel,
            "existing --output must stay untouched when --symbol exceeds RLIMIT_FSIZE"
        );
        assert_eq!(
            std::fs::read(&fsize_sym).expect("fsize_sym preserved"),
            b"keep-sym"
        );
        let remaining: Vec<_> = std::fs::read_dir(&fsize_dir)
            .expect("read fsize_dir")
            .map(|e| e.expect("dir entry").file_name())
            .collect();
        assert_eq!(
            remaining.len(),
            2,
            "must leave no stray backup/temp files in fsize_dir: {remaining:?}"
        );
    }

    // Verify no empty target files or leftover probe/temp entries remain after
    // multi-output failures, including private-probe-dir case-insensitive
    // alias detection.
    let clean_dir = directory.join("clean_probe_check");
    std::fs::create_dir(&clean_dir).expect("create clean_dir");
    let clean_out = clean_dir.join("new_decl.binpb");
    let clean_missing_sym = clean_dir.join("missing_parent").join("sym.binpb");
    let clean_fail = run(
        &runfiles,
        &arguments(
            &runfiles,
            "--reads",
            &clean_out,
            &[],
            &[format!("--symbol={}", clean_missing_sym.display())],
        ),
    );
    assert_eq!(clean_fail.status.code(), Some(2));
    assert!(
        std::fs::read_dir(&clean_dir)
            .expect("read clean_dir")
            .next()
            .is_none(),
        "failed invocation must leave no target or temp files in clean_dir"
    );

    // On case-insensitive filesystems, Case.binpb and case.binpb must be
    // rejected as duplicate destinations (brand-new and pre-existing) via the
    // private probe dir, leaving no target files or leftover probe dirs.
    let probe_upper = directory.join("CaseProbe_A");
    let probe_lower = directory.join("caseprobe_a");
    std::fs::write(&probe_upper, b"x").expect("probe write");
    let case_insensitive = probe_lower.exists();
    std::fs::remove_file(&probe_upper).expect("probe remove");
    if case_insensitive {
        let upper = clean_dir.join("CaseNew.binpb");
        let lower = clean_dir.join("casenew.binpb");
        let ci_new = run(
            &runfiles,
            &arguments(
                &runfiles,
                "--reads",
                &upper,
                &[],
                &[format!("--symbol={}", lower.display())],
            ),
        );
        let ci_new_err = String::from_utf8_lossy(&ci_new.stderr);
        assert_eq!(ci_new.status.code(), Some(2), "{ci_new_err}");
        assert!(
            ci_new_err.contains("given more than once"),
            "expected duplicate-destination error, got:\n{ci_new_err}"
        );
        assert!(
            std::fs::read_dir(&clean_dir)
                .expect("read clean_dir after case collision")
                .next()
                .is_none(),
            "case-collision failure must leave no target files or probe dirs"
        );

        let upper_exist = directory.join("CaseExist.binpb");
        let lower_exist = directory.join("caseexist.binpb");
        std::fs::write(&upper_exist, sentinel).expect("write existing case file");
        let ci_exist = run(
            &runfiles,
            &arguments(
                &runfiles,
                "--reads",
                &upper_exist,
                &[],
                &[format!("--symbol={}", lower_exist.display())],
            ),
        );
        assert_eq!(ci_exist.status.code(), Some(2));
        assert_eq!(
            std::fs::read(&upper_exist).expect("existing case file untouched"),
            sentinel
        );
    }

    // On macOS, if an existing `--symbol` destination is immutable (`uchg`),
    // the failed rename must roll back so an existing `--output` is untouched.
    #[cfg(target_os = "macos")]
    {
        let rb_out = directory.join("rollback_decl.binpb");
        let rb_sym = directory.join("rollback_symbol.binpb");
        std::fs::write(&rb_out, sentinel).expect("write rollback sentinel");
        std::fs::write(&rb_sym, b"locked-symbol").expect("write locked symbol");
        let locked = Command::new("chflags")
            .arg("uchg")
            .arg(&rb_sym)
            .status()
            .is_ok_and(|s| s.success());
        if locked {
            let rb_run = run(
                &runfiles,
                &arguments(
                    &runfiles,
                    "--reads",
                    &rb_out,
                    &[],
                    &[format!("--symbol={}", rb_sym.display())],
                ),
            );
            let _ = Command::new("chflags").arg("nouchg").arg(&rb_sym).status();
            assert_eq!(
                rb_run.status.code(),
                Some(2),
                "stderr: {}",
                String::from_utf8_lossy(&rb_run.stderr)
            );
            assert_eq!(
                std::fs::read(&rb_out).expect("rollback --output readable"),
                sentinel,
                "existing --output must be rolled back when --symbol cannot be replaced"
            );
            assert_eq!(
                std::fs::read(&rb_sym).expect("locked --symbol readable"),
                b"locked-symbol"
            );
        }
    }

    // A script that fails, under the name that places give, writes neither
    // declarations nor symbol.
    let mut fails_arguments = arguments(
        &runfiles,
        "--fails",
        &output,
        &["--name"],
        &[format!("--symbol={}", symbol_out.display())],
    );
    fails_arguments.push("--name=blocks/x/x.schi.star".to_string());
    let fails = run(&runfiles, &fails_arguments);
    let out = String::from_utf8_lossy(&fails.stdout);
    assert_eq!(fails.status.code(), Some(1), "{out}");
    assert!(
        out.starts_with(
            "blocks/x/x.schi.star:10:5: the net `tpo` joins one connection, `a` of `C3`, and a net that is no \
             port joins two connections at least; the nearest of the module's nets is `top`. A connection left \
             open is `no_connect()`.\n"
        ),
        "{out}"
    );
    assert!(
        out.contains("blocks/x/x.schi.star:15:1: called here\n"),
        "{out}"
    );
    assert!(!output.exists(), "a script that fails writes nothing");
    assert!(!symbol_out.exists(), "a script that fails writes no symbol");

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
            vec!["--message=ledare.procedural_test.Nothing".to_string()],
            "the descriptor set has no ledare.procedural_test.Nothing",
        ),
        (
            vec![],
            vec![
                format!("--symbol={}", directory.join("s1.binpb").display()),
                format!("--symbol={}", directory.join("s2.binpb").display()),
            ],
            "--symbol is given twice",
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
            vec!["--child=right"],
            vec![format!("--child=right={}", truncated.display())],
            "truncated.binpb: ",
        ),
        (
            vec!["--child=right"],
            vec![format!("--child=right={}", empty.display())],
            "the child `right`'s package has no module \"\", its top",
        ),
        (
            vec![],
            vec![format!("--child=left={}", runfile(&runfiles, "--left"))],
            "--child gives the child `left` twice",
        ),
        (
            vec!["--name"],
            vec!["--name=blocks/x/3x.schi.star".to_string()],
            "blocks/x/3x.schi.star: `3x` is no module's name",
        ),
    ] {
        let wrong = run(
            &runfiles,
            &arguments(&runfiles, "--reads", &output, &skip, &extra),
        );
        let err = String::from_utf8_lossy(&wrong.stderr);
        assert_eq!(wrong.status.code(), Some(2), "{extra:?}: {err}");
        assert!(err.starts_with("script_declarations: "), "{err}");
        assert!(err.contains(says), "{extra:?}: {err}");
        assert!(!output.exists(), "inputs that don't read write nothing");
    }
}
