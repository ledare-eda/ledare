//! The tests of what the tests' programs share: their stdout.

use super::*;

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
                .map_err(|error| files::printed(error).line())
        } else {
            files::print(&mut out, &text).map_err(|raised| raised.line())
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
    files::print(&mut out, "Report: x").unwrap();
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

/// Python 3.12's stdout's encoding, of the environment and the locale, as
/// CPython 3.12.12 gave `sys.stdout.encoding` of each case: UTF-8, run, or
/// another, refused.
#[test]
fn stdout_is_refused_where_python_s_isnt_utf8() {
    let encoding = |vars: &[(&str, &str)], ctype: &str, coerces: bool, codeset: &str| {
        let env = |name: &str| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        };
        stdout_encoding_of(&env, &|| ctype.to_string(), &|| coerces, &|| {
            codeset.to_string()
        })
    };
    let utf8 = "UTF-8";
    // PYTHONIOENCODING's encoding, whatever the locale, its errors aside.
    assert!(
        encoding(&[("PYTHONIOENCODING", "ascii")], "C.UTF-8", true, utf8)
            .unwrap_err()
            .contains("ascii (PYTHONIOENCODING=ascii)")
    );
    for given in [
        "utf-8:strict",
        "UTF8",
        "cp65001",
        "utf_8",
        ":ignore",
        "utf8-ucs2",
        "u8",
        "UTF 8",
        "utf--8",
    ] {
        assert_eq!(
            encoding(&[("PYTHONIOENCODING", given)], "C.UTF-8", true, utf8),
            Ok(()),
            "{given}"
        );
    }
    assert!(encoding(&[("PYTHONIOENCODING", "utf-8-sig")], "C", true, utf8).is_err());
    assert!(encoding(&[("PYTHONIOENCODING", "latin-1")], "C.UTF-8", true, utf8).is_err());
    // A latin-1 locale's codeset, unless UTF-8 mode is asked for.
    let latin = "ISO-8859-1";
    assert!(
        encoding(&[], "en_US.ISO-8859-1", false, latin)
            .unwrap_err()
            .contains("ISO-8859-1 (the locale en_US.ISO-8859-1)")
    );
    assert_eq!(
        encoding(&[("PYTHONUTF8", "1")], "en_US.ISO-8859-1", false, latin),
        Ok(())
    );
    assert_eq!(encoding(&[], "en_US.UTF-8", false, utf8), Ok(()));
    // A C or POSIX locale: UTF-8 mode; without it, coerced to C.UTF-8;
    // without that, its ASCII.
    for ctype in ["C", "POSIX"] {
        assert_eq!(
            encoding(&[], ctype, false, "ANSI_X3.4-1968"),
            Ok(()),
            "{ctype}"
        );
    }
    assert_eq!(
        encoding(&[("PYTHONUTF8", "0")], "C", true, "ANSI_X3.4-1968"),
        Ok(())
    );
    assert!(
        encoding(
            &[("PYTHONUTF8", "0"), ("PYTHONCOERCECLOCALE", "0")],
            "C",
            true,
            "ANSI_X3.4-1968"
        )
        .is_err()
    );
    assert!(
        encoding(&[("PYTHONUTF8", "x")], "C.UTF-8", true, utf8)
            .unwrap_err()
            .contains("PYTHONUTF8=x")
    );
}

/// A program whose stdout Python's wouldn't encode as UTF-8 refused when it
/// starts, exiting 2, before it runs anything.
#[test]
fn a_program_of_another_stdout_encoding_runs_nothing() {
    fn never(_: &[std::ffi::OsString], _: &mut dyn Write) -> (i32, Vec<u8>) {
        panic!("the program ran");
    }
    // SAFETY: the tests run on one thread, which alone reads the
    // environment.
    unsafe { std::env::set_var("PYTHONIOENCODING", "ascii") };
    let ended = main_with(&[], never);
    // SAFETY: as above.
    unsafe { std::env::remove_var("PYTHONIOENCODING") };
    assert_eq!(ended, 2);
}

/// Python's limit of an int's digits read as CPython reads
/// PYTHONINTMAXSTRDIGITS when it starts: 0 or at least 640, a C int of
/// `strtol`'s, after spaces and of a sign; of anything else, Python's
/// refusal to start.
#[test]
fn the_int_digits_limit_is_read_as_python_reads_it() {
    let read = |given: Option<&str>| int_max_str_digits_of(given.map(str::as_bytes));
    for (given, limit) in [
        (None, 4300),
        (Some(""), 4300),
        (Some("0"), 0),
        (Some("-0"), 0),
        (Some("640"), 640),
        (Some("+700"), 700),
        (Some(" \t\n\x0b\x0c\r5000"), 5000),
        (Some("0000000000000000000000000640"), 640),
        (Some("2147483647"), 2_147_483_647),
    ] {
        assert_eq!(read(given), Some(limit), "{given:?}");
    }
    for given in [
        "639",
        "1",
        "-1",
        "-640",
        "640 ",
        " ",
        "+",
        "-",
        "6_40",
        "0x280",
        "640.0",
        "2147483648",
        "99999999999999999999999",
        "\u{a0}640",
        "٦٤٠",
    ] {
        assert_eq!(read(Some(given)), None, "{given:?}");
    }
    assert!(int_max_str_digits_of(Some(b"64\xff")).is_none());
}

/// A program of a limit of an int's digits that Python refuses to start of
/// refused when it starts, exiting 1 as CPython does, before it runs anything; of one that
/// it takes, the limit that the program reads.
#[test]
fn a_program_of_a_refused_digits_limit_runs_nothing() {
    fn never(_: &[std::ffi::OsString], _: &mut dyn Write) -> (i32, Vec<u8>) {
        panic!("the program ran");
    }
    // SAFETY: the tests run on one thread, which alone reads the
    // environment.
    unsafe { std::env::set_var("PYTHONINTMAXSTRDIGITS", "100") };
    let ended = main_with(&[], never);
    assert_eq!(int_max_str_digits(), signoff_items::DEFAULT_MAX_DIGITS);
    // SAFETY: as above.
    unsafe { std::env::set_var("PYTHONINTMAXSTRDIGITS", "900") };
    assert_eq!(int_max_str_digits(), 900);
    // SAFETY: as above.
    unsafe { std::env::remove_var("PYTHONINTMAXSTRDIGITS") };
    assert_eq!(ended, 1);
    assert_eq!(int_max_str_digits(), signoff_items::DEFAULT_MAX_DIGITS);
}

/// A `PYTHONUTF8` that CPython refuses to start of refused when the
/// program starts, exiting 1, before it runs anything, though
/// `PYTHONIOENCODING` names UTF-8, as CPython checks it first.
#[test]
fn a_program_of_a_refused_utf8_mode_runs_nothing() {
    fn never(_: &[std::ffi::OsString], _: &mut dyn Write) -> (i32, Vec<u8>) {
        panic!("the program ran");
    }
    // SAFETY: the tests run on one thread, which alone reads the
    // environment.
    unsafe {
        std::env::set_var("PYTHONUTF8", "2");
        std::env::set_var("PYTHONIOENCODING", "utf-8");
    }
    let ended = std::panic::catch_unwind(|| main_with(&[], never));
    // SAFETY: as above.
    unsafe {
        std::env::remove_var("PYTHONUTF8");
        std::env::remove_var("PYTHONIOENCODING");
    }
    assert_eq!(ended.ok(), Some(1));
}

/// The variables that CPython 3.12 checks when it starts, each CPython's
/// own answer, of its status and its stderr: `PYTHONUTF8` but empty, 0 or 1,
/// first, though `PYTHONIOENCODING` names UTF-8; then
/// `PYTHONINTMAXSTRDIGITS`; then the stdout's encoding, this program's
/// refusal.
#[test]
fn startup_is_refused_as_cpython_refuses_it() {
    let utf8 = Err((1, UTF8_MODE_REFUSED.to_string()));
    let digits = Err((1, DIGITS_REFUSED.to_string()));
    let start = |given: &[(&str, &str)], encoding: Result<(), String>| {
        let variable = |name: &str| {
            given
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, value)| value.as_bytes().to_vec())
        };
        startup_of(&variable, || encoding)
    };
    for (given, answer) in [
        ("", Ok(())),
        ("0", Ok(())),
        ("1", Ok(())),
        ("2", utf8.clone()),
        (" 1", utf8.clone()),
        ("1 ", utf8.clone()),
        ("x", utf8.clone()),
        ("-1", utf8.clone()),
        ("01", utf8.clone()),
    ] {
        assert_eq!(start(&[("PYTHONUTF8", given)], Ok(())), answer, "{given:?}");
    }
    assert_eq!(start(&[], Ok(())), Ok(()));
    assert_eq!(
        start(
            &[("PYTHONUTF8", "2"), ("PYTHONIOENCODING", "utf-8")],
            Ok(())
        ),
        utf8
    );
    // Of several, the first that CPython checks.
    let unknown = || Err("ascii".to_string());
    assert_eq!(
        start(
            &[
                ("PYTHONUTF8", "x"),
                ("PYTHONINTMAXSTRDIGITS", "1"),
                ("PYTHONIOENCODING", "nope")
            ],
            unknown()
        ),
        utf8
    );
    assert_eq!(
        start(
            &[("PYTHONINTMAXSTRDIGITS", "1"), ("PYTHONIOENCODING", "nope")],
            unknown()
        ),
        digits
    );
    assert_eq!(
        start(&[("PYTHONINTMAXSTRDIGITS", "640")], unknown()),
        Err((2, "error: ascii\n".to_string()))
    );
    assert_eq!(
        UTF8_MODE_REFUSED,
        "Fatal Python error: preconfig_init_utf8_mode: invalid PYTHONUTF8 environment variable \
         value\nPython runtime state: preinitializing\n\n"
    );
    assert_eq!(
        DIGITS_REFUSED,
        "Fatal Python error: config_init_int_max_str_digits: PYTHONINTMAXSTRDIGITS: invalid \
         limit; must be >= 640 or 0 for unlimited.\nPython runtime state: preinitialized\n\n"
    );
}
