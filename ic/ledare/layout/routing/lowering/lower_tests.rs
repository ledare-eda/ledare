//! The program's command line, its exit statuses and its writes: a wrong
//! command line (2) and help (0), as lower.py's argparse reads them; a
//! request that it can't read (4), that doesn't decode, of no kind or that
//! its conversion refuses (1), in lower.py's words, a path that isn't UTF-8
//! among them; one that draws (0), its result and its trace the Python's;
//! a trace whose header or event can't be written (4), with no result; a
//! stdout that can't be written (4); and a result written whole or not at
//! all, beside it under a name as long as lower.py's, one whose write fails
//! partway (4) leaving the last.

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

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

/// A first request on sky130A of a wire up m1 from pin p to pin q, from
/// -10 to +10 um, beside metal of their net drawn before the routing 100 nm to its
/// right, joined to both pins (past_64_bits_test.py's `_tall_request` at a
/// height of 10 um): its decide pass draws.
fn wire_request() -> lowering::Request {
    use cell_rust_proto::ledare::{Rect, Shape};
    use circuit_rust_proto::ledare::{Netlist, Port, module, port};
    use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind as NodeKind;
    use graph_rust_proto::ledare::routing::{Node, Pin, Segment, pin, segment};
    let rect = |x0, y0, x1, y1| Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let shape = |r: Rect| Shape {
        layer: "m1".into(),
        net: "x".into(),
        rect: buffa::MessageField::some(r),
        ..Default::default()
    };
    let h = 10_000;
    let mut m = lowering::Request {
        completion: buffa::EnumValue::from(lowering::request::Completion::RULE),
        rules: buffa::MessageField::some(sky130a()),
        ..Default::default()
    };
    let circuit = m.circuit.get_or_insert_default();
    circuit.name = "review".into();
    let module = circuit.module.get_or_insert_default();
    module.name = "review".into();
    module.kind = buffa::EnumValue::from(module::Kind::MANUFACTURABLE);
    module.ports.push(Port {
        name: "x".into(),
        direction: buffa::EnumValue::from(port::Direction::INOUT),
        ..Default::default()
    });
    module.body = Some(module::Body::Netlist(Box::new(Netlist {
        nets: vec!["x".into()],
        ..Default::default()
    })));
    let placed = m.placed.get_or_insert_default();
    for r in [
        rect(240, -h, 380, h),
        rect(0, -h, 380, -h + 140),
        rect(0, h - 140, 380, h),
    ] {
        placed.shapes.push(shape(r));
    }
    placed.extent = buffa::MessageField::some(rect(0, -h, 380, h));
    let graph = m.graph.get_or_insert_default();
    for (name, y0, y1) in [("p", -h, -h + 140), ("q", h - 140, h)] {
        m.pins.push(placed_rust_proto::ledare::rows::Pin {
            name: name.into(),
            shape: buffa::MessageField::some(shape(rect(0, y0, 140, y1))),
            ..Default::default()
        });
        graph.nodes.push(Node {
            kind: Some(NodeKind::Pin(Box::new(Pin {
                name: name.into(),
                source: name.into(),
                native_area: buffa::EnumValue::from(pin::NativeArea::OFF),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    graph.segments.push(Segment {
        name: "wire".into(),
        layer: "m1".into(),
        start: "p".into(),
        end: "q".into(),
        direction: buffa::EnumValue::from(segment::Direction::UP),
        ..Default::default()
    });
    m.objects.get_or_insert_default();
    m
}

#[test]
fn a_request_that_draws_is_0_with_the_wire_and_its_trace() {
    // A wire between two pins (`wire_request`), whose decide pass draws:
    // its points stand at the two pins' centres (70 nm inside each end).
    // Both pins fix x at 70 nm. `--trace` writes the request's trace, of
    // its entry, beside the result; what its events hold is no part of the
    // result's contract.
    let here = directory("drawn");
    let message = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(wire_request()))),
        ..Default::default()
    };
    let (status, out, err) = ran(
        &["--trace=traces", "-", "-"],
        &here,
        &message.encode_to_vec(),
    );
    assert_eq!((status, err.as_str()), (0, ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    let Some(Given::Drawn(drawn)) = result.result else {
        panic!("a drawing");
    };
    assert_eq!(
        drawn
            .points
            .iter()
            .map(|p| (p.name.as_str(), p.x, p.y))
            .collect::<Vec<_>>(),
        [("p", 70, -9930), ("q", 70, 9930)]
    );
    // The existing metal is 100 nm to the right of this wire. The two
    // pins join it to that metal, so the lowering fills that subspacing
    // gap along their common height. The wire's end caps reach 70 nm past
    // its points, to the pins' outer edges. No via or detour was requested.
    let shapes: Vec<_> = drawn
        .shapes
        .iter()
        .map(|owned| {
            let shape = owned.shape.as_option().expect("a shape");
            let r = shape.rect.as_option().expect("a rectangle");
            (
                owned.owner.as_str(),
                shape.layer.as_str(),
                shape.net.as_str(),
                (r.x0, r.y0, r.x1, r.y1),
            )
        })
        .collect();
    assert_eq!(
        shapes,
        [
            ("$native_fill:wire:0", "m1", "x", (140, -10000, 240, 10000)),
            ("wire", "m1", "x", (0, -10000, 140, 10000)),
        ]
    );
    let written = std::fs::read(here.join("traces").join("0.first.binpb")).expect("its trace");
    let trace = Trace::decode_from_slice(&written).expect("a trace");
    assert_eq!(trace.entry, "first");
    assert!(!trace.events.is_empty());
}

// Linux x86-64's rlimit and RLIMIT_FSIZE (sys/resource.h), the one platform
// that the build targets. Only the child gets the limit; the test runner's
// writes and signal dispositions stay its own.
#[repr(C)]
struct FileSizeLimit {
    current: u64,
    maximum: u64,
}

unsafe extern "C" {
    fn setrlimit(resource: c_int, limit: *const FileSizeLimit) -> c_int;
}

/// The program as its own binary, to run as a process.
fn program() -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    runfiles
        .rlocation("_main/ic/ledare/layout/routing/lowering/lower_binary")
        .expect("the program")
}

/// A first request of a descriptor of no layout rules, "toy", its circuit,
/// placement and graph empty: its rules' failure, before any trace event
/// or solve.
fn ruleless() -> lowering::Request {
    let mut first = lowering::Request {
        completion: buffa::EnumValue::from(lowering::request::Completion::RULE),
        ..Default::default()
    };
    first.rules.get_or_insert_default().name = "toy".into();
    first
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    first.placed.get_or_insert_default();
    first.graph.get_or_insert_default();
    first
}

/// The program run as its own process in `here` on `argv`, `request` on
/// its stdin, under a file-size limit of `limit` bytes (RLIMIT_FSIZE, 1)
/// that only the child gets: its exit status, stdout and stderr.
fn ran_limited(
    here: &Path,
    argv: &[&str],
    request: &[u8],
    limit: u64,
) -> (Option<i32>, Vec<u8>, String) {
    let mut command = Command::new(program());
    command
        .args(argv)
        .current_dir(here)
        .env("BUILD_WORKING_DIRECTORY", here)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: after fork this calls only setrlimit, which needs no
    // allocation or lock; its argument is a live C-layout value.
    unsafe {
        command.pre_exec(move || {
            let limit = FileSizeLimit {
                current: limit,
                maximum: limit,
            };
            if setrlimit(1, &limit) == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        });
    }
    let mut child = command.spawn().expect("the program started");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(request)
        .expect("the request written");
    let output = child.wait_with_output().expect("the program finished");
    let err = String::from_utf8(output.stderr).expect("text");
    (output.status.code(), output.stdout, err)
}

/// Fail a trace's write at `limit` bytes, checking the program's contract
/// for stdout, a new result file and an existing one. Return the trace so
/// far, to distinguish a header failure from an event failure.
fn trace_write_fails(name: &str, first: lowering::Request, limit: u64) -> Vec<u8> {
    let here = directory(name);
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(first))),
        ..Default::default()
    }
    .encode_to_vec();
    let result_path = here.join("result.binpb");
    for (result, previous) in [
        ("-", None),
        ("result.binpb", None),
        ("result.binpb", Some(&b"last result"[..])),
    ] {
        if let Some(previous) = previous {
            std::fs::write(&result_path, previous).expect("the last result");
        }
        let (status, out, err) =
            ran_limited(&here, &["--trace=traces", "-", result], &request, limit);
        // Trace I/O is the program's own failure (4), even when lowering
        // could return a result. It stops before writing that result, to
        // stdout or a file alike, so the previous result stays unchanged.
        assert_eq!((status, out), (Some(4), Vec::new()), "{result}: {err}");
        // Name the trace, not a result-file write that the same limit
        // could also stop if the trace's error were ignored.
        assert!(
            err.starts_with(&format!(
                "lower: can't write {}: ",
                here.join("traces").display()
            )),
            "{result}: {err}"
        );
        match previous {
            Some(previous) => assert_eq!(
                std::fs::read(&result_path).expect("the last result"),
                previous
            ),
            None => assert!(!result_path.exists()),
        }
    }
    std::fs::read(here.join("traces/0.first.binpb")).expect("the trace so far")
}

#[test]
fn a_result_whose_write_fails_partway_is_4_and_leaves_the_last() {
    // The ruleless request's result, its rules' failure, is 44 bytes:
    // Result's `failure` (field 5) holds Failure's `invalid` (7), which
    // holds its `kind`, TECH_ERROR (2), a tag and a byte, and its `text`,
    // "toy's descriptor has no layout rules", a tag, a length and 36
    // bytes, 40 in all; each message around it adds a tag and a one-byte
    // length, 42 and then 44.
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(ruleless()))),
        ..Default::default()
    }
    .encode_to_vec();
    let here = directory("result_cut_short");
    let (status, whole, err) = ran(&["-", "-"], &here, &request);
    assert_eq!((status, whole.len(), err.as_str()), (0, 44, ""));
    // Under a limit of 32 bytes, which nothing else that the program
    // writes meets (its request comes on stdin, and it writes no trace),
    // the temporary's first write takes 32 of the 44 bytes and the next,
    // at the limit, fails with EFBIG (27), SIGXFSZ ignored: the result's
    // write fails partway, a part of it written. The program says so and
    // exits 4, and removes the temporary rather than putting its part in
    // the last result's place: the last result stays, byte for byte, and
    // alone.
    let path = here.join("result.binpb");
    std::fs::write(&path, b"the last result").expect("the last result");
    let (status, out, err) = ran_limited(&here, &["-", "result.binpb"], &request, 32);
    assert_eq!(
        (status, out, err),
        (
            Some(4),
            Vec::new(),
            format!(
                "lower: can't write result.binpb: {}\n",
                io::Error::from_raw_os_error(27)
            )
        )
    );
    assert_eq!(
        std::fs::read(&path).expect("the last result"),
        b"the last result"
    );
    let names: Vec<OsString> = std::fs::read_dir(&here)
        .expect("listed")
        .map(|e| e.expect("an entry").file_name())
        .collect();
    assert_eq!(names, [OsString::from("result.binpb")]);
}

#[test]
fn a_trace_header_that_cant_be_written_is_4_and_leaves_no_result() {
    // A first request's header is a string field: its tag, its length and
    // "first" (seven bytes). A one-byte file limit allows only the tag.
    // No layout rules means refusal before any event: a later event's
    // write must not mask a header error that the program ignored.
    let written = trace_write_fails("trace_header_failed", ruleless(), 1);
    assert_eq!(written, [0x0a]);
}

#[test]
fn a_stdout_that_cant_be_written_is_4_and_says_so() {
    // The ruleless request, refused as its rules are built: where stdout
    // takes it, its result is that failure, exit 0. Where stdout can't, a
    // full device (a write to /dev/full fails with ENOSPC, 28) or a pipe
    // whose reader is gone (EPIPE, 32, as Rust's runtime ignores SIGPIPE,
    // so the write fails rather than the signal ending the program), the
    // result is lost, which is the program's own I/O: exit 4, stderr naming
    // stdout, `-`, and the write's error, and nothing else. Neither keeps a
    // byte of what was written to it.
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(ruleless()))),
        ..Default::default()
    }
    .encode_to_vec();
    let here = directory("stdout");
    let ran = |stdout: Stdio, reader_gone: bool| {
        let mut child = Command::new(program())
            .args(["-", "-"])
            .current_dir(&here)
            .env("BUILD_WORKING_DIRECTORY", &here)
            .stdin(Stdio::piped())
            .stdout(stdout)
            .stderr(Stdio::piped())
            .spawn()
            .expect("the program started");
        if reader_gone {
            // Before the request is written, so before the program, which
            // reads the whole request first, writes anything.
            drop(child.stdout.take());
        }
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(&request)
            .expect("the request written");
        let output = child.wait_with_output().expect("the program finished");
        let err = String::from_utf8(output.stderr).expect("text");
        (output.status.code(), output.stdout, err)
    };
    let (status, out, err) = ran(Stdio::piped(), false);
    assert_eq!((status, err.as_str()), (Some(0), ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Invalid(invalid)) = &failure.failure
    else {
        panic!("invalid: {failure:?}");
    };
    assert_eq!(
        (invalid.kind.as_known(), invalid.text.as_str()),
        (
            Some(lowering::invalid::Kind::TECH_ERROR),
            "toy's descriptor has no layout rules"
        )
    );
    let full = File::options()
        .write(true)
        .open("/dev/full")
        .expect("the full device");
    for (stdout, reader_gone, error) in [(Stdio::from(full), false, 28), (Stdio::piped(), true, 32)]
    {
        let (status, _, err) = ran(stdout, reader_gone);
        assert_eq!(
            (status, err),
            (
                Some(4),
                format!(
                    "lower: can't write -: {}\n",
                    io::Error::from_raw_os_error(error)
                )
            ),
            "reader gone: {reader_gone}"
        );
    }
}

#[test]
fn a_trace_event_that_cant_be_written_is_4_and_leaves_no_result() {
    // The same seven-byte header fits whole, leaving no room for the
    // wire request's first assembled event. The trace is still a readable
    // header, but its failed append must prevent the wire's result.
    let header = Trace {
        entry: "first".into(),
        ..Default::default()
    }
    .encode_to_vec();
    let written = trace_write_fails("trace_event_failed", wire_request(), header.len() as u64);
    let trace = Trace::decode_from_slice(&written).expect("the whole header");
    assert_eq!((trace.entry.as_str(), trace.events.len()), ("first", 0));
}

#[test]
fn an_unexpected_panic_is_3_and_leaves_no_result() {
    // No accepted request is meant to cause a bug. Inject one through the
    // program's reader: main's same guard must catch it before a result
    // replaces the last file, rather than turning it into a failure of
    // the request (which would exit 0 and write a result).
    struct Panicking;
    impl Read for Panicking {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("a bug");
        }
    }
    let here = directory("panicked");
    let path = here.join("result.binpb");
    std::fs::write(&path, b"last result").expect("written");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = guarded(|| {
        run(
            &args(&["-", "result.binpb"]),
            &here,
            &mut Panicking,
            &mut out,
            &mut err,
        )
    });
    assert_eq!((status, out), (3, Vec::new()));
    assert_eq!(
        std::fs::read(path).expect("the last result"),
        b"last result"
    );
}

#[test]
fn a_refusal_of_the_assembly_is_its_result_written_whole() {
    // The written drawing request's first request, its order naming an
    // object that the request doesn't hold, which the assembly refuses
    // (graph_orders.py's `graph_orders`), as the Python does: the refusal
    // its result, and its trace no event, the assembly's ending in it.
    let mut drawing = lowering::Drawing::decode_from_slice(&drawing()).expect("the drawing");
    drawing.first.get_or_insert_default().rules = buffa::MessageField::some(sky130a());
    let first = drawing.first.as_option().expect("a first request").clone();
    let message = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(first))),
        ..Default::default()
    };
    let here = directory("assembly_refused");
    let (status, out, err) = ran(
        &["--trace=traces", "-", "-"],
        &here,
        &message.encode_to_vec(),
    );
    assert_eq!((status, err.as_str()), (0, ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Refused(refused)) = &failure.failure
    else {
        panic!("a refusal: {failure:?}");
    };
    assert_eq!(
        (refused.kind.as_known(), refused.text.as_str()),
        (
            Some(lowering::refused::Kind::REQUEST),
            "orders[0]: unknown or empty object row.lower"
        )
    );
    let written = std::fs::read(here.join("traces/0.first.binpb")).expect("its trace");
    let trace = Trace::decode_from_slice(&written).expect("a trace");
    assert_eq!((trace.entry.as_str(), trace.events.len()), ("first", 0));
}

/// A file of the runfiles, by its place in them, as `native_test` passes
/// on no environment.
fn runfile(path: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    std::fs::read(runfiles.rlocation(path).expect("the file")).expect("its bytes")
}

/// testdata/drawing.txtpb, which the build writes as its binary.
fn drawing() -> Vec<u8> {
    runfile("_main/ic/ledare/layout/routing/lowering/drawing.binpb")
}

/// sky130A's descriptor.
fn sky130a() -> pdk_rust_proto::ledare::Pdk {
    pdk_rust_proto::ledare::Pdk::decode_from_slice(&runfile("_main/ic/ledare/pdk/sky130A.binpb"))
        .expect("a descriptor")
}

#[test]
fn a_failure_on_the_way_is_its_result_written_whole() {
    // The written drawing request's first request, of a descriptor of no
    // layout rules: the rules' failure (lower_test's and the passes' own
    // cases hold its words to the Python's), written as the result, exit
    // 0, to a file and to stdout alike, its trace begun.
    let drawing = lowering::Drawing::decode_from_slice(&drawing()).expect("the drawing");
    let first = drawing.first.as_option().expect("a first request").clone();
    let message = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(first))),
        ..Default::default()
    };
    let here = directory("failed");
    let (status, out, err) = ran(
        &["--trace=traces", "-", "result.binpb"],
        &here,
        &message.encode_to_vec(),
    );
    assert_eq!((status, out.len(), err.as_str()), (0, 0, ""));
    let written = std::fs::read(here.join("result.binpb")).expect("the result");
    let result = lowering::Result::decode_from_slice(&written).expect("a result");
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Invalid(invalid)) = &failure.failure
    else {
        panic!("invalid: {failure:?}");
    };
    assert_eq!(
        (invalid.kind.as_known(), invalid.text.as_str()),
        (
            Some(lowering::invalid::Kind::TECH_ERROR),
            "toy's descriptor has no layout rules"
        )
    );
    let trace = std::fs::read(here.join("traces").join("0.first.binpb")).expect("its trace");
    assert_eq!(
        Trace::decode_from_slice(&trace).expect("a trace").entry,
        "first"
    );
    let (status, out, _) = ran(&["-", "-"], &here, &message.encode_to_vec());
    assert_eq!((status, out), (0, written));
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
    // The program must report that same write refusal as its own I/O,
    // exit 4, after lowering a valid request; no result goes to stdout.
    let request = lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(wire_request()))),
        ..Default::default()
    };
    let (status, out, err) = ran(&["-", "taken"], &here, &request.encode_to_vec());
    assert_eq!(
        (
            status,
            out.len(),
            err.starts_with("lower: can't write taken:")
        ),
        (4, 0, true)
    );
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

#[test]
fn no_room_is_its_result_written_whole() {
    // The written room's request, its failed request the written drawing
    // request's first, of sky130A's rules and no native rows: no room
    // (lower.py's `no_room`), exit 0.
    let mut room = lowering::RoomRequest::decode_from_slice(&runfile(
        "_main/ic/ledare/layout/routing/lowering/room_request.binpb",
    ))
    .expect("the room's request");
    let drawing = lowering::Drawing::decode_from_slice(&drawing()).expect("the drawing");
    let mut first = drawing.first.as_option().expect("a first request").clone();
    first.rules = buffa::MessageField::some(sky130a());
    first.placed.get_or_insert_default().native_rows = buffa::MessageField::none();
    room.request = buffa::MessageField::some(first);
    let message = lowering::LoweringRequest {
        request: Some(Kind::Room(Box::new(room))),
        ..Default::default()
    };
    let here = directory("no_room");
    let (status, out, err) = ran(&["-", "-"], &here, &message.encode_to_vec());
    assert_eq!((status, err.as_str()), (0, ""));
    let result = lowering::Result::decode_from_slice(&out).expect("a result");
    assert_eq!(result.result, Some(Given::NoRoom(true)));
}
