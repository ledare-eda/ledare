// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's results that results_messages_test.py's tests of a failed
//! lowering read, and the room's request between them that the drawing asks,
//! written as textprotos into routing/lowering/testdata/:
//! each made by the lowering's program (lowering_cases' `result_of`) of the
//! requests that room_of.rs builds of room_of_test.py's case, M1's row
//! above M2's and vss's tap at their least, pinned, too narrow for x's wide
//! track that an order holds between them; the room's request the
//! drawing's own (draw_lowering's `room_request_of`, rows_cases'
//! `room_request`); and each written as protobuf's text format by protoc
//! (`--decode`), after its header, and formatted as the repository's
//! textproto formatter formats it (clang-format, of
//! tools/format/textproto_format.py's style). So the fixtures hold what the
//! Rust lowering gives, and no Python makes them.
//!
//!     bazel run //ledare/layout/draw/lowering_cases:results_fixtures
//!
//! writes them into the source tree. Its test (`results_fixtures_test`)
//! holds each checked-in fixture, its text whole, to what this writes now.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use buffa::Message;
use lowering_cases::{first, result_of};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::__buffa::oneof::{
    lowering_request::Request as Asked, result::Result as Gave,
};
use rows_cases::room_of::{failed, half_pinned};
use rows_cases::room_request;

/// Where the fixtures stand in the source tree.
const TESTDATA: &str = "ledare/layout/routing/lowering/testdata";

/// The proto file of the fixtures' messages.
const PROTO: &str = "ledare/layout/routing/lowering/lowering.proto";

/// The style by which the repository formats a textproto, as
/// tools/format/textproto_format.py's `_STYLE` gives it, so that what this
/// writes is what `bazel run //:format` would leave as it is.
const STYLE: &str = "{BasedOnStyle: Google, Language: TextProto, ColumnLimit: 80}";

/// A fixture: its file's name, its message's full name, what its header
/// says of how it was made, and its message's bytes.
struct Fixture {
    name: &'static str,
    message: &'static str,
    made: &'static str,
    bytes: Vec<u8>,
}

/// The failure of `result`, which must be one.
fn failure(result: &lowering::Result) -> lowering::Failure {
    match &result.result {
        Some(Gave::Failure(failure)) => (**failure).clone(),
        other => panic!("a failure: {other:?}"),
    }
}

/// The fixtures, in their order: of the failed first request, its failure
/// and the room's request that the drawing writes of it, and the room that
/// the lowering finds; and of the first request of the first pin alone, its
/// refusal.
fn fixtures() -> Vec<Fixture> {
    let request = failed();
    let result = result_of(&first(request.clone()));
    let asked = room_request(&request, &result);
    let Some(Asked::Room(room_request)) = &asked.request else {
        panic!("a room's request: {asked:?}");
    };
    let room = match result_of(&asked).result {
        Some(Gave::Room(room)) => *room,
        other => panic!("a room: {other:?}"),
    };
    let refused = result_of(&first(half_pinned()));
    vec![
        Fixture {
            name: "failed_conflict.txtpb",
            message: "ledare.lowering.Failure",
            made: "The failure of the first request of room_of.rs's `failed`: x's wide m2 track,\n\
                   ordered between M1's row and M2's, pinned at their least, which can't hold\n\
                   there. results_messages_test.py's `FailureMessagesTest` raises it again.",
            bytes: failure(&result).encode_to_vec(),
        },
        Fixture {
            name: "failed_room_request.txtpb",
            message: "ledare.lowering.RoomRequest",
            made: "The room's request of that failure, as the drawing asks it (draw_lowering's\n\
                   `room_request_of`): the first request, its conflict, orders and crossings.\n\
                   results_fixtures_test holds it to the request that the drawing asks now.",
            bytes: room_request.encode_to_vec(),
        },
        Fixture {
            name: "failed_room.txtpb",
            message: "ledare.lowering.Room",
            made: "The room that the lowering's program finds of that request: the rows' gaps.\n\
                   results_messages_test.py's `ResultsMessagesTest` takes it both ways.",
            bytes: room.encode_to_vec(),
        },
        Fixture {
            name: "refused_request.txtpb",
            message: "ledare.lowering.Failure",
            made: "The failure of the first request of room_of.rs's `half_pinned`: the track at\n\
                   its first pin alone, its second terminal of no pin, which the lowering\n\
                   refuses. results_messages_test.py's `FailureMessagesTest` raises it again.",
            bytes: failure(&refused).encode_to_vec(),
        },
    ]
}

/// The runfiles' file of `variable`'s rlocation.
fn runfile(variable: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the runfiles");
    let rlocation = std::env::var(variable).unwrap_or_else(|_| panic!("{variable}'s rlocation"));
    runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{variable}'s file in the runfiles"))
}

/// What `program` run with `arguments` writes of `input` given it, which
/// must succeed.
fn piped(program: &Path, arguments: &[String], input: &[u8], what: &str) -> Vec<u8> {
    let mut running = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{what}: {error}"));
    {
        use std::io::Write;
        let mut stdin = running.stdin.take().expect("its stdin");
        stdin.write_all(input).expect("its input written");
    }
    let ran = running.wait_with_output().expect("its output");
    assert!(
        ran.status.success(),
        "{what}: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    ran.stdout
}

/// `fixture`'s text: its header, what it says of how it was made, and its
/// message in protobuf's text format as protoc writes it, formatted as the
/// repository formats a textproto.
fn text(fixture: &Fixture) -> String {
    let decoded = piped(
        &runfile("PROTOC"),
        &[
            format!(
                "--descriptor_set_in={}",
                runfile("LOWERING_DESCRIPTORS").display()
            ),
            format!("--decode={}", fixture.message),
            PROTO.into(),
        ],
        &fixture.bytes,
        &format!("{}: protoc", fixture.name),
    );
    let made: String = fixture
        .made
        .lines()
        .map(|line| format!("# {}\n", line.trim_start()))
        .collect();
    let text = format!(
        "# SPDX-FileCopyrightText: Lumiary AB\n# SPDX-License-Identifier: GPL-3.0-only\n\n\
         # proto-file: {PROTO}\n# proto-message: {}\n#\n{made}#\n# Written by //ledare/layout/draw/lowering_cases:results_fixtures, of the\n# Rust lowering's results; run it again where the lowering's results move.\n\n{}",
        fixture.message,
        String::from_utf8(decoded).expect("protoc's text")
    );
    let formatted = piped(
        &runfile("CLANG_FORMAT"),
        &[
            "--assume-filename=message.textproto".into(),
            format!("--style={STYLE}"),
        ],
        text.as_bytes(),
        &format!("{}: clang-format", fixture.name),
    );
    String::from_utf8(formatted).expect("clang-format's text")
}

/// Each fixture's path under `root` and its text.
fn written(root: &Path) -> Vec<(PathBuf, String)> {
    fixtures()
        .iter()
        .map(|fixture| (root.join(TESTDATA).join(fixture.name), text(fixture)))
        .collect()
}

fn main() -> ExitCode {
    let Some(root) = std::env::var_os("BUILD_WORKSPACE_DIRECTORY") else {
        eprintln!("results_fixtures: run it by `bazel run`, which names the source tree");
        return ExitCode::from(2);
    };
    for (path, text) in written(Path::new(&root)) {
        if let Err(error) = std::fs::write(&path, text) {
            eprintln!("results_fixtures: {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
        println!("{}", path.display());
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each checked-in fixture is, its text whole, what the program writes
    /// of the lowering's results now.
    #[test]
    fn the_checked_in_fixtures_are_what_the_lowering_gives() {
        let runfiles = runfiles::Runfiles::create().expect("the runfiles");
        for (path, text) in written(Path::new("_main")) {
            let rlocation = path.to_str().expect("a path of UTF-8");
            let found = runfiles
                .rlocation(rlocation)
                .unwrap_or_else(|| panic!("{rlocation} in the runfiles"));
            let checked_in = std::fs::read_to_string(&found).expect("the fixture");
            assert_eq!(
                checked_in, text,
                "{rlocation}: run //ledare/layout/draw/lowering_cases:results_fixtures again"
            );
        }
    }
}
