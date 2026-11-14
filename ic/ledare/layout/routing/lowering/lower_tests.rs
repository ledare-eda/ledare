//! The program's command line, its exit statuses and its writes: a wrong
//! command line (2) and help (0), as lower.py's argparse reads them; a
//! request that it can't read (4), that doesn't decode, of no kind or that
//! its conversion refuses (1), in lower.py's words, a path that isn't UTF-8
//! among them; one that it can't lower yet (3), its trace begun; and a
//! result written whole or not at all, beside it under a name as long as
//! lower.py's.

use std::os::unix::fs::PermissionsExt;

use super::*;

fn args(given: &[&str]) -> Vec<OsString> {
    given.iter().map(OsString::from).collect()
}

/// The program run on `argv` in `here` with `input` on stdin: its status,
/// stdout and stderr.
fn ran(argv: &[&str], here: &Path, input: &[u8]) -> (u8, Vec<u8>, String) {
    ran_os(&args(argv), here, input)
}

fn ran_os(argv: &[OsString], here: &Path, input: &[u8]) -> (u8, Vec<u8>, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(argv, here, &mut &input[..], &mut out, &mut err);
    (status, out, String::from_utf8(err).expect("text"))
}

/// A directory of the test's own.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).expect("a directory");
    made
}

#[test]
fn the_command_line_is_read_as_lower_py_reads_its_own() {
    let lower = |request: &str, result: &str, trace: Option<&str>| Asked::Lower {
        request: request.into(),
        result: result.into(),
        trace: trace.map(OsString::from),
    };
    assert_eq!(asked(&args(&["-", "-"])), lower("-", "-", None));
    assert_eq!(
        asked(&args(&["--trace=t", "a", "b"])),
        lower("a", "b", Some("t"))
    );
    assert_eq!(
        asked(&args(&["a", "--trace", "t", "b"])),
        lower("a", "b", Some("t"))
    );
    assert_eq!(asked(&args(&["--", "-x", "b"])), lower("-x", "b", None));
    assert_eq!(asked(&args(&["a", "-h"])), Asked::Help);
    for (wrong, why) in [
        (
            &["only-one"][..],
            "the following arguments are required: result",
        ),
        (
            &[][..],
            "the following arguments are required: request, result",
        ),
        (&["a", "b", "c"][..], "unrecognized arguments: c"),
        (&["--tr=t", "a", "b"][..], "unrecognized arguments: --tr=t"),
        (
            &["a", "b", "--trace"][..],
            "argument --trace: expected one argument",
        ),
    ] {
        assert_eq!(asked(&args(wrong)), Asked::Wrong(why.into()), "{wrong:?}");
    }
}

#[test]
fn a_wrong_command_line_is_2_and_help_0() {
    let here = directory("usage");
    let (status, out, err) = ran(&["only-one"], &here, b"");
    assert_eq!((status, out.len()), (2, 0));
    assert!(err.starts_with("usage: lower "), "{err}");
    let (status, out, err) = ran(&["--help"], &here, b"");
    assert_eq!((status, err.as_str()), (0, ""));
    assert!(
        String::from_utf8(out)
            .expect("text")
            .starts_with("usage: lower ")
    );
}

#[test]
fn a_request_that_it_cant_read_is_4() {
    let here = directory("unread");
    let (status, out, err) = ran(&["missing.binpb", "-"], &here, b"");
    assert_eq!((status, out.len()), (4, 0));
    assert!(
        err.starts_with("lower: can't read missing.binpb: "),
        "{err}"
    );
}

#[test]
fn a_malformed_request_is_1_in_lower_pys_words() {
    let here = directory("malformed");
    // Bytes that don't decode: a field of wire type 7, which none has.
    let (status, _, err) = ran(&["-", "-"], &here, &[0x0f]);
    assert_eq!(status, 1);
    assert!(err.starts_with("lower: can't decode -: "), "{err}");
    // No kind, and a first request whose conversion refuses it, in the
    // words that lower.py writes (lower_test's cases, the conversion's
    // held to the Python's by the crate `messages`' tests).
    let unset = lowering::LoweringRequest::default().encode_to_vec();
    let (status, _, err) = ran(&["-", "-"], &here, &unset);
    assert_eq!(
        (status, err.as_str()),
        (
            1,
            "lower: - is malformed: request: its kind (first, drawing, room or needed_room) \
             is unset\n"
        )
    );
    let first = lowering::LoweringRequest {
        request: Some(Kind::First(Box::default())),
        ..Default::default()
    };
    std::fs::write(here.join("first.binpb"), first.encode_to_vec()).expect("written");
    let (status, out, err) = ran(&["first.binpb", "out.binpb"], &here, b"");
    assert_eq!(
        (status, out.len(), err.as_str()),
        (
            1,
            0,
            "lower: first.binpb is malformed: request.rules: unset\n"
        )
    );
    assert!(!here.join("out.binpb").exists());
}

#[test]
fn a_request_that_it_cant_lower_yet_is_3_its_trace_begun() {
    // The written drawing request's first request, which the conversion
    // takes.
    let drawing = lowering::Drawing::decode_from_slice(&drawing()).expect("the drawing");
    let first = drawing.first.as_option().expect("a first request").clone();
    let here = directory("not_yet");
    for (request, entry) in [
        (Kind::First(Box::new(first.clone())), "first"),
        (Kind::NeededRoom(Box::new(first)), "needed_room"),
        (Kind::Drawing(Box::new(drawing)), "drawing"),
    ] {
        let message = lowering::LoweringRequest {
            request: Some(request),
            ..Default::default()
        };
        let traces = here.join(entry);
        let trace_arg = format!("--trace={entry}");
        let (status, out, err) = ran(&[&trace_arg, "-", "-"], &here, &message.encode_to_vec());
        assert_eq!(
            (status, out.len(), err),
            (3, 0, format!("lower: {entry} not yet ported\n"))
        );
        let written = std::fs::read(traces.join(format!("0.{entry}.binpb"))).expect("its trace");
        let trace = Trace::decode_from_slice(&written).expect("a trace");
        assert_eq!((trace.entry.as_str(), trace.events.len()), (entry, 0));
    }
}

/// testdata/drawing.txtpb, which the build writes as its binary, by its
/// place in the runfiles, as `native_test` passes on no environment.
fn drawing() -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = "_main/ic/ledare/layout/routing/lowering/drawing.binpb";
    std::fs::read(runfiles.rlocation(path).expect("the file")).expect("its bytes")
}

#[test]
fn a_result_is_written_whole_or_not_at_all() {
    let here = directory("written");
    let path = here.join("result.binpb");
    written(&path, b"first").expect("written");
    written(&path, b"second").expect("written again");
    assert_eq!(std::fs::read(&path).expect("read"), b"second");
    // As open() makes a file: for its owner, group and others, as the umask
    // lets, which is at most 0o666.
    let mode = std::fs::metadata(&path)
        .expect("its mode")
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0);
    assert_eq!(mode & 0o600, 0o600);
    // A place that it can't replace, a directory: what was there stays, and
    // nothing is left beside it.
    let taken = here.join("taken");
    std::fs::create_dir(&taken).expect("a directory");
    std::fs::write(taken.join("inside"), b"kept").expect("written");
    assert!(written(&taken, b"lost").is_err());
    assert_eq!(std::fs::read(taken.join("inside")).expect("kept"), b"kept");
    let left: Vec<String> = std::fs::read_dir(&here)
        .expect("listed")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| n.ends_with(".partial"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // A directory that isn't there: nothing written.
    assert!(written(&here.join("missing").join("result.binpb"), b"x").is_err());
}

#[test]
fn a_path_that_isnt_utf8_is_read_as_its_bytes() {
    // An empty request, of no kind, at a name with a byte that isn't UTF-8:
    // malformed (1), as lower.py's surrogates read it, not a panic.
    let here = directory("bytes");
    let name = OsString::from_vec(b"request-\xff.binpb".to_vec());
    std::fs::write(here.join(&name), b"").expect("written");
    let (status, out, err) = ran_os(&[name, "-".into()], &here, b"");
    assert_eq!((status, out.len()), (1, 0));
    assert!(
        err.starts_with("lower: request-\u{fffd}.binpb is malformed: request: its kind"),
        "{err}"
    );
}

#[test]
fn a_result_takes_a_name_as_long_as_lower_py_takes() {
    // Its temporary, `.<name>.<eight>.partial`, as long as mkstemp's: 18
    // bytes past the name, which a name of 237 bytes keeps within a file
    // name's 255 and one of 238 passes, so that it fails (ENAMETOOLONG)
    // where lower.py fails, nothing left beside it.
    let here = directory("long");
    let long = here.join("x".repeat(237));
    written(&long, b"kept").expect("written");
    assert_eq!(std::fs::read(&long).expect("read"), b"kept");
    let longer = here.join("y".repeat(238));
    let failed = written(&longer, b"lost").expect_err("a name too long");
    assert_eq!(failed.raw_os_error(), Some(36), "{failed}");
    let names: Vec<OsString> = std::fs::read_dir(&here)
        .expect("listed")
        .map(|e| e.expect("an entry").file_name())
        .collect();
    assert_eq!(names, [OsString::from("x".repeat(237))]);
    // A temporary's form: eight of mkstemp's letters between the dots.
    let (temporary, file) = beside(&here, OsStr::new("r")).expect("made");
    drop(file);
    let made = temporary
        .file_name()
        .expect("a name")
        .to_str()
        .expect("text");
    assert_eq!((&made[..3], &made[11..]), (".r.", ".partial"), "{made}");
    assert!(made[3..11].bytes().all(|b| LETTERS.contains(&b)), "{made}");
}
