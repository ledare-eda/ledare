// Tests of the crate `stick_steps`: a stick diagram's declarations and
// expansion steps on stick_layout's command line, Stick's programs stand-ins
// that record the line that they are given and answer as the test asks,
// each refusal in stick_layout.py's words, as its `main` printed it.

use super::*;
use buffa::Message;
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
fn a_command_line_that_argparse_refused_is_its_usage() {
    let at = directory("usage");
    let mut argv = line(&at, "declarations", &[]);
    argv[0] = "sketch".into();
    let (status, out, err) = ran(&argv);
    assert_eq!((status, out.as_str()), (2, ""));
    assert_eq!(
        err,
        format!(
            "{}stick_layout: error: argument step: invalid choice: 'sketch' (choose from \
             declarations, expand, draw)\n",
            stick_arguments::USAGE
        )
    );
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
fn what_the_step_reads_is_refused_as_the_python_refused_it() {
    let at = directory("reads");
    // A part that doesn't decode: the traceback's class and words.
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
    // A derived source's directory of two files: a ValueError that its
    // handler raised again, so a traceback.
    let source = at.join("source");
    std::fs::create_dir_all(&source).expect("a directory");
    std::fs::write(source.join("layout"), b"").expect("written");
    std::fs::write(source.join("other"), b"").expect("written");
    let mut argv = line(&at, "expand", &[]);
    argv[10] = format!("--diagram={}", source.display()).into();
    let (status, _, err) = ran(&argv);
    assert_eq!(status, 1);
    assert_eq!(
        err,
        format!(
            "stick_steps: {0}: ValueError: {0}: the block's own layout's derived source is its \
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
}

#[test]
fn the_front_end_is_run_on_diagrams_line_and_its_parts_copied_apart() {
    let at = directory("declarations");
    let program = stand_in(&at, 0, b"", b"");
    // What the front end would write of the subcells: level 1's `half`.
    let subcells = at.join("subcells");
    std::fs::create_dir_all(subcells.join("level_1/half")).expect("a directory");
    std::fs::write(subcells.join("level_1/half/part.binpb"), b"half").expect("written");
    let parts = at.join("parts");
    let (status, out, err) = ran(&line(
        &at,
        "declarations",
        &[
            format!("--stick-declarations={}", program.display()),
            "--output=out//d.binpb".to_string(),
            "--statements=./s.binpb".to_string(),
            "--subcell-depth= 0_2 ".to_string(),
            format!("--subcells={}", subcells.display()),
            format!("--parts={}", parts.display()),
            "--source=src/".to_string(),
        ],
    ));
    assert_eq!((status, out.as_str(), err.as_str()), (0, "", ""));
    assert_eq!(
        given(&at),
        vec![
            "--diagram=block.stk".to_string(),
            "--descriptors=d.binpb".to_string(),
            "--message=ledare.P".to_string(),
            "--pdks=gf180mcuD,sky130A".to_string(),
            "--pdk-descriptors=pdks.binpb".to_string(),
            "--variant=v:gf180mcuD:p.binpb:c.binpb:i.binpb:pdk.binpb".to_string(),
            // Each path as `pathlib` writes it, the depth as `int()` read it.
            "--output=out/d.binpb".to_string(),
            "--statements=s.binpb".to_string(),
            "--subcell-depth=2".to_string(),
            format!("--subcells={}", subcells.display()),
            "--source=src".to_string(),
        ]
    );
    assert_eq!(
        std::fs::read(parts.join("level_1/half/part.binpb")).expect("copied"),
        b"half"
    );
    // A copy that is there already ends the step as the Python's ended.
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
            "stick_steps: {0}: FileExistsError: [Errno 17] File exists: '{0}'",
            parts.join("level_1/half").display()
        )),
        "{err}"
    );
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
    // Output of no UTF-8: the UnicodeDecodeError's words, after the banner.
    stand_in(&at, 0, b"a\xffb", b"");
    let (status, _, err) = ran(&line(&at, "expand", &more));
    assert_eq!(status, 1);
    assert_eq!(
        err,
        banner_of(
            "its stick diagram, block.stk",
            "expand",
            "'utf-8' codec can't decode byte 0xff in position 1: invalid start byte"
        )
    );
    // A program that isn't there: the OSError, of its path.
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
            "stick_steps: {0}: FileNotFoundError: [Errno 2] No such file or directory: '{0}'\n",
            missing.display()
        )
    );
}

#[test]
fn an_int_is_written_as_int_read_it() {
    for (given, written) in [
        ("1_000", "1000"),
        (" 2 ", "2"),
        ("+3", "3"),
        ("-0", "0"),
        ("007", "7"),
        ("-12", "-12"),
        ("\u{663}", "3"),
        ("9223372036854775808", "9223372036854775808"),
    ] {
        assert_eq!(int_of(Some(OsStr::new(given))), written, "{given}");
    }
    assert_eq!(int_of(None), "1");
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
fn output_that_python_wouldnt_read_as_utf8_is_refused() {
    // Python reads Stick's output in the locale's encoding but in UTF-8
    // mode: of a locale whose name gives another codeset, refused, where
    // `é` might read otherwise (Sol's review of !1455). Never so in the
    // build's environment, which sets no locale.
    let at = directory("encoding");
    let more = |program: &Path| {
        [
            format!("--stick-expand={}", program.display()),
            "--rows=r".to_string(),
            "--output=o".to_string(),
            "--text=t".to_string(),
        ]
    };
    let program = stand_in(&at, 0, "é\n".as_bytes(), b"");
    let ascii = env_of(&[("LC_ALL", "de_DE.ISO-8859-1")]);
    let (status, out, err) = ran_in(&line(&at, "expand", &more(&program)), &ascii);
    assert_eq!((status, out.as_str()), (1, ""));
    assert!(
        err.starts_with("stick_steps: Stick's output isn't ASCII, and Python would read it as"),
        "{err}"
    );
    // The build's environment, and a C locale that UTF-8 mode takes.
    for env in [
        env_of(&[]),
        env_of(&[("LC_ALL", "C")]),
        env_of(&[("LANG", "en_US.UTF-8")]),
    ] {
        let (status, out, err) = ran_in(&line(&at, "expand", &more(&program)), &env);
        assert_eq!((status, out.as_str(), err.as_str()), (0, "é\n", ""));
    }
    // ASCII, which any of those reads alike.
    let program = stand_in(&at, 0, b"a\n", b"");
    let (status, out, _) = ran_in(&line(&at, "expand", &more(&program)), &ascii);
    assert_eq!((status, out.as_str()), (0, "a\n"));
}

#[test]
fn parts_are_copied_in_the_order_of_their_names_strs() {
    // `sorted` of the str names: `é`, U+00E9, before a byte of no UTF-8,
    // U+DC80; `é` already copied refused before the other is (Sol's review
    // of !1455).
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
    std::fs::create_dir_all(parts.join("level_1").join("é")).expect("a directory");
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
    assert!(!parts.join("level_1").join(odd).exists());
}

#[test]
fn subcells_that_cant_be_searched_are_their_permission_error() {
    // pathlib's `is_dir` of `level_1` raises where the directory can't be
    // searched (Sol's review of !1455).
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
            "stick_steps: {0}: PermissionError: [Errno 13] Permission denied: '{0}'\n",
            subcells.join("level_1").display()
        )
    );
}

#[test]
fn a_part_of_no_name_names_no_subcell_in_the_expansions_refusal() {
    // `f"'s subcell {subcell}" if subcell else ""` (Sol's review of !1455);
    // the banner names the part all the same, as `part is not None`.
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
    // Python's subprocess hands the child its own stdin (Sol's review of
    // !1455): a diagram piped in reads.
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

#[test]
fn a_stdout_that_cant_be_written_ends_as_pythons_shutdown_ends() {
    // The expansion's stdout, buffered until Python's shutdown, which
    // can't flush it: its words and the status 120 (Sol's review of !1455).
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
    assert_eq!(output.status.code(), Some(120));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "Exception ignored in: <_io.TextIOWrapper name='<stdout>' mode='w' encoding='utf-8'>\n\
         OSError: [Errno 28] No space left on device\n"
    );
}

#[test]
fn the_digits_limit_of_the_environment_is_pythons() {
    // PYTHONINTMAXSTRDIGITS=640: a depth of 641 digits refused as argparse
    // refused it; and a limit that Python refuses to start of, its words
    // (Sol's review of !1455).
    let at = directory("digits");
    let depth = format!("--subcell-depth={}", "1".repeat(641));
    let output = program_run(
        &line(&at, "declarations", &[depth]),
        b"",
        &[("PYTHONINTMAXSTRDIGITS", "640")],
        std::process::Stdio::piped(),
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).ends_with(&format!(
        "stick_layout: error: argument --subcell-depth: invalid int value: '{}'\n",
        "1".repeat(641)
    )),);
    let output = program_run(
        &line(&at, "declarations", &[]),
        b"",
        &[("PYTHONINTMAXSTRDIGITS", "12")],
        std::process::Stdio::piped(),
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        python_text::DIGITS_REFUSED
    );
}

#[test]
fn python_variables_that_change_text_io_are_refused_at_startup() {
    // The rule that ends the chase of Python's environment (Sol's re-check
    // of !1455, and the review of !1464): a Python variable whose value
    // changes what Python reads or writes here, refused before the step
    // runs, naming it; one whose value doesn't, or empty, as Python takes
    // it, run, as the build may be given it (`--action_env`).
    let at = directory("text_io");
    let program = stand_in(&at, 0, b"a\n", b"");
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
        // UTF-8 mode off, which reads and writes the locale's encoding.
        ("PYTHONUTF8", "0"),
        // Another codec than UTF-8's, as Python's codecs look it up, with
        // an error handler or none: `utf-8-sig` writes a BOM first, and
        // `utf.8` is no codec's name.
        ("PYTHONIOENCODING", "ascii"),
        ("PYTHONIOENCODING", "latin-1:surrogateescape"),
        ("PYTHONIOENCODING", "utf-8-sig"),
        ("PYTHONIOENCODING", "utf.8:strict"),
        // An error handler that Python doesn't register by default, which
        // its development mode refuses to start of (`PYTHONDEVMODE`).
        ("PYTHONIOENCODING", "U8:bogus"),
        ("PYTHONIOENCODING", ":Strict"),
        // A warning on stderr, where the locale is C, as the build's is.
        ("PYTHONCOERCECLOCALE", "warn"),
    ] {
        let (status, out, err) = ran_in(&argv, &env_of(&[(name, value)]));
        assert_eq!((status, out.as_str()), (1, ""), "{name}={value}");
        assert_eq!(
            err,
            format!(
                "stick_steps: the environment sets {name}={value}, which changes how Python \
                 reads or writes text, and which this program doesn't follow: run it without \
                 {name}\n"
            ),
            "{name}={value}"
        );
    }
    // A value that isn't UTF-8, which Python fails to start of.
    let unread =
        |name: &str| (name == "PYTHONIOENCODING").then(|| OsString::from_vec(b"utf\xff8".to_vec()));
    let (status, out, err) = ran_in(&argv, &unread);
    assert_eq!((status, out.as_str()), (1, ""));
    assert!(
        err.starts_with("stick_steps: the environment sets PYTHONIOENCODING=utf\u{fffd}8, "),
        "{err}"
    );
    for pairs in [
        [("PYTHONUTF8", "1")],
        [("PYTHONUTF8", "")],
        [("PYTHONUNBUFFERED", "1")],
        // UTF-8's codec, or none, with an error handler that Python
        // registers by default, or none: what the step prints is text that
        // Stick's output decoded strictly, of no lone surrogate, which alone
        // a handler writes otherwise, and stderr's handler is
        // backslashreplace whatever the variable says.
        [("PYTHONIOENCODING", "")],
        [("PYTHONIOENCODING", "utf-8")],
        [("PYTHONIOENCODING", "UTF8")],
        [("PYTHONIOENCODING", "utf8.ucs2")],
        [("PYTHONIOENCODING", "utf-8:strict")],
        [("PYTHONIOENCODING", "utf_8:surrogateescape")],
        [("PYTHONIOENCODING", "U8:replace")],
        [("PYTHONIOENCODING", ":replace")],
        // Coercing a C locale to a UTF-8 one, or not, under UTF-8 mode,
        // which a C locale turns on: UTF-8 either way. `WARN` is no `warn`.
        [("PYTHONCOERCECLOCALE", "0")],
        [("PYTHONCOERCECLOCALE", "1")],
        [("PYTHONCOERCECLOCALE", "WARN")],
    ] {
        let (status, out, err) = ran_in(&argv, &env_of(&pairs));
        assert_eq!(
            (status, out.as_str(), err.as_str()),
            (0, "a\n", ""),
            "{pairs:?}"
        );
    }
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
fn an_unbuffered_stdout_that_cant_be_written_is_the_writes_traceback() {
    // Under PYTHONUNBUFFERED, Python's stdout writes through: the write
    // raises, its traceback ends the step, exiting 1, and the shutdown has
    // nothing to flush (Sol's re-check of !1455); buffered, the shutdown's
    // failure, 120.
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
    for (env, status, said) in [
        (
            env_of(&[("PYTHONUNBUFFERED", "1")]),
            1,
            "stick_steps: OSError: [Errno 28] No space left on device\n",
        ),
        (
            env_of(&[]),
            120,
            "Exception ignored in: <_io.TextIOWrapper name='<stdout>' mode='w' encoding='utf-8'>\n\
             OSError: [Errno 28] No space left on device\n",
        ),
    ] {
        let mut err = Vec::new();
        assert_eq!(run_with(&argv, &env, &mut Full, &mut err), status);
        assert_eq!(String::from_utf8_lossy(&err), said);
    }
}
