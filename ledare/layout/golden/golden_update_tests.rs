// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of golden_update, as golden_update_test.py held golden_update.py:
// with a stand-in for bazel that logs its commands, finds two golden tests
// (none if $EMPTY is set), fails the command that names $FAIL, and builds
// both tests but the one that $BROKEN names, whose layout action fails,
// printing $STDERR's file, which the build's events (--build_event_json_file)
// say. An update appends its test's golden file to the file that --written
// names, as a golden test does, but $WRITES_NOTHING's, which records nothing,
// and $REFUSES's, which refuses --written as an argument parser that doesn't
// know it does, $WRITES_INVALID's, which records a line that isn't UTF-8,
// $WRITES_INSIDE's, which writes and records a file beside the one that
// --written names, and $WRITES_THEN_FAILS's, which records and then fails.
// The query prints $QUERY where it is set, the build appends $EVENTS to its
// events, and the formatter says that it ran, and with $FORMAT_CHECKS fails
// unless each file that it is given by its absolute path is there. Where $STREAMS names a file, it
// writes there each command's input's, output's and errors' device and
// inode. And the build's events read, a file's last line, the temporary
// directories, and the program itself.

use super::*;

const BAZEL: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$LOG"
if [ -n "$STREAMS" ]; then
  # Each stream's device and inode, by stat, GNU's or BSD's, of a copy of it
  # that the command substitution leaves alone.
  exec 3<&0 4>&1 5>&2
  same() { stat -L -c '%d:%i' "/dev/fd/$1" 2>/dev/null || stat -L -f '%d:%i' "/dev/fd/$1"; }
  printf '%s %s %s %s\n' "$1" "$(same 3)" "$(same 4)" "$(same 5)" >> "$STREAMS"
  exec 3<&- 4>&- 5>&-
fi
case "$*" in *"$FAIL"*) [ -n "$FAIL" ] && exit 3 ;; esac
if [ "$1" = query ] && [ -z "$EMPTY" ]; then
  if [ -n "$QUERY" ]; then printf "$QUERY"; else
    printf '//blocks/a:a_layout_golden\n//blocks/b:b_layout_golden\n'
  fi
fi
if [ "$1" = build ]; then
  for argument in "$@"; do
    case "$argument" in --build_event_json_file=*) events="${argument#*=}" ;; esac
  done
  for test in //blocks/a:a_layout_golden //blocks/b:b_layout_golden; do
    if [ "$test" = "$BROKEN" ]; then
      printf '{"id": {"actionCompleted": {"label": "//blocks/b:b_gf180mcuD_layout"}}, "action": {"label": "//blocks/b:b_gf180mcuD_layout", "type": "LedareLayout", "stderr": {"uri": "file://%s"}}}\n' "$STDERR" >> "$events"
      printf '{"id": {"targetCompleted": {"label": "%s"}}, "children": [{"actionCompleted": {"label": "//blocks/b:b_gf180mcuD_layout"}}], "completed": {}}\n' "$test" >> "$events"
    else
      printf '{"id": {"targetCompleted": {"label": "%s", "aspect": "ty"}}, "completed": {"success": true}}\n' "$test" >> "$events"
      printf '{"id": {"targetCompleted": {"label": "%s"}}, "completed": {"success": true}}\n' "$test" >> "$events"
    fi
  done
  [ -n "$EVENTS" ] && printf "$EVENTS" >> "$events"
  [ -n "$BROKEN" ] && exit 1
fi
case "$*" in *//:format*)
  echo "the formatter ran"
  if [ -n "$FORMAT_CHECKS" ]; then
    seen=; for argument in "$@"; do
      [ -n "$seen" ] && case "$argument" in /*) [ -f "$argument" ] || exit 19 ;; esac
      [ "$argument" = -- ] && seen=1
    done
  fi
  exit 0 ;;
esac
if [ "$1" = run ]; then
  case "$*" in *"$REFUSES "*)
    [ -n "$REFUSES" ] && echo "error: unrecognized arguments: --written" >&2 && exit 2 ;;
  esac
  for argument in "$@"; do
    case "$argument" in
      //blocks/*) test="$argument" ;;
      --written=*) written="${argument#*=}" ;;
    esac
  done
  if [ "$test" = "$WRITES_INVALID" ]; then
    printf '\377\n' >> "$written"
  elif [ "$test" = "$WRITES_INSIDE" ]; then
    inside="$(dirname "$written")/inside.txtpb"
    : > "$inside"
    printf '%s\n' "$inside" >> "$written"
  elif [ -n "$written" ] && [ "$test" != "$WRITES_NOTHING" ]; then
    package="${test#//}"
    printf '%s/%s.txtpb\n' "${package%%:*}" "${test#*:}" >> "$written"
  fi
  [ "$test" = "$WRITES_THEN_FAILS" ] && exit 9
fi
exit 0
"#;

const TESTS: [&str; 2] = ["//blocks/a:a_layout_golden", "//blocks/b:b_layout_golden"];

/// The golden files that the stand-in's updates of TESTS write.
const WRITTEN: [&str; 2] = [
    "blocks/a/a_layout_golden.txtpb",
    "blocks/b/b_layout_golden.txtpb",
];

/// The build goes on past a test that fails to build, and writes its events
/// into a file of the tool's, whose path the log shows as <events>.
fn build() -> String {
    format!("build --keep_going --build_event_json_file=<events> {UNSHARDED}")
}

/// Each update appends the path it wrote to a file of the tool's, which the
/// log shows as <written>.
const UPDATE: &str = "-- --update --written=<written>";

/// A stand-in bazel in a directory of the test's own, which is the
/// workspace too, and its knobs.
struct Stand {
    directory: PathBuf,
    bazel: PathBuf,
    log: PathBuf,
    knobs: BTreeMap<&'static str, String>,
}

impl Stand {
    fn new(name: &str) -> Stand {
        let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let directory = root.join(name);
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let bazel = directory.join("bazel");
        std::fs::write(&bazel, BAZEL).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bazel, std::fs::Permissions::from_mode(0o755)).unwrap();
        let knobs = [
            "FAIL",
            "EMPTY",
            "BROKEN",
            "STDERR",
            "WRITES_NOTHING",
            "REFUSES",
            "STREAMS",
            "WRITES_INVALID",
            "WRITES_INSIDE",
            "WRITES_THEN_FAILS",
            "QUERY",
            "EVENTS",
            "FORMAT_CHECKS",
        ]
        .into_iter()
        .map(|knob| (knob, String::new()))
        .collect();
        Stand {
            log: directory.join("log"),
            directory,
            bazel,
            knobs,
        }
    }

    fn set(&mut self, knob: &'static str, value: impl Into<String>) {
        self.knobs.insert(knob, value.into());
    }

    /// The variables that the stand-in reads: its knobs and its log.
    fn variables(&self) -> Vec<(String, String)> {
        let mut variables: Vec<(String, String)> = (self.knobs.iter())
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect();
        variables.push(("LOG".to_string(), self.log.display().to_string()));
        variables
    }

    /// The tool on `argv`: its status, or what Python raised, and what it
    /// printed.
    fn result(&self, argv: &[&str]) -> (Result<i32, Raised>, String) {
        let argv: Vec<String> = argv.iter().map(|a| (*a).to_string()).collect();
        let mut out = Vec::new();
        let status = update(
            &argv,
            Some(&self.directory),
            self.bazel.as_os_str(),
            &self.variables(),
            &mut out,
        );
        (status, String::from_utf8(out).unwrap())
    }

    /// The tool on `argv`: its status and what it printed.
    fn run(&self, argv: &[&str]) -> (i32, String) {
        let (status, out) = self.result(argv);
        (status.unwrap(), out)
    }

    /// The program itself on `argv`, as `bazel run` runs it, in `cwd`, by
    /// the bazel `program`, with `environment` besides the stand-in's: its
    /// status, and its output and errors in one pipe, as the reviewer's
    /// probe read them.
    fn program(
        &self,
        argv: &[&str],
        cwd: &Path,
        program: &OsStr,
        environment: &[(&str, OsString)],
    ) -> (i32, String) {
        let binary = std::env::current_dir()
            .unwrap()
            .join(std::env::var_os("GOLDEN_UPDATE").expect("BUILD.bazel's env"));
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("exec \"$0\" \"$@\" 2>&1")
            .arg(&binary)
            .args(argv)
            .current_dir(cwd)
            .env("BUILD_WORKSPACE_DIRECTORY", &self.directory)
            .env("BAZEL", program)
            .envs(self.variables())
            .envs(environment.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        let done = command.output().unwrap();
        (
            done.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&done.stdout).into_owned(),
        )
    }

    /// The commands run, with the file of the build's events as <events> and
    /// that of the paths written as <written>.
    fn commands(&self) -> Vec<String> {
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        (text.lines())
            .map(|line| {
                (line.split(' '))
                    .map(|word| {
                        if word.starts_with("--build_event_json_file=") {
                            "--build_event_json_file=<events>".to_string()
                        } else if word.starts_with("--written=") {
                            "--written=<written>".to_string()
                        } else {
                            word.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }
}

/// Whether `out` says that the update of `test` failed, the command named
/// whole, its file of what was written whatever it is.
fn said_failed(out: &str, test: &str) -> bool {
    let start = format!(" run {UNSHARDED} {test} -- --update --written=");
    out.lines()
        .any(|line| line.contains(&start) && line.ends_with(" failed"))
}

#[test]
fn builds_and_updates_every_golden_test() {
    let stand = Stand::new("every");
    let (status, out) = stand.run(&["--local_resources=cpu=4"]);
    assert_eq!(status, 0);
    assert_eq!(
        stand.commands(),
        [
            "query attr(tags, \"\\blayout_golden\\b\", tests(//...))".to_string(),
            format!("{} --local_resources=cpu=4 {}", build(), TESTS.join(" ")),
            format!(
                "run {UNSHARDED} --local_resources=cpu=4 {} {UPDATE}",
                TESTS[0]
            ),
            format!(
                "run {UNSHARDED} --local_resources=cpu=4 {} {UPDATE}",
                TESTS[1]
            ),
            format!(
                "run {UNSHARDED} --local_resources=cpu=4 //:format -- {}",
                WRITTEN.join(" ")
            ),
        ]
    );
    assert!(
        out.contains("Updated the golden files of 2 tests:"),
        "{out}"
    );
}

#[test]
fn stops_at_an_update_that_records_nothing() {
    // A runner that doesn't record what it wrote stops the tool, naming its
    // test, rather than leaving its file unformatted; those written before
    // it are formatted.
    let mut stand = Stand::new("nothing");
    stand.set("WRITES_NOTHING", TESTS[1]);
    let (status, out) = stand.run(&[]);
    assert_eq!(status, 1);
    assert_eq!(
        stand.commands()[2..],
        [
            format!("run {UNSHARDED} {} {UPDATE}", TESTS[0]),
            format!("run {UNSHARDED} {} {UPDATE}", TESTS[1]),
            format!("run {UNSHARDED} //:format -- {}", WRITTEN[0]),
        ]
    );
    assert!(out.contains(&format!(
        "{} recorded no file it wrote in --written:\n",
        TESTS[1]
    )));
    assert!(out.contains("block_golden.parser()"));
    assert!(out.contains(&format!("Formatted 1 file:\n  {}\n", WRITTEN[0])));
    assert!(!out.contains("Updated"));
}

#[test]
fn names_a_test_whose_runner_refuses_written() {
    let mut stand = Stand::new("refuses");
    stand.set("REFUSES", TESTS[0]);
    let (status, out) = stand.run(&[]);
    assert_eq!(status, 2);
    assert_eq!(
        stand.commands()[2..],
        [format!("run {UNSHARDED} {} {UPDATE}", TESTS[0])]
    );
    assert!(out.contains(&format!(
        "{} failed to update. If it refused --written (unrecognized arguments):\n",
        TESTS[0]
    )));
    assert!(out.contains("block_golden.parser()"));
    assert!(!out.contains("Formatted"));
}

#[test]
fn updates_the_golden_tests_under_the_patterns() {
    // Words that start with `-` are options, the others patterns.
    let stand = Stand::new("patterns");
    let (status, _) = stand.run(&["//blocks/a/...", "--local_resources=cpu=4", "//blocks/b:b"]);
    assert_eq!(status, 0);
    assert_eq!(
        stand.commands()[..2],
        [
            "query attr(tags, \"\\blayout_golden\\b\", tests(//blocks/a/... + //blocks/b:b))"
                .to_string(),
            format!("{} --local_resources=cpu=4 {}", build(), TESTS.join(" ")),
        ]
    );
}

#[test]
fn takes_away_the_patterns_after_a_minus_in_order() {
    for (argv, expected) in [
        (
            vec!["//blocks/a/...", "-//blocks/a/b/...", "//blocks/a/b:c"],
            "//blocks/a/... - //blocks/a/b/... + //blocks/a/b:c",
        ),
        // A pattern after `-` first takes away from //....
        (
            vec!["-//blocks/b/...", "--keep_going"],
            "//... - //blocks/b/...",
        ),
    ] {
        let stand = Stand::new("minus");
        let (status, _) = stand.run(&argv);
        assert_eq!(status, 0);
        let commands = stand.commands();
        assert_eq!(
            commands[0],
            format!("query attr(tags, \"\\blayout_golden\\b\", tests({expected}))")
        );
        let options: Vec<&str> = argv
            .iter()
            .copied()
            .filter(|a| *a == "--keep_going")
            .collect();
        let mut words = vec![build()];
        words.extend(options.iter().map(|o| (*o).to_string()));
        words.extend(TESTS.iter().map(|t| (*t).to_string()));
        assert_eq!(commands[1], words.join(" "));
    }
}

#[test]
fn says_where_it_found_no_golden_tests() {
    let mut stand = Stand::new("none");
    stand.set("EMPTY", "1");
    let (status, out) = stand.run(&["//blocks/a/..."]);
    assert_eq!(status, 1);
    assert!(out.contains("No golden tests found under //blocks/a/..."));
    assert_eq!(stand.commands().len(), 1);
}

#[test]
fn stops_at_a_build_that_builds_nothing() {
    let mut stand = Stand::new("unbuilt");
    stand.set("FAIL", "build");
    let (status, out) = stand.run(&[]);
    assert_eq!(status, 3);
    assert!(
        out.contains(&format!("{UNSHARDED} {} failed", TESTS.join(" "))),
        "{out}"
    );
    assert!(out.contains(&format!(
        "{}: failed to build: see the build's output",
        TESTS[0]
    )));
    assert_eq!(stand.commands().len(), 2);
}

#[test]
fn updates_those_that_built_and_names_those_that_didnt() {
    // A test whose layout action can't draw the layout fails to build: the
    // others are updated, and it is named, with the action's error, and the
    // tool fails.
    let mut stand = Stand::new("broken");
    let stderr = stand.directory.join("stderr");
    std::fs::write(
        &stderr,
        "Traceback (most recent call last):\n  ...\nledare.layout.layout.LayoutError: b: no tap\n\n",
    )
    .unwrap();
    stand.set("BROKEN", TESTS[1]);
    stand.set("STDERR", stderr.display().to_string());
    let (status, out) = stand.run(&[]);
    assert_eq!(status, 1);
    assert_eq!(
        stand.commands()[1..],
        [
            format!("{} {}", build(), TESTS.join(" ")),
            format!("run {UNSHARDED} {} {UPDATE}", TESTS[0]),
            format!("run {UNSHARDED} //:format -- {}", WRITTEN[0]),
        ]
    );
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        [
            "Formatted 1 file:".to_string(),
            format!("  {}", WRITTEN[0]),
            "Updated the golden files of 1 test:".to_string(),
            format!("  {}", TESTS[0]),
            "Didn't update the golden files of 1 test, which failed to build:".to_string(),
            format!("  {}:", TESTS[1]),
            "    //blocks/b:b_gf180mcuD_layout (LedareLayout) failed: \
             ledare.layout.layout.LayoutError: b: no tap"
                .to_string(),
        ]
    );
}

#[test]
fn stops_at_an_update_that_fails() {
    let mut stand = Stand::new("fails");
    stand.set("FAIL", format!("run {UNSHARDED} {}", TESTS[0]));
    let (status, out) = stand.run(&[]);
    assert_eq!(status, 3);
    assert!(said_failed(&out, TESTS[0]), "{out}");
    assert!(!out.contains("Updated"));
    assert!(!out.contains("Formatted"));
    assert_eq!(
        stand.commands()[2..],
        [format!("run {UNSHARDED} {} {UPDATE}", TESTS[0])]
    );
}

#[test]
fn formats_those_written_before_an_update_that_fails() {
    let mut stand = Stand::new("formats");
    stand.set("FAIL", format!("run {UNSHARDED} {}", TESTS[1]));
    let (status, out) = stand.run(&[]);
    assert_eq!(status, 3);
    assert_eq!(
        stand.commands()[2..],
        [
            format!("run {UNSHARDED} {} {UPDATE}", TESTS[0]),
            format!("run {UNSHARDED} {} {UPDATE}", TESTS[1]),
            format!("run {UNSHARDED} //:format -- {}", WRITTEN[0]),
        ]
    );
    assert!(out.contains(&format!("Formatted 1 file:\n  {}\n", WRITTEN[0])));
    assert!(said_failed(&out, TESTS[1]), "{out}");
}

// On macOS, stat through /dev/fd and fstat report different device and inode
// pairs for the inherited descriptors in Bazel's test sandbox.
#[cfg(not(target_os = "macos"))]
#[test]
fn its_commands_print_where_it_prints_but_the_query_that_it_reads() {
    use std::os::fd::AsFd;
    use std::os::unix::fs::MetadataExt;
    let mut stand = Stand::new("streams");
    let streams = stand.directory.join("streams");
    stand.set("STREAMS", streams.display().to_string());
    assert_eq!(stand.run(&[]).0, 0);
    // Each of the test's own streams, by its device and inode.
    let same = |fd: std::os::fd::BorrowedFd<'_>| {
        let file = std::fs::File::from(fd.try_clone_to_owned().unwrap());
        let metadata = file.metadata().unwrap();
        format!("{}:{}", metadata.dev(), metadata.ino())
    };
    let own = [
        same(std::io::stdin().as_fd()),
        same(std::io::stdout().as_fd()),
        same(std::io::stderr().as_fd()),
    ];
    let seen = std::fs::read_to_string(&streams).unwrap();
    let commands: Vec<&str> = seen.lines().map(|l| l.split(' ').next().unwrap()).collect();
    assert_eq!(commands, ["query", "build", "run", "run", "run"]);
    for line in seen.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let [command, input, output, errors] = words[..] else {
            panic!("{line}")
        };
        assert_eq!(
            (input, errors),
            (own[0].as_str(), own[2].as_str()),
            "{line}"
        );
        if command == "query" {
            assert_ne!(output, own[1], "{line}");
        } else {
            assert_eq!(output, own[1], "{line}");
        }
    }
}

#[test]
fn its_directories_are_where_pythons_tempfile_made_them() {
    use std::os::unix::fs::PermissionsExt;
    let at = Stand::new("temporary").directory;
    std::fs::create_dir(at.join("relative")).unwrap();
    let variable = |set: Vec<(&'static str, PathBuf)>| {
        move |name: &str| {
            (set.iter())
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.clone().into_os_string())
        }
    };
    // A relative $TMPDIR, made absolute in the working directory.
    let relative = vec![("TMPDIR", PathBuf::from("relative/./"))];
    let root = temporary_root(&variable(relative), &at).unwrap();
    assert_eq!(root, at.join("relative"));
    // One that can't be used, the next: $TEMP, then /tmp.
    let both = vec![
        ("TMPDIR", at.join("missing")),
        ("TEMP", at.join("relative")),
    ];
    assert_eq!(
        temporary_root(&variable(both), &at).unwrap(),
        at.join("relative")
    );
    let alone = vec![("TMPDIR", at.join("missing"))];
    assert_eq!(
        temporary_root(&variable(alone), &at).unwrap(),
        PathBuf::from("/tmp")
    );
    // Its directories new, named as Python's, of their owner's alone, and
    // absolute.
    let made = mkdtemp(&at.join("relative"), &at).unwrap();
    let other = mkdtemp(&root, &at).unwrap();
    assert_ne!(made, other);
    for path in [&made, &other] {
        assert_eq!(path.parent(), Some(at.join("relative").as_path()));
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(
            name.len() == 11
                && name.starts_with("tmp")
                && name[3..]
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "{name}"
        );
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{}: {mode:o}", path.display());
    }
    assert_eq!(
        abspath(Path::new("a/../../b//./c/"), Path::new("/x/y")),
        PathBuf::from("/x/b/c")
    );
    assert_eq!(
        abspath(Path::new("//a/b"), Path::new("/x")),
        PathBuf::from("//a/b")
    );
}

#[test]
fn needs_bazel_run() {
    let mut out = Vec::new();
    let status = update(&[], None, OsStr::new("bazel"), &[], &mut out).unwrap();
    assert_eq!(status, 2);
    assert!(String::from_utf8(out).unwrap().contains("bazel run"));
}

#[test]
fn a_builds_events_say_what_built_and_why_the_rest_didnt() {
    let stand = Stand::new("events");
    let stderr = stand.directory.join("std%err");
    std::fs::write(&stderr, "first\r\nthe last\r\n  \r\n").unwrap();
    let events = stand.directory.join("events.json");
    let uri = format!(
        "file://localhost{}",
        stand.directory.join("std%25err").display()
    );
    let lines = [
        // An action that failed with its stderr, one that failed with a
        // message alone, and one of no label nor type.
        format!(
            r#"{{"id": {{"actionCompleted": {{"primaryOutput": "o", "label": "//a:x"}}}}, "action": {{"type": "T", "label": "//a:x", "stderr": {{"uri": "{uri}"}}}}}}"#
        ),
        r#"{"id": {"actionCompleted": {"label": "//a:y"}}, "action": {"label": "//a:y", "type": "U", "failureDetail": {"message": "it broke\nand more"}}}"#.to_string(),
        r#"{"id": {"actionCompleted": {"label": "//a:z"}}, "action": {}}"#.to_string(),
        String::new(),
        // The test that built, its aspect's completion apart.
        r#"{"id": {"targetCompleted": {"label": "//a:ok", "aspect": "ty"}}, "completed": {"success": false}}"#.to_string(),
        r#"{"id": {"targetCompleted": {"label": "//a:ok"}}, "completed": {"success": true}}"#.to_string(),
        // A test that didn't, naming its causes by their ids, its keys in
        // another order.
        r#"{"id": {"targetCompleted": {"label": "//a:bad"}}, "children": [{"actionCompleted": {"label": "//a:x", "primaryOutput": "o"}}, {"actionCompleted": {"label": "//a:y"}}, {"actionCompleted": {"label": "//a:z"}}, {"targetConfigured": {"label": "//a:bad"}}], "completed": {}}"#.to_string(),
    ];
    std::fs::write(&events, lines.join("\n")).unwrap();
    let targets: Vec<String> = ["//a:ok", "//a:bad", "//a:gone"].map(String::from).to_vec();
    let found = built(&events, &targets).unwrap();
    assert_eq!(found.built, HashSet::from(["//a:ok".to_string()]));
    assert_eq!(
        found.failed,
        [
            (
                "//a:bad".to_string(),
                vec![
                    "//a:x (T) failed: the last".to_string(),
                    "//a:y (U) failed: it broke".to_string(),
                    "? (an action) failed: ".to_string(),
                ]
            ),
            (
                "//a:gone".to_string(),
                vec!["failed to build: see the build's output above".to_string()]
            ),
        ]
    );
    // No events at all: none built.
    let none = built(&stand.directory.join("absent.json"), &targets).unwrap();
    assert!(none.built.is_empty());
    assert_eq!(none.failed.len(), 3);
}

#[test]
fn a_file_uri_is_read_as_python_reads_it() {
    assert_eq!(
        file_path("file:///tmp/a%20b?x#y"),
        Some(PathBuf::from("/tmp/a b"))
    );
    assert_eq!(
        file_path("file://host/tmp/c"),
        Some(PathBuf::from("/tmp/c"))
    );
    assert_eq!(
        file_path("file:/tmp/%e2%82%ac%ff"),
        Some(PathBuf::from("/tmp/\u{20ac}\u{fffd}"))
    );
    assert_eq!(file_path("http://x/y"), None);
    assert_eq!(last_line("http://x/y"), Ok(String::new()));
    assert_eq!(last_line("file:///no/such/file"), Ok(String::new()));
}

#[test]
fn an_events_id_is_keyed_whatever_its_keys_order() {
    let a: Value =
        serde_json::from_str(r#"{"b": {"y": 1, "x": [2, {"q": 3, "p": 4}]}, "a": "s"}"#).unwrap();
    let b: Value =
        serde_json::from_str(r#"{"a": "s", "b": {"x": [2, {"p": 4, "q": 3}], "y": 1}}"#).unwrap();
    assert_eq!(keyed(&a), keyed(&b));
    assert_eq!(keyed(&a), r#"{"a":"s","b":{"x":[2,{"p":4,"q":3}],"y":1}}"#);
    assert_eq!(expression(&[]), "//...");
}

#[test]
fn a_manifest_that_isnt_utf8_stops_it_as_python_did() {
    // The second update records a line that isn't UTF-8: Python's
    // UnicodeDecodeError, raised again as it formats, so nothing is
    // formatted.
    let mut stand = Stand::new("invalid_written");
    stand.set("WRITES_INVALID", TESTS[1]);
    let (status, out) = stand.result(&[]);
    assert_eq!(
        status,
        Err(raised(
            "UnicodeDecodeError",
            "'utf-8' codec can't decode byte 0xff in position 31: invalid start byte"
        ))
    );
    assert!(
        !out.contains("Formatted") && !out.contains("Updated"),
        "{out}"
    );
    assert!(!stand.commands().iter().any(|c| c.contains("//:format")));
}

#[test]
fn what_it_wrote_beside_the_manifest_is_there_when_it_formats() {
    let mut stand = Stand::new("inside");
    stand.set("WRITES_INSIDE", TESTS[0]);
    stand.set("FORMAT_CHECKS", "1");
    let (status, out) = stand.run(&[]);
    assert_eq!(status, 0, "{out}");
    assert!(out.contains("inside.txtpb"), "{out}");
}

#[test]
fn its_query_is_read_as_pythons_text_and_split_on_pythons_spaces() {
    let mut stand = Stand::new("query_invalid");
    stand.set("QUERY", "//blocks/a:\\377\\n");
    let (status, _) = stand.result(&[]);
    assert_eq!(
        status,
        Err(raised(
            "UnicodeDecodeError",
            "'utf-8' codec can't decode byte 0xff in position 11: invalid start byte"
        ))
    );
    assert_eq!(stand.commands().len(), 1);
    // U+001C, which Python's str.split splits on.
    let mut stand = Stand::new("query_spaces");
    stand.set(
        "QUERY",
        "//blocks/a:a_layout_golden\\034//blocks/b:b_layout_golden\\n",
    );
    let (status, out) = stand.run(&[]);
    assert_eq!(status, 0, "{out}");
    assert!(
        out.contains("Updated the golden files of 2 tests:"),
        "{out}"
    );
}

#[test]
fn a_bazel_that_cant_be_started_is_pythons_os_error() {
    let mut out = Vec::new();
    let workspace = Stand::new("unstarted").directory;
    let status = update(
        &[],
        Some(&workspace),
        OsStr::new("/no/such/bazel"),
        &[],
        &mut out,
    );
    assert_eq!(
        status,
        Err(raised(
            "FileNotFoundError",
            "[Errno 2] No such file or directory: '/no/such/bazel'"
        ))
    );
}

#[test]
fn build_events_of_another_shape_stop_it_as_python_did() {
    let stand = Stand::new("shapes");
    let events = stand.directory.join("events.json");
    let targets = [TESTS[0].to_string()];
    let read = |text: &[u8]| {
        std::fs::write(&events, text).unwrap();
        built(&events, &targets)
    };
    let ok = |label: &str| {
        format!(
            r#"{{"id": {{"targetCompleted": {{"label": "{label}"}}}}, "completed": {{"success": true}}}}"#
        )
    };
    for (text, class, words) in [
        (
            format!("42\n{}\n", ok(TESTS[0])).into_bytes(),
            "AttributeError",
            "'int' object has no attribute 'get'".to_string(),
        ),
        (
            b"{\"id\": ".to_vec(),
            "json.decoder.JSONDecodeError",
            "Expecting value: line 1 column 8 (char 7)".to_string(),
        ),
        (
            br#"{"id": 5}"#.to_vec(),
            "TypeError",
            "argument of type 'int' is not iterable".to_string(),
        ),
        (
            br#"{"id": ["x"]}"#.to_vec(),
            "AttributeError",
            "'list' object has no attribute 'get'".to_string(),
        ),
        (
            br#"{"id": {"targetCompleted": {"label": ["x"]}}, "completed": {"success": 1}}"#
                .to_vec(),
            "TypeError",
            "unhashable type: 'list'".to_string(),
        ),
        (
            br#"{"id": {"targetCompleted": {"label": "x"}}, "completed": null}"#.to_vec(),
            "AttributeError",
            "'NoneType' object has no attribute 'get'".to_string(),
        ),
        (
            br#"{"id": {"targetCompleted": {"label": "x"}}, "completed": {}, "children": 3}"#
                .to_vec(),
            "TypeError",
            "'int' object is not iterable".to_string(),
        ),
        (
            br#"{"id": {"actionCompleted": {}}, "action": {"stderr": {"uri": 7}}}"#.to_vec(),
            "AttributeError",
            "'int' object has no attribute 'startswith'".to_string(),
        ),
    ] {
        assert_eq!(
            read(&text),
            Err(raised(class, words)),
            "{}",
            String::from_utf8_lossy(&text)
        );
    }
    // Bytes that aren't UTF-8, in Python's words.
    let mut text = ok(TESTS[0]).into_bytes();
    text.extend(b"\n{\"extra\":\"\xff\"}\n");
    let at = text.len() - 4;
    assert_eq!(
        read(&text),
        Err(raised(
            "UnicodeDecodeError",
            format!("'utf-8' codec can't decode byte 0xff in position {at}: invalid start byte")
        ))
    );
    // A success that Python reads as true, a targetCompleted of null, and
    // a label that isn't a str, which names no target.
    let found = read(
        format!(
            "{}\n{{\"id\": {{\"targetCompleted\": null}}}}\n{{\"id\": {{\"targetCompleted\": {{\"label\": 5}}}}, \"completed\": {{\"success\": \"yes\"}}}}\n",
            ok(TESTS[0]).replace("true", "1")
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(found.built, HashSet::from([TESTS[0].to_string()]));
    // The events a directory, and a failed action's stderr a directory.
    std::fs::remove_file(&events).unwrap();
    std::fs::create_dir(&events).unwrap();
    assert_eq!(
        built(&events, &targets),
        Err(raised(
            "IsADirectoryError",
            format!("[Errno 21] Is a directory: '{}'", events.display())
        ))
    );
    std::fs::remove_dir(&events).unwrap();
    let uri = format!("file://{}", stand.directory.display());
    assert_eq!(
        read(format!(r#"{{"id": {{"actionCompleted": {{}}}}, "action": {{"stderr": {{"uri": "{uri}"}}}}}}"#).as_bytes()),
        Err(raised(
            "IsADirectoryError",
            format!("[Errno 21] Is a directory: '{}'", stand.directory.display())
        ))
    );
}

#[test]
fn a_line_that_isnt_json_is_refused_in_cpythons_words() {
    // Each as CPython 3.12's json.loads refused it.
    for (text, words) in [
        ("{\"id\": ", "Expecting value: line 1 column 8 (char 7)"),
        (
            "{",
            "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)",
        ),
        ("[", "Expecting value: line 1 column 2 (char 1)"),
        ("   ", "Expecting value: line 1 column 4 (char 3)"),
        (
            "{\"a\" 1}",
            "Expecting ':' delimiter: line 1 column 6 (char 5)",
        ),
        (
            "{\"a\": 1 \"b\": 2}",
            "Expecting ',' delimiter: line 1 column 9 (char 8)",
        ),
        (
            "{\"a\": 1,}",
            "Expecting property name enclosed in double quotes: line 1 column 9 (char 8)",
        ),
        ("[1,]", "Expecting value: line 1 column 4 (char 3)"),
        ("[1 2]", "Expecting ',' delimiter: line 1 column 4 (char 3)"),
        (
            "{1: 2}",
            "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)",
        ),
        (
            "\"abc",
            "Unterminated string starting at: line 1 column 1 (char 0)",
        ),
        ("\"a\\x\"", "Invalid \\escape: line 1 column 3 (char 2)"),
        (
            "\"\\u12\"",
            "Invalid \\uXXXX escape: line 1 column 3 (char 2)",
        ),
        (
            "\"\\u12345",
            "Unterminated string starting at: line 1 column 1 (char 0)",
        ),
        (
            "\"\\u1234",
            "Invalid \\uXXXX escape: line 1 column 3 (char 2)",
        ),
        (
            "\"a\u{1}b\"",
            "Invalid control character at: line 1 column 3 (char 2)",
        ),
        ("{\"a\": tru}", "Expecting value: line 1 column 7 (char 6)"),
        ("{\"a\": -}", "Expecting value: line 1 column 7 (char 6)"),
        (
            "{\"a\": 01}",
            "Expecting ',' delimiter: line 1 column 8 (char 7)",
        ),
        ("1 2", "Extra data: line 1 column 3 (char 2)"),
        ("{} x", "Extra data: line 1 column 4 (char 3)"),
        (
            "\u{feff}{}",
            "Unexpected UTF-8 BOM (decode using utf-8-sig): line 1 column 1 (char 0)",
        ),
        (
            "{\"a\": 1.}",
            "Expecting ',' delimiter: line 1 column 8 (char 7)",
        ),
        (
            "{\"a\": 1e}",
            "Expecting ',' delimiter: line 1 column 8 (char 7)",
        ),
        ("{\"a\": .5}", "Expecting value: line 1 column 7 (char 6)"),
        (
            "{\"a\": \"\u{e9}\\q\"}",
            "Invalid \\escape: line 1 column 9 (char 8)",
        ),
        ("nul", "Expecting value: line 1 column 1 (char 0)"),
        (
            "[1, {\"a\": [}]]",
            "Expecting value: line 1 column 12 (char 11)",
        ),
        ("{\"a\":1}}", "Extra data: line 1 column 8 (char 7)"),
        (
            "\"\\",
            "Unterminated string starting at: line 1 column 1 (char 0)",
        ),
        (
            "\"\\u\"",
            "Invalid \\uXXXX escape: line 1 column 3 (char 2)",
        ),
    ] {
        assert_eq!(python_json_error(text).as_deref(), Some(words), "{text:?}");
        assert_eq!(
            json(text),
            Err(raised("json.decoder.JSONDecodeError", words)),
            "{text:?}"
        );
    }
    // What CPython reads: serde_json's where it reads it too, and else a
    // refusal of the tool's own.
    for text in [
        "{\"a\": 1e5, \"b\": -0.0, \"c\": 1E+2}",
        "{\"a\": NaN}",
        "{\"a\": -Infinity}",
        "\"\\ud800\"",
    ] {
        assert_eq!(python_json_error(text), None, "{text:?}");
    }
    assert!(json("{\"a\": 1e5, \"b\": -0.0, \"c\": 1E+2}").is_ok());
    assert!(json("{\"a\": NaN}").is_err_and(|r| r.class == "golden_update"));
}

#[test]
fn the_program_holds_its_words_off_a_terminal_until_its_commands_have_printed() {
    // An update records a file and fails: the formatter runs, and then the
    // refusal and the formatted file are printed, as Python's print held
    // them in a pipe.
    let mut stand = Stand::new("held");
    stand.set("WRITES_THEN_FAILS", TESTS[1]);
    let directory = stand.directory.clone();
    let (status, out) = stand.program(&[], &directory, stand.bazel.as_os_str(), &[]);
    assert_eq!(status, 9, "{out}");
    let formatter = out.find("the formatter ran").expect("the formatter ran");
    let refusal = out.find("failed to update").expect("the refusal");
    assert!(formatter < refusal, "{out}");
}

// The macOS test filesystem rejects non-UTF-8 filenames.
#[cfg(not(target_os = "macos"))]
#[test]
fn the_program_runs_the_bazel_that_bazel_names_by_its_bytes() {
    let stand = Stand::new("bytes");
    let named = stand.directory.join(OsStr::from_bytes(b"bazel-\xff"));
    std::os::unix::fs::symlink(&stand.bazel, &named).unwrap();
    // A `bazel` on the path, which a lossy name would run.
    let fallback = stand.directory.join("fallback");
    std::fs::create_dir(&fallback).unwrap();
    std::fs::write(fallback.join("bazel"), "#!/bin/sh\nexit 27\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(
        fallback.join("bazel"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let path = std::env::join_paths(std::iter::once(fallback).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    let directory = stand.directory.clone();
    let (status, out) = stand.program(&[], &directory, named.as_os_str(), &[("PATH", path)]);
    assert_eq!(status, 0, "{out}");
    assert_eq!(stand.commands().len(), 5);
}

#[test]
fn the_program_reads_tmpdir_as_pythons_tempfile_does() {
    // A relative $TMPDIR, in the working directory, which isn't the
    // workspace; and one that can't be used, before $TEMP.
    let stand = Stand::new("tmpdir");
    let caller = stand.directory.join("caller");
    std::fs::create_dir_all(caller.join("temp")).unwrap();
    let (status, out) = stand.program(
        &[],
        &caller,
        stand.bazel.as_os_str(),
        &[("TMPDIR", OsString::from("temp"))],
    );
    assert_eq!(status, 0, "{out}");
    let events = format!(
        "--build_event_json_file={}/tmp",
        caller.join("temp").display()
    );
    assert!(
        std::fs::read_to_string(&stand.log)
            .unwrap()
            .contains(&events),
        "{out}"
    );
    let stand = Stand::new("tmpdir_missing");
    let directory = stand.directory.clone();
    let (status, out) = stand.program(
        &[],
        &directory,
        stand.bazel.as_os_str(),
        &[
            ("TMPDIR", directory.join("missing").into_os_string()),
            ("TEMP", directory.clone().into_os_string()),
        ],
    );
    assert_eq!(status, 0, "{out}");
    let events = format!("--build_event_json_file={}/tmp", directory.display());
    assert!(
        std::fs::read_to_string(&stand.log)
            .unwrap()
            .contains(&events)
    );
}

#[test]
fn an_event_nested_past_serde_jsons_depth_is_refused_without_a_deeper_scan() {
    // A hundred thousand arrays: refused by name, as Python's recursion
    // limit refuses it, with no stack of that depth.
    let deep = format!("{}0{}", "[".repeat(100_000), "]".repeat(100_000));
    let refused = json(&deep).unwrap_err();
    assert_eq!(refused.class, "golden_update");
    assert!(
        refused.words.contains("nested past 128 levels"),
        "{}",
        refused.words
    );
    // Within the depth, a refusal of the line's own, in CPython's words.
    let shallow = format!("{}0", "[".repeat(100));
    assert_eq!(
        json(&shallow),
        Err(raised(
            "json.decoder.JSONDecodeError",
            "Expecting ',' delimiter: line 1 column 102 (char 101)"
        ))
    );
}

#[test]
fn the_first_event_that_it_cant_take_stops_it() {
    // `42`, which Python's built takes first, before the next line isn't
    // JSON.
    let stand = Stand::new("first_event");
    let events = stand.directory.join("events.json");
    std::fs::write(&events, "42\n{\"x\":\n").unwrap();
    assert_eq!(
        built(&events, &[TESTS[0].to_string()]),
        Err(raised(
            "AttributeError",
            "'int' object has no attribute 'get'"
        ))
    );
}

#[test]
fn the_program_prints_what_it_held_before_what_python_raised() {
    // An update records a line that isn't UTF-8 and fails: its refusal,
    // held, comes out before the UnicodeDecodeError, both in one pipe.
    let mut stand = Stand::new("held_error");
    stand.set("WRITES_INVALID", TESTS[1]);
    stand.set("WRITES_THEN_FAILS", TESTS[1]);
    let directory = stand.directory.clone();
    let (status, out) = stand.program(&[], &directory, stand.bazel.as_os_str(), &[]);
    assert_eq!(status, 1, "{out}");
    let refusal = out.find("failed to update").expect("the refusal");
    let error = out.find("UnicodeDecodeError").expect("the error");
    assert!(refusal < error, "{out}");
}
