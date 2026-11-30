// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `stick_steps`: a stick diagram's declarations and
// expansion steps on stick_layout's command line, with Stick's programs as
// stand-ins that record the line given and answer as the test asks.

use super::*;
use buffa::Message;
#[cfg(not(target_os = "macos"))]
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;

/// A new directory of the test's own, `name`, in its temporary directory.
fn directory(name: &str) -> PathBuf {
    let base = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let found = base.join(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).expect("a directory");
    found
}

/// A stand-in for one of Stick's programs, in `at`: it writes the line that
/// it is given into `at`'s `line`, a word a line, prints `at`'s `stdout`
/// and `stderr`, and exits `status`.
fn stand_in(at: &Path, status: i32, stdout: &[u8], stderr: &[u8]) -> PathBuf {
    std::fs::write(at.join("stdout"), stdout).expect("written");
    std::fs::write(at.join("stderr"), stderr).expect("written");
    let program = at.join("program");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}/line'\ncat '{0}/stdout'\ncat '{0}/stderr' >&2\n\
             exit {status}\n",
            at.display()
        ),
    )
    .expect("written");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("made");
    program
}

/// The line that the stand-in in `at` was given.
fn given(at: &Path) -> Vec<String> {
    std::fs::read_to_string(at.join("line"))
        .expect("a line")
        .lines()
        .map(str::to_string)
        .collect()
}

/// A command line of `step`, the flags that every step requires, of the
/// variant's files in `at`, its parameters' text with its header, the
/// diagram's flags, then `more`.
fn line(at: &Path, step: &str, more: &[String]) -> Vec<OsString> {
    let text = at.join("parameters.txtpb");
    std::fs::write(&text, "# proto-message: ledare.P\nx: 1\n").expect("written");
    let mut words = vec![
        step.to_string(),
        "--block=//b:block".to_string(),
        "--variant=v".to_string(),
        "--pdk=gf180mcuD".to_string(),
        "--descriptors=d.binpb".to_string(),
        "--pdks=gf180mcuD,sky130A".to_string(),
        format!("--parameters-text={}", text.display()),
        "--parameters=p.binpb".to_string(),
        "--circuit-in=c.binpb".to_string(),
        "--pdk-descriptor=pdk.binpb".to_string(),
        "--diagram=block.stk".to_string(),
        "--pdk-descriptors=pdks.binpb".to_string(),
        "--images=i.binpb".to_string(),
    ];
    words.extend(more.iter().cloned());
    words.into_iter().map(OsString::from).collect()
}

/// `argv` run: its status, its stdout and its stderr.
fn ran(argv: &[OsString]) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(argv, &mut out, &mut err);
    (
        status,
        String::from_utf8(out).expect("UTF-8"),
        String::from_utf8(err).expect("UTF-8"),
    )
}

/// stick_layout's banner of `step`, of the diagram block.stk, before
/// `words`.
fn banner_of(what: &str, step: &str, words: &str) -> String {
    format!(
        "The layout of //b:block on gf180mcuD can't be drawn from {what} (step {step}): nothing \
         that reads the layout can be built until it can.\n{words}\n"
    )
}

fn part(at: &Path, name: &str) -> PathBuf {
    let path = at.join(format!("{name}.part.binpb"));
    std::fs::write(
        &path,
        Part {
            name: name.to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .expect("written");
    path
}

#[test]
fn a_command_line_refused_by_the_parser_prints_usage() {
    let at = directory("usage");
    let mut argv = line(&at, "declarations", &[]);
    argv[0] = "sketch".into();
    let (status, out, err) = ran(&argv);
    assert_eq!((status, out.as_str()), (2, ""));
    assert_eq!(
        err,
        format!(
            "{}stick_layout: error: unknown step \"sketch\": expected declarations, expand, draw\n",
            stick_arguments::USAGE
        )
    );
    // Raw non-UTF-8 bytes in unknown options, values, or steps produce lossy
    // U+FFFD rather than surrogate escapes.
    let mut bad_flag = line(&at, "declarations", &[]);
    bad_flag.push(OsString::from_vec(b"--\xff".to_vec()));
    let (status, out, err) = ran(&bad_flag);
    assert_eq!((status, out.as_str()), (2, ""));
    assert!(err.contains("unexpected option \"--\u{fffd}\""), "{err}");
    assert!(!err.contains("\\udc"), "{err}");

    let mut bad_depth = line(&at, "declarations", &[]);
    bad_depth.push(OsString::from_vec(b"--subcell-depth=\xff".to_vec()));
    let (status, out, err) = ran(&bad_depth);
    assert_eq!((status, out.as_str()), (2, ""));
    assert!(
        err.contains("invalid --subcell-depth \"\u{fffd}\": not UTF-8"),
        "{err}"
    );
    assert!(!err.contains("\\udc"), "{err}");

    // Trailing `--` is refused with exit status 2.
    let (status, out, err) = ran(&line(&at, "declarations", &["--".to_string()]));
    assert_eq!((status, out.as_str()), (2, ""));
    assert!(err.contains("unexpected argument \"--\""), "{err}");
}

#[test]
fn each_refusal_of_runs_is_its_words_in_its_order() {
    let at = directory("refusals");
    let exit = |step: &str, more: &[String]| {
        let (status, _, err) = ran(&line(&at, step, more));
        assert_eq!(status, 1, "{err}");
        err
    };
    assert_eq!(
        exit("draw", &[]),
        "stick_layout draw: the drawing program draws a layout (//ledare/layout/draw:draw), as \
         the build's actions run it\n"
    );
    assert_eq!(
        exit(
            "expand",
            &["--part=p".to_string(), "--subcells=s".to_string()]
        ),
        "stick_layout expand: --part and --subcells: a drawing is a subcell's or the block's own \
         layout's, a subcell's callees given a --callee each\n"
    );
    assert_eq!(
        exit("expand", &["--callee=c".to_string()]),
        "stick_layout expand: --callee without --part: a callee is given to the subcell that \
         calls it\n"
    );
    assert_eq!(
        exit("declarations", &["--script=s.stk.star".to_string()]),
        "stick_layout declarations: a procedural layout's host writes what this step writes of a \
         diagram: give --diagram\n"
    );
    // The diagram's flags, each missing named.
    let (status, _, err) = ran(&line(&at, "expand", &[])[..10]);
    assert_eq!(
        (status, err.as_str()),
        (
            1,
            "stick_layout expand: give --diagram, --pdk-descriptors, --images\n"
        )
    );
    assert_eq!(
        exit("expand", &["--child-cells=//c|c.binpb".to_string()]),
        "stick_layout expand: only `draw` places the children's cells: give --child-cells to it \
         alone\n"
    );
    assert_eq!(
        exit("declarations", &["--part=p".to_string()]),
        "stick_layout declarations: the front end reads the whole diagram, and writes each \
         subcell's part: give --part to `expand` and `draw`\n"
    );
    // What each step requires, once the files are read.
    assert_eq!(
        exit("declarations", &["--output=o".to_string()]),
        "stick_layout declarations: give --stick-declarations, --statements\n"
    );
    assert_eq!(
        exit("expand", &["--rows=r".to_string()]),
        "stick_layout expand: give --stick-expand, --output, --text\n"
    );
    assert_eq!(
        exit(
            "declarations",
            &[
                "--stick-declarations=x".to_string(),
                "--output=o".to_string(),
                "--statements=s".to_string(),
                "--subcells=d".to_string(),
            ]
        ),
        "stick_layout declarations: give --subcells, --parts and --source together\n"
    );
}

#[test]
fn what_the_step_reads_is_refused_with_paths_as_given_and_rust_utf8_errors() {
    let at = directory("reads");
    // A part that doesn't decode: the error names the path as given.
    let undecoded = at.join("undecoded.binpb");
    std::fs::write(&undecoded, b"\xff\xff").expect("written");
    let (status, _, err) = ran(&line(
        &at,
        "expand",
        &[format!("--part={}", undecoded.display())],
    ));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!(
            "stick_steps: {}: DecodeError: Error parsing message with type 'ledare.stick.Part'\n",
            undecoded.display()
        )
    );
    // A derived source's directory of two files: ValueError keeping path as given.
    let source = at.join("source");
    std::fs::create_dir_all(&source).expect("a directory");
    std::fs::write(source.join("layout"), b"").expect("written");
    std::fs::write(source.join("other"), b"").expect("written");
    let mut argv = line(&at, "expand", &[]);
    argv[10] = format!("--diagram={}/", source.display()).into();
    let (status, _, err) = ran(&argv);
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!(
            "stick_steps: {0}/: ValueError: {0}/: the block's own layout's derived source is its \
             one file, not 2\n",
            source.display()
        )
    );
    // Parameters of no header: after the banner.
    let mut argv = line(&at, "expand", &[]);
    let bare = at.join("bare.txtpb");
    std::fs::write(&bare, "x: 1\n").expect("written");
    argv[6] = format!("--parameters-text={}", bare.display()).into();
    let (status, _, err) = ran(&argv);
    assert_eq!(status, 1);
    assert_eq!(
        err,
        banner_of(
            "its stick diagram, block.stk",
            "expand",
            &format!("{} has no `# proto-message:` header", bare.display())
        )
    );
    // Invalid UTF-8 contents are supported on every filesystem. The separate
    // raw-path test covers non-UTF-8 filenames where the filesystem permits them.
    let bad_utf8 = at.join("bad_utf8.txtpb");
    let bad_bytes = [b'a', 0xff, b'b'];
    std::fs::write(&bad_utf8, bad_bytes).expect("written");
    let mut argv = line(&at, "expand", &[]);
    let mut flag_arg = OsString::from("--parameters-text=");
    flag_arg.push(bad_utf8.as_os_str());
    argv[6] = flag_arg;
    let (status, _, err) = ran(&argv);
    let expected_utf8_err = "invalid utf-8 sequence of 1 bytes from index 1";
    assert_eq!(status, 1);
    assert_eq!(
        err,
        banner_of(
            "its stick diagram, block.stk",
            "expand",
            &format!("{}: {expected_utf8_err}", bad_utf8.to_string_lossy())
        )
    );
    assert!(!err.contains("\\udcff"), "{err}");
}

#[test]
fn paths_are_passed_as_given_without_pathlib_normalization_and_parts_copied() {
    let at = directory("declarations");
    let program = stand_in(&at, 0, b"", b"");
    // What the front end would write of the subcells: level 1's `half`.
    let subcells = at.join("subcells");
    std::fs::create_dir_all(subcells.join("level_1/half")).expect("a directory");
    std::fs::write(subcells.join("level_1/half/part.binpb"), b"half").expect("written");
    let parts = at.join("parts");
    let mut argv = line(
        &at,
        "declarations",
        &[
            format!("--stick-declarations={}", program.display()),
            "--output=out//d.binpb".to_string(),
            "--statements=./s.binpb".to_string(),
            "--subcell-depth=002".to_string(),
            format!("--subcells={}", subcells.display()),
            format!("--parts={}", parts.display()),
            "--source=src/".to_string(),
        ],
    );
    // Empty path stays empty rather than becoming ".".
    argv[4] = "--descriptors=".into();
    let (status, out, err) = ran(&argv);
    assert_eq!((status, out.as_str(), err.as_str()), (0, "", ""));
    assert_eq!(
        given(&at),
        vec![
            "--diagram=block.stk".to_string(),
            "--descriptors=".to_string(),
            "--message=ledare.P".to_string(),
            "--pdks=gf180mcuD,sky130A".to_string(),
            "--pdk-descriptors=pdks.binpb".to_string(),
            "--variant=v:gf180mcuD:p.binpb:c.binpb:i.binpb:pdk.binpb".to_string(),
            // Paths are kept as given: no collapsing of `//` or `./`, no
            // stripping of trailing `/`, and `""` is not turned into `"."`.
            "--output=out//d.binpb".to_string(),
            "--statements=./s.binpb".to_string(),
            "--subcell-depth=2".to_string(),
            format!("--subcells={}", subcells.display()),
            "--source=src/".to_string(),
        ]
    );
    assert_eq!(
        std::fs::read(parts.join("level_1/half/part.binpb")).expect("copied"),
        b"half"
    );
    // A copy that is there already ends the step with FileExistsError.
    let (status, _, err) = ran(&line(
        &at,
        "declarations",
        &[
            format!("--stick-declarations={}", program.display()),
            "--output=o".to_string(),
            "--statements=s".to_string(),
            format!("--subcells={}", subcells.display()),
            format!("--parts={}", parts.display()),
            "--source=src".to_string(),
        ],
    ));
    assert_eq!(status, 1);
    assert!(
        err.starts_with(&format!(
            "stick_steps: {0:?}: FileExistsError: [Errno 17] File exists: {0:?}",
            parts.join("level_1/half").display().to_string()
        )),
        "{err}"
    );
}

#[test]
fn file_error_quoting_escapes_quotes_and_newlines() {
    let at = directory("quoting");
    let program = stand_in(&at, 0, b"ok\n", b"");
    let more = [
        format!("--stick-expand={}", program.display()),
        "--rows=r".to_string(),
        "--output=o".to_string(),
        "--text=t".to_string(),
    ];
    // Embedded single quote is unambiguously double-quoted via Debug `{:?}`
    // in both the prefix and the suffix.
    let quoted = at.join("missing'file.txtpb");
    let mut argv = line(&at, "expand", &more);
    argv[6] = format!("--parameters-text={}", quoted.display()).into();
    let (status, _, err) = ran(&argv);
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!(
            "stick_steps: {0:?}: FileNotFoundError: [Errno 2] No such file or directory: {0:?}\n",
            quoted.display().to_string()
        )
    );
    assert_eq!(err.lines().count(), 1, "{err}");
    assert_eq!(err.matches("missing'file.txtpb\"").count(), 2, "{err}");

    // Embedded newline in path is escaped as `\n` in both the prefix and the
    // suffix, so the diagnostic is always a single line.
    let newline_path = at.join("missing\nfile.txtpb");
    let mut argv = line(&at, "expand", &more);
    argv[6] = format!("--parameters-text={}", newline_path.display()).into();
    let (status, _, err) = ran(&argv);
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!(
            "stick_steps: {0:?}: FileNotFoundError: [Errno 2] No such file or directory: {0:?}\n",
            newline_path.display().to_string()
        )
    );
    assert_eq!(err.lines().count(), 1, "{err}");
    assert_eq!(err.matches("missing\\nfile.txtpb\"").count(), 2, "{err}");
}

// macOS filesystems reject the non-UTF-8 filenames this test creates.
#[cfg(not(target_os = "macos"))]
#[test]
fn non_utf8_files_open_by_os_str() {
    let at = directory("non_utf8");
    let program = stand_in(&at, 0, b"ok\n", b"");
    // A valid parameters file whose filename contains a non-UTF-8 byte opens
    // directly by `OsStr` without going through a lossy string.
    let odd_params = at.join(OsStr::from_bytes(b"params_\xff.txtpb"));
    std::fs::write(&odd_params, "# proto-message: ledare.P\nx: 1\n").expect("written");
    // A valid `--part` protobuf whose filename contains a non-UTF-8 byte also
    // opens directly by `OsStr` (not through `to_string_lossy()`).
    let odd_part = at.join(OsStr::from_bytes(b"odd_\xff.part.binpb"));
    std::fs::write(
        &odd_part,
        Part {
            name: "odd_subcell".to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .expect("written");
    let mut argv = line(
        &at,
        "expand",
        &[
            format!("--stick-expand={}", program.display()),
            "--rows=r".to_string(),
            "--output=o".to_string(),
            "--text=t".to_string(),
        ],
    );
    let mut params_flag = OsString::from("--parameters-text=");
    params_flag.push(odd_params.as_os_str());
    argv[6] = params_flag;
    let mut part_flag = OsString::from("--part=");
    part_flag.push(odd_part.as_os_str());
    argv.push(part_flag);
    let (status, out, err) = ran(&argv);
    assert_eq!((status, out.as_str(), err.as_str()), (0, "ok\n", ""));

    // On expansion refusal, the non-UTF-8 part was decoded so its subcell name
    // appears in the banner.
    stand_in(&at, 1, b"odd_subcell:1:1: refused\n", b"");
    let (status, _, err) = ran(&argv);
    assert_eq!(status, 1);
    assert!(
        err.contains("its stick diagram's subcell odd_subcell"),
        "{err}"
    );
    stand_in(&at, 0, b"ok\n", b"");
    argv.pop();

    // A missing non-UTF-8 file path is formatted with lossy U+FFFD (not \udcXX).
    let missing_odd = at.join(OsStr::from_bytes(b"missing_\xff.txtpb"));
    let mut missing_flag = OsString::from("--parameters-text=");
    missing_flag.push(missing_odd.as_os_str());
    argv[6] = missing_flag;
    let (status, _, err) = ran(&argv);
    assert_eq!(status, 1);
    assert!(
        err.contains("missing_\u{fffd}.txtpb"),
        "expected lossy U+FFFD in message: {err}"
    );
    assert!(!err.contains("\\udcff"), "{err}");
}

#[test]
fn non_utf8_data_arguments_are_refused_before_reading_files() {
    let at = directory("non_utf8_data");
    let program = stand_in(&at, 0, b"ok\n", b"");
    // Non-UTF-8 data arguments (labels/names written into outputs) are refused
    // as parsed (exit status 2), both alone and when followed by a later valid
    // value so a valid repeat cannot mask an invalid occurrence.
    for (index, flag_name, valid) in [
        (1, "--block", "//blocks/x:x"),
        (2, "--variant", "default"),
        (3, "--pdk", "sky130A"),
        (5, "--pdks", "sky130A"),
    ] {
        let mut raw = format!("{flag_name}=a").into_bytes();
        raw.push(0x80);
        let expected = format!(
            "{}stick_layout: error: {flag_name} value is not UTF-8\n",
            stick_arguments::USAGE
        );
        for (step, extra) in [
            (
                "expand",
                vec![
                    format!("--stick-expand={}", program.display()),
                    "--rows=r".to_string(),
                    "--output=o".to_string(),
                    "--text=t".to_string(),
                ],
            ),
            (
                "declarations",
                vec![
                    format!("--stick-declarations={}", program.display()),
                    "--output=o".to_string(),
                    "--statements=s".to_string(),
                ],
            ),
        ] {
            let mut bad_argv = line(&at, step, &extra);
            bad_argv[index] = OsString::from_vec(raw.clone());
            let (status, out, err) = ran(&bad_argv);
            assert_eq!(
                (status, out.as_str(), err.as_str()),
                (2, "", expected.as_str()),
                "{step} {flag_name} single"
            );
            // Repeat with bad value first, valid value second: must still fail
            // before reaching any file reads.
            bad_argv.push(OsString::from(format!("{flag_name}={valid}")));
            let (status, out, err) = ran(&bad_argv);
            assert_eq!(
                (status, out.as_str(), err.as_str()),
                (2, "", expected.as_str()),
                "{step} {flag_name} bad-first"
            );
        }
    }
}

#[test]
fn a_diagram_that_the_front_end_refuses_is_its_diagnostics_after_the_banner() {
    let at = directory("front_end_refuses");
    let program = stand_in(&at, 1, b"block.stk:3:1: no such row\r\n\n  ", b"ignored");
    let (status, _, err) = ran(&line(
        &at,
        "declarations",
        &[
            format!("--stick-declarations={}", program.display()),
            "--output=o".to_string(),
            "--statements=s".to_string(),
        ],
    ));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        banner_of(
            "its stick diagram, block.stk",
            "declarations",
            "//b:block: its stick diagram fails in the variant:\nblock.stk:3:1: no such row"
        )
    );
}

#[test]
fn the_expansion_is_run_on_diagrams_line_its_output_printed_or_its_refusal_said() {
    let at = directory("expand");
    let held = part(&at, "held");
    let program = stand_in(&at, 0, b"unpaired:\r\n  a\r", b"");
    let more = [
        format!("--stick-expand={}", program.display()),
        "--rows=r.binpb".to_string(),
        "--output=e.binpb".to_string(),
        "--text=e.txt".to_string(),
        format!("--part={}", held.display()),
        "--callee=a.binpb".to_string(),
        "--callee=b.binpb".to_string(),
    ];
    let (status, out, err) = ran(&line(&at, "expand", &more));
    assert_eq!(
        (status, out.as_str(), err.as_str()),
        (0, "unpaired:\n  a\n", "")
    );
    assert_eq!(
        given(&at)[6..],
        [
            "--rows=r.binpb",
            "--output=e.binpb",
            "--text=e.txt",
            &format!("--part={}", held.display()),
            "--callee=a.binpb",
            "--callee=b.binpb",
        ]
    );
    // A subcell's refused, by its part's name.
    stand_in(&at, 1, b"held:2:5: refused\n", b"");
    let (status, _, err) = ran(&line(&at, "expand", &more));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        banner_of(
            "its stick diagram's subcell held",
            "expand",
            "//b:block: Stick's expansion refuses its diagram's subcell held on the rows \
             placed:\nheld:2:5: refused"
        )
    );
}

#[test]
fn a_program_that_ends_otherwise_is_a_fault_of_ledares_with_its_stderr() {
    let at = directory("faulted");
    let program = stand_in(&at, 2, b"", b"thread panicked\n");
    let more = [
        format!("--stick-expand={}", program.display()),
        "--rows=r".to_string(),
        "--output=o".to_string(),
        "--text=t".to_string(),
    ];
    let (status, _, err) = ran(&line(&at, "expand", &more));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        "stick_steps: RuntimeError: program on block.stk: thread panicked\n\n"
    );
    // Output of no UTF-8: Rust's `Utf8Error` wording, after the banner.
    let bad_bytes = [b'a', 0xff, b'b'];
    stand_in(&at, 0, &bad_bytes, b"");
    let (status, _, err) = ran(&line(&at, "expand", &more));
    let expected_utf8_err = "invalid utf-8 sequence of 1 bytes from index 1";
    assert_eq!(status, 1);
    assert_eq!(
        err,
        banner_of("its stick diagram, block.stk", "expand", expected_utf8_err)
    );
    // A program that isn't there: FileNotFoundError naming the path as given.
    let missing = at.join("missing");
    let (status, _, err) = ran(&line(
        &at,
        "expand",
        &[
            format!("--stick-expand={}", missing.display()),
            "--rows=r".to_string(),
            "--output=o".to_string(),
            "--text=t".to_string(),
        ],
    ));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!(
            "stick_steps: {0:?}: FileNotFoundError: [Errno 2] No such file or directory: {0:?}\n",
            missing.display().to_string()
        )
    );
}

#[test]
fn subcell_depth_is_parsed_as_standard_signed_ascii_i64_on_every_occurrence() {
    let at = directory("int_cli");
    let program = stand_in(&at, 0, b"", b"");
    let base = [
        format!("--stick-declarations={}", program.display()),
        "--output=o".to_string(),
        "--statements=s".to_string(),
    ];
    let many_zeros = format!("{}2", "0".repeat(5000));
    for (given_val, expected) in [
        ("2", "2"),
        ("+3", "3"),
        ("-0", "0"),
        ("007", "7"),
        ("-12", "-12"),
        ("9223372036854775807", "9223372036854775807"),
        ("-9223372036854775808", "-9223372036854775808"),
        (many_zeros.as_str(), "2"),
    ] {
        let mut more = base.to_vec();
        more.push(format!("--subcell-depth={given_val}"));
        let (status, out, err) = ran(&line(&at, "declarations", &more));
        assert_eq!(
            (status, out.as_str(), err.as_str()),
            (0, "", ""),
            "{given_val}"
        );
        assert!(
            given(&at).contains(&format!("--subcell-depth={expected}")),
            "{given_val}: {:?}",
            given(&at)
        );
    }
    // Repeated valid `--subcell-depth` keeps the last value.
    let mut repeated_valid = base.to_vec();
    repeated_valid.push("--subcell-depth=1".to_string());
    repeated_valid.push("--subcell-depth=2".to_string());
    let (status, out, err) = ran(&line(&at, "declarations", &repeated_valid));
    assert_eq!((status, out.as_str(), err.as_str()), (0, "", ""));
    assert!(given(&at).contains(&"--subcell-depth=2".to_string()));

    // PEP 515 underscores, whitespace, Unicode `Nd` digits, empty, and non-ints
    // are refused with exit status 2 — both alone and when followed by a later
    // valid `--subcell-depth=2`.
    for rejected in ["1_000", " 2 ", "\u{663}", "0_2", "", "two"] {
        for more in [
            vec![format!("--subcell-depth={rejected}")],
            vec![
                format!("--subcell-depth={rejected}"),
                "--subcell-depth=2".to_string(),
            ],
        ] {
            let (status, out, err) = ran(&line(&at, "declarations", &more));
            assert_eq!((status, out.as_str()), (2, ""), "{more:?}: {err}");
            assert!(err.contains("invalid --subcell-depth"), "{more:?}: {err}");
        }
    }
    // Values out of range for `i64` are refused as out of range.
    for overflow in ["9223372036854775808", "-9223372036854775809"] {
        let (status, out, err) = ran(&line(
            &at,
            "declarations",
            &[format!("--subcell-depth={overflow}")],
        ));
        assert_eq!((status, out.as_str()), (2, ""), "{overflow}: {err}");
        assert!(err.contains("out of range"), "{overflow}: {err}");
    }
    // Space-separated `--subcell-depth 2` and abbreviations are refused (status 2).
    let (status, out, err) = ran(&line(
        &at,
        "declarations",
        &["--subcell-depth".to_string(), "2".to_string()],
    ));
    assert_eq!((status, out.as_str()), (2, ""), "{err}");
    assert!(
        err.contains("--subcell-depth requires --subcell-depth=<value>"),
        "{err}"
    );

    let (status, out, err) = ran(&line(&at, "declarations", &["--subcell-de=2".to_string()]));
    assert_eq!((status, out.as_str()), (2, ""), "{err}");
    assert!(err.contains("unexpected option \"--subcell-de\""), "{err}");
}

/// The environment `pairs` gives, each variable's value.
fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let pairs: Vec<(String, OsString)> = pairs
        .iter()
        .map(|(name, value)| (name.to_string(), OsString::from(value)))
        .collect();
    move |name: &str| {
        pairs
            .iter()
            .find(|(given, _)| given == name)
            .map(|(_, value)| value.clone())
    }
}

/// `argv` run in the environment `env`: its status, its stdout and its
/// stderr.
fn ran_in(argv: &[OsString], env: &dyn Fn(&str) -> Option<OsString>) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run_with(argv, env, &mut out, &mut err);
    (
        status,
        String::from_utf8(out).expect("UTF-8"),
        String::from_utf8(err).expect("UTF-8"),
    )
}

#[test]
fn non_ascii_output_is_always_read_as_utf8_regardless_of_locale() {
    let at = directory("encoding");
    let program = stand_in(&at, 0, "é\n".as_bytes(), b"");
    let more = [
        format!("--stick-expand={}", program.display()),
        "--rows=r".to_string(),
        "--output=o".to_string(),
        "--text=t".to_string(),
    ];
    for env in [
        env_of(&[]),
        env_of(&[("LC_ALL", "de_DE.ISO-8859-1")]),
        env_of(&[("LC_ALL", "C")]),
        env_of(&[("LANG", "en_US.UTF-8")]),
        env_of(&[("PYTHONUTF8", "0"), ("LC_ALL", "de_DE.ISO-8859-1")]),
    ] {
        let (status, out, err) = ran_in(&line(&at, "expand", &more), &env);
        assert_eq!((status, out.as_str(), err.as_str()), (0, "é\n", ""));
    }
}

// macOS filesystems reject the non-UTF-8 directory names used for this ordering.
#[cfg(not(target_os = "macos"))]
#[test]
fn parts_are_copied_in_os_str_file_name_order() {
    // On Unix, `OsStr` orders raw bytes: `\x80` (0x80) comes before `"é"`
    // (`\xc3\xa9`), the opposite of CPython's surrogate-escape code-point
    // order (`U+00E9` < `U+DC80`). Pre-creating `parts/level_1/\x80` makes
    // `\x80` fail with `FileExistsError` before `"é"` is copied.
    let at = directory("copy_order");
    let program = stand_in(&at, 0, b"", b"");
    let subcells = at.join("subcells");
    let odd = OsString::from_vec(b"\x80".to_vec());
    for name in [OsString::from("é"), odd.clone()] {
        let dir = subcells.join("level_1").join(&name);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join("part.binpb"), b"part").expect("written");
    }
    let parts = at.join("parts");
    std::fs::create_dir_all(parts.join("level_1").join(&odd)).expect("a directory");
    let (status, _, err) = ran(&line(
        &at,
        "declarations",
        &[
            format!("--stick-declarations={}", program.display()),
            "--output=o".to_string(),
            "--statements=s".to_string(),
            format!("--subcells={}", subcells.display()),
            format!("--parts={}", parts.display()),
            "--source=src".to_string(),
        ],
    ));
    assert_eq!(status, 1);
    assert!(err.contains("FileExistsError"), "{err}");
    assert!(err.contains('\u{fffd}'), "{err}");
    assert!(!err.contains("\\udc80"), "{err}");
    assert!(!parts.join("level_1").join("é").exists());
}

#[test]
fn subcells_that_cant_be_searched_are_their_permission_error() {
    let at = directory("copy_denied");
    let program = stand_in(&at, 0, b"", b"");
    let subcells = at.join("subcells");
    std::fs::create_dir_all(subcells.join("level_1")).expect("a directory");
    std::fs::set_permissions(&subcells, std::fs::Permissions::from_mode(0o600)).expect("made");
    let (status, _, err) = ran(&line(
        &at,
        "declarations",
        &[
            format!("--stick-declarations={}", program.display()),
            "--output=o".to_string(),
            "--statements=s".to_string(),
            format!("--subcells={}", subcells.display()),
            format!("--parts={}", at.join("parts").display()),
            "--source=src".to_string(),
        ],
    ));
    std::fs::set_permissions(&subcells, std::fs::Permissions::from_mode(0o700)).expect("made");
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!(
            "stick_steps: {0:?}: PermissionError: [Errno 13] Permission denied: {0:?}\n",
            subcells.join("level_1").display().to_string()
        )
    );
}

#[test]
fn a_part_of_no_name_names_no_subcell_in_the_expansions_refusal() {
    let at = directory("unnamed_part");
    let program = stand_in(&at, 1, b"refused\n", b"");
    let empty = at.join("empty.binpb");
    std::fs::write(&empty, b"").expect("written");
    let (status, _, err) = ran(&line(
        &at,
        "expand",
        &[
            format!("--stick-expand={}", program.display()),
            "--rows=r".to_string(),
            "--output=o".to_string(),
            "--text=t".to_string(),
            format!("--part={}", empty.display()),
        ],
    ));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        banner_of(
            "its stick diagram's subcell ",
            "expand",
            "//b:block: Stick's expansion refuses its diagram on the rows placed:\nrefused"
        )
    );
}

/// The program itself, built, run on `argv` with `stdin` given and
/// `env` added, its stdout to `stdout`.
fn program_run(
    argv: &[OsString],
    stdin: &[u8],
    env: &[(&str, &str)],
    stdout: std::process::Stdio,
) -> std::process::Output {
    use std::io::Write as _;
    let mut child = std::process::Command::new(std::env::var_os("STICK_STEPS").expect("given"))
        .args(argv)
        .envs(env.iter().copied())
        .stdin(std::process::Stdio::piped())
        .stdout(stdout)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("started");
    child
        .stdin
        .take()
        .expect("piped")
        .write_all(stdin)
        .expect("given");
    child.wait_with_output().expect("ended")
}

#[test]
fn stick_s_program_reads_the_steps_stdin() {
    let at = directory("stdin");
    let program = at.join("cat");
    std::fs::write(&program, "#!/bin/sh\ncat\n").expect("written");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("made");
    let output = program_run(
        &line(
            &at,
            "expand",
            &[
                format!("--stick-expand={}", program.display()),
                "--rows=r".to_string(),
                "--output=o".to_string(),
                "--text=t".to_string(),
            ],
        ),
        b"from stdin\n",
        &[],
        std::process::Stdio::piped(),
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, b"from stdin\n");
}

// /dev/full is Linux's device; the injected Full writer below runs on every host.
#[cfg(target_os = "linux")]
#[test]
fn a_stdout_that_cant_be_written_exits_one_without_python_shutdown() {
    let at = directory("full");
    let program = stand_in(&at, 0, b"printed\n", b"");
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("opened");
    let output = program_run(
        &line(
            &at,
            "expand",
            &[
                format!("--stick-expand={}", program.display()),
                "--rows=r".to_string(),
                "--output=o".to_string(),
                "--text=t".to_string(),
            ],
        ),
        b"",
        &[],
        std::process::Stdio::from(full),
    );
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("stick_steps: "), "{stderr}");
    assert!(!stderr.contains("TextIOWrapper"), "{stderr}");
}

#[test]
fn the_digits_limit_of_the_environment_is_ignored_and_overflow_refused() {
    let at = directory("digits");
    let program = stand_in(&at, 0, b"", b"");
    // A 5001-digit leading-zero value parses to 2 even under
    // PYTHONINTMAXSTRDIGITS=640 or an invalid PYTHONINTMAXSTRDIGITS=12.
    let padded_two = format!("--subcell-depth={}2", "0".repeat(5000));
    for limit in ["640", "12"] {
        let output = program_run(
            &line(
                &at,
                "declarations",
                &[
                    format!("--stick-declarations={}", program.display()),
                    "--output=o".to_string(),
                    "--statements=s".to_string(),
                    padded_two.clone(),
                ],
            ),
            b"",
            &[("PYTHONINTMAXSTRDIGITS", limit)],
            std::process::Stdio::piped(),
        );
        assert_eq!(
            output.status.code(),
            Some(0),
            "limit={limit}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(given(&at).contains(&"--subcell-depth=2".to_string()));
    }
    // A value exceeding i64 is refused as out of range (exit 2).
    let overflow = format!("--subcell-depth={}", "1".repeat(641));
    let output = program_run(
        &line(&at, "declarations", &[overflow]),
        b"",
        &[("PYTHONINTMAXSTRDIGITS", "0")],
        std::process::Stdio::piped(),
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("out of range"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn python_variables_that_change_text_io_are_ignored_at_startup() {
    let at = directory("text_io");
    let program = stand_in(&at, 0, "aé\n".as_bytes(), b"");
    let argv = line(
        &at,
        "expand",
        &[
            format!("--stick-expand={}", program.display()),
            "--rows=r".to_string(),
            "--output=o".to_string(),
            "--text=t".to_string(),
        ],
    );
    for (name, value) in [
        ("PYTHONUTF8", "0"),
        ("PYTHONUTF8", "2"),
        ("PYTHONINTMAXSTRDIGITS", "12"),
        ("PYTHONIOENCODING", "ascii"),
        ("PYTHONIOENCODING", "latin-1:surrogateescape"),
        ("PYTHONIOENCODING", "utf-8-sig"),
        ("PYTHONIOENCODING", "U8:bogus"),
        ("PYTHONCOERCECLOCALE", "warn"),
        ("PYTHONUNBUFFERED", "1"),
        ("LC_ALL", "de_DE.ISO-8859-1"),
    ] {
        let (status, out, err) = ran_in(&argv, &env_of(&[(name, value)]));
        assert_eq!(
            (status, out.as_str(), err.as_str()),
            (0, "aé\n", ""),
            "{name}={value}"
        );
    }
    // Non-UTF-8 PYTHONIOENCODING is ignored too.
    let odd_env =
        |name: &str| (name == "PYTHONIOENCODING").then(|| OsString::from_vec(b"utf\xff8".to_vec()));
    let (status, out, err) = ran_in(&argv, &odd_env);
    assert_eq!((status, out.as_str(), err.as_str()), (0, "aé\n", ""));

    // Real binary ignores all of them together.
    let output = program_run(
        &argv,
        b"",
        &[
            ("PYTHONUTF8", "2"),
            ("PYTHONINTMAXSTRDIGITS", "12"),
            ("PYTHONIOENCODING", "ascii"),
            ("PYTHONCOERCECLOCALE", "warn"),
            ("PYTHONUNBUFFERED", "1"),
            ("LC_ALL", "C"),
        ],
        std::process::Stdio::piped(),
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, "aé\n".as_bytes());
}

/// A stdout that can't be written, as /dev/full can't.
struct Full;

impl std::io::Write for Full {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from_raw_os_error(28))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::from_raw_os_error(28))
    }
}

#[test]
fn stdout_write_error_exits_one_whether_pythonunbuffered_is_set_or_not() {
    let at = directory("unbuffered");
    let program = stand_in(&at, 0, b"printed\n", b"");
    let argv = line(
        &at,
        "expand",
        &[
            format!("--stick-expand={}", program.display()),
            "--rows=r".to_string(),
            "--output=o".to_string(),
            "--text=t".to_string(),
        ],
    );
    for env in [env_of(&[("PYTHONUNBUFFERED", "1")]), env_of(&[])] {
        let mut err = Vec::new();
        assert_eq!(run_with(&argv, &env, &mut Full, &mut err), 1);
        let said = String::from_utf8_lossy(&err);
        assert!(said.starts_with("stick_steps: "), "{said}");
        assert!(!said.contains("TextIOWrapper"), "{said}");
    }
}
