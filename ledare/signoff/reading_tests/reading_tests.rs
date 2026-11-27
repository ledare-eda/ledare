//! The program's command line before its checks: its files of arguments
//! as ledare/arguments.py's `parse` reads them, and what it refuses.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

use super::*;

fn ran(argv: &[&str]) -> Ended {
    let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
    run(&argv)
}

fn said(ended: &Ended) -> (i32, String) {
    (
        ended.status,
        String::from_utf8_lossy(&ended.stderr).into_owned(),
    )
}

/// The main parser's refusal's last line.
fn refusal(ended: &Ended) -> String {
    let (status, words) = said(ended);
    assert_eq!(status, 2, "{words}");
    words.lines().last().unwrap_or_default().to_string()
}

#[test]
fn a_bare_at_names_no_file() {
    // Refused before any file is found, as arguments.py's `parse` refuses
    // it, whatever its place.
    assert_eq!(
        refusal(&ran(&["@_main/no/such/file", "@"])),
        "reading: error: @ names no file of arguments: give its path, @<rlocation>"
    );
}

#[test]
fn a_file_of_arguments_that_the_runfiles_dont_hold_is_raised() {
    assert_eq!(
        said(&ran(&["lvs", "@_main/no/such/file"])),
        (
            1,
            "FileNotFoundError: _main/no/such/file is not in the runfiles\n".to_string()
        )
    );
    assert_eq!(
        said(&ran(&["@_main/a/../b"])),
        (
            1,
            "ValueError: path is not normalized: \"_main/a/../b\"\n".to_string()
        )
    );
}

#[test]
fn what_the_program_refuses() {
    let argv = vec![OsString::from_vec(b"lvs\xff".to_vec())];
    assert_eq!(
        refusal(&run(&argv)),
        "reading: error: an argument isn't UTF-8: lvs\\udcff"
    );
    assert!(refusal(&ran(&["symmetry", "--report=r"])).ends_with(
        "symmetry's test runs ledare/signoff/reading.py, not this program, until \
             proposals/layout_in_rust.md's step 16i-11 ports it"
    ));
    assert_eq!(
        refusal(&ran(&["lvs"])),
        "reading lvs: error: the following arguments are required: --report, --netgen_report"
    );
}

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> std::path::PathBuf {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// A file of arguments whose first line names another, refused.
#[test]
fn a_file_of_arguments_names_no_other() {
    let at = directory("nested");
    let file = at.join("arguments");
    std::fs::write(&file, "@nested\nlvs\n").unwrap();
    assert_eq!(
        refusal(&ran(&[&format!("@{}", file.display())])),
        "reading: error: @nested: a file of arguments names no other in this program"
    );
}

/// A test that fails exits 1, saying why, after its report; one that
/// passes exits 0.
#[test]
fn a_failing_test_exits_one() {
    use buffa::Message;
    let at = directory("failing");
    let netgen = at.join("lvs.report");
    std::fs::write(&netgen, b"netgen\n").unwrap();
    for (matching, status) in [(false, 1), (true, 0)] {
        let report = lvs_report_rust_proto::ledare::LvsReport {
            cell: "inv".to_string(),
            pdk: "sky130A".to_string(),
            result: "Netlists do not match.".to_string(),
            netlists_match: matching,
            properties_match: true,
            ..Default::default()
        };
        let path = at.join("lvs_report.binpb");
        std::fs::write(&path, report.encode_to_vec()).unwrap();
        let file = at.join("arguments");
        std::fs::write(
            &file,
            format!(
                "lvs\n--report={}\n--netgen_report={}\n",
                path.display(),
                netgen.display()
            ),
        )
        .unwrap();
        let ended = ran(&[&format!("@{}", file.display())]);
        assert_eq!(ended.status, status);
        let said = String::from_utf8(ended.stdout).unwrap();
        assert!(said.starts_with("Report: "), "{said}");
        let lines: Vec<&str> = said.lines().skip(1).collect();
        let mut expected = vec!["LVS of inv on sky130A: Netlists do not match."];
        if !matching {
            expected.push("See netgen's report, lvs.report in the test's outputs");
        }
        assert_eq!(lines, expected);
    }
}

/// A descriptor that records each write's size, takes at most `most` bytes
/// of each, and fails each after the first `room`, as a full device does.
struct Recorded {
    room: usize,
    most: usize,
    writes: Vec<usize>,
}

impl std::io::Write for Recorded {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.writes.push(bytes.len());
        if self.writes.len() > self.room {
            return Err(std::io::Error::from_raw_os_error(28));
        }
        Ok(bytes.len().min(self.most))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A piece that `prints` gives, as prints.py's arguments name them: `<n>`
/// a print of n x's, `<n>/` of no end, `<n>u` of n é's, `e` of "", `r` of
/// "x\r" of no end.
fn printed(spec: &str) -> (String, &'static str) {
    if spec == "e" {
        return (String::new(), "\n");
    }
    if spec == "r" {
        return ("x\r".to_string(), "");
    }
    let end = if spec.ends_with('/') { "" } else { "\n" };
    let spec = spec.trim_end_matches('/');
    let (count, text) = match spec.strip_suffix('u') {
        Some(count) => (count, "é"),
        None => (spec, "x"),
    };
    (text.repeat(count.parse().unwrap()), end)
}

/// Each print of `specs` (`printed`) to a stdout of `sink`, as CPython's
/// `sys.stdout` of a terminal where `terminal` is, of a buffer of `size`
/// bytes: the sizes of its writes, its exit status, and its stderr.
fn prints(
    sink: Recorded,
    terminal: bool,
    size: Option<usize>,
    specs: &[&str],
) -> (Vec<usize>, i32, String) {
    use std::io::Write;
    let mut out = Stdout::new(sink, terminal, size);
    let mut stderr = Vec::new();
    for spec in specs {
        let (text, end) = printed(spec);
        let done = if end.is_empty() {
            out.write_all(text.as_bytes())
                .and_then(|()| out.write_all(b""))
                .map_err(|error| checks::printed_line(&error))
        } else {
            checks::print(&mut out, &text).map_err(|raised| raised.line())
        };
        if let Err(line) = done {
            stderr = format!("{line}\n").into_bytes();
            break;
        }
    }
    let status = if stderr.is_empty() { 0 } else { 1 };
    let mut errors = Vec::new();
    let status = ended_with(&mut out, status, &stderr, &mut errors);
    (out.sink.writes, status, String::from_utf8(errors).unwrap())
}

/// What is printed held and written as CPython 3.12.12's `sys.stdout`
/// holds and writes it, each case's writes as strace gave them of
/// scratch's prints.py run by it, on a pipe and on /dev/full, of a 4,096
/// byte block, on a terminal of 1,024, and unbuffered: pieces held to
/// 8,192 bytes, past it too, but for a piece of 8,192 or more, written
/// alone; a buffer's writes; a failure at a print, what the buffer held
/// failing again when it ends, and of more than fits it, nothing left.
/// CPython fails twice more, as it closes stdout, in no words. Of other
/// buffers, failures and partial writes, as CPython's own `TextIOWrapper`
/// and `BufferedWriter` write to a raw file of them (scratch's
/// emulate.py): what fits the buffer exactly held, a tail of the buffer's
/// size held, and a partial write's rest written again.
#[test]
fn stdout_is_held_as_python_holds_it() {
    let sink = |room: usize, most: usize| Recorded {
        room,
        most,
        writes: Vec::new(),
    };
    let all = usize::MAX;
    let pipe = |specs: &[&str]| prints(sink(all, all), false, Some(4096), specs);
    let full = |specs: &[&str]| prints(sink(0, all), false, Some(4096), specs);
    let ignored = |error: &str| {
        format!(
            "Exception ignored in: <_io.TextIOWrapper name='<stdout>' mode='w' \
             encoding='utf-8'>\n{error}\n"
        )
    };
    let no_room = "OSError: [Errno 28] No space left on device";
    assert_eq!(pipe(&["1000"; 9]), (vec![9008, 1], 0, String::new()));
    assert_eq!(
        pipe(&["100/", "9000"]),
        (vec![100, 9000, 1], 0, String::new())
    );
    assert_eq!(pipe(&["8000/", "300"]), (vec![8300, 1], 0, String::new()));
    assert_eq!(
        pipe(&["8191/", "1/", "5/"]),
        (vec![8192, 5], 0, String::new())
    );
    assert_eq!(
        pipe(&["100/", "8192/"]),
        (vec![100, 8192], 0, String::new())
    );
    assert_eq!(pipe(&["100/", "8191/"]), (vec![8291], 0, String::new()));
    assert_eq!(
        pipe(&["8191/", "4096u/"]),
        (vec![8191, 8192], 0, String::new())
    );
    assert_eq!(
        pipe(&["1/", "4095u/", "1/"]),
        (vec![8192], 0, String::new())
    );
    assert_eq!(pipe(&["8191/", "8191/"]), (vec![16382], 0, String::new()));
    assert_eq!(pipe(&["4000/"; 4]), (vec![12000, 4000], 0, String::new()));
    assert_eq!(pipe(&["4100/"; 3]), (vec![8200, 4100], 0, String::new()));
    assert_eq!(
        full(&["100/", "9000"]),
        (
            vec![100; 3],
            120,
            format!("{no_room}\n{}", ignored(no_room))
        )
    );
    assert_eq!(full(&["4105"]), (vec![4106], 0, String::new()));
    assert_eq!(full(&["4095"]), (vec![4096; 2], 120, ignored(no_room)));
    assert_eq!(
        full(&["8191/", "2/"]),
        (vec![8193], 1, format!("{no_room}\n"))
    );
    assert_eq!(full(&["8192/"]), (vec![8192], 1, format!("{no_room}\n")));
    let of = |size: usize, room: usize, most: usize, specs: &[&str]| {
        prints(sink(room, most), false, Some(size), specs)
    };
    assert_eq!(
        of(8292, all, all, &["100/", "8192/"]),
        (vec![8292], 0, String::new())
    );
    assert_eq!(
        of(8192, 1, all, &["100/", "8192/"]),
        (vec![100, 8192, 8192], 120, ignored(no_room))
    );
    assert_eq!(
        of(4096, all, 3000, &["4095"]),
        (vec![4096, 1096], 0, String::new())
    );
    assert_eq!(
        of(4096, all, 3000, &["9000/"]),
        (vec![9000, 6000, 3000], 0, String::new())
    );
    let terminal = |specs: &[&str]| prints(sink(all, all), true, Some(1024), specs);
    assert_eq!(terminal(&["9/", "e"]), (vec![10], 0, String::new()));
    assert_eq!(terminal(&["3000"]), (vec![3001], 0, String::new()));
    assert_eq!(terminal(&["5/", "r", "3/"]), (vec![7, 3], 0, String::new()));
    assert_eq!(pipe(&["5/", "r", "3/"]), (vec![10], 0, String::new()));
    let unbuffered = |room: usize, specs: &[&str]| prints(sink(room, all), false, None, specs);
    assert_eq!(
        unbuffered(all, &["1/", "e", "5"]),
        (vec![1, 0, 0, 1, 5, 1], 0, String::new())
    );
    assert_eq!(unbuffered(0, &["e"]), (vec![0], 1, format!("{no_room}\n")));
}

/// A write that a signal interrupts made again, as CPython's `FileIO`
/// makes it; and stdout's buffer the descriptor's block, where it is more
/// than a byte, as `FileIO` takes it.
#[test]
fn stdout_writes_as_python_s_file_does() {
    struct Interrupted {
        once: bool,
        writes: Vec<usize>,
    }
    impl std::io::Write for Interrupted {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if std::mem::take(&mut self.once) {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            self.writes.push(bytes.len());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut out = Stdout::new(
        Interrupted {
            once: true,
            writes: Vec::new(),
        },
        false,
        Some(4096),
    );
    checks::print(&mut out, "Report: x").unwrap();
    out.flush_python().unwrap();
    assert_eq!(out.sink.writes, [10]);
    for (block, size) in [
        (4096, 4096),
        (1024, 1024),
        (2, 2),
        (1, 8192),
        (0, 8192),
        (-1, 8192),
    ] {
        assert_eq!(buffer_size(block), size, "{block}");
    }
}
