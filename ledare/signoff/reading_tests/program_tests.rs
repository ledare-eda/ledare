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
