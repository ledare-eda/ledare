// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing's cases that the Python's tests lowered through lowered.py,
//! built in Rust (proposals/done/layout_in_rust.md, step 17): each case's
//! requests, in the order that its Python test made them, built of the
//! same inputs, which the cases' tests (cases_test) run through the
//! lowering's program as lowered.py's `result_of` ran them, and which
//! their parity gate held byte for byte to the requests that the Python's
//! tests made at a base until step 17 deleted it with the recorders. A
//! test's library alone, which no action's program links.

#[path = "../testing/request_testing.rs"]
pub mod request_testing;

pub mod end_rooms;
pub mod hand_written;
pub mod no_rows;
pub mod plate_reach;
pub mod segments;
pub mod sides;

use std::ffi::OsString;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use buffa::Message;
use lowering_rust_proto::ledare::lowering;

pub use lowering::__buffa::oneof::lowering_request::Request as Kind;
pub use lowering::__buffa::oneof::result::Result as Given;

/// The bytes of the test's data file that the variable `variable` names by
/// its rlocation path.
pub fn testdata(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("an rlocation path");
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

/// A first request of `m`.
pub fn first(m: lowering::Request) -> lowering::LoweringRequest {
    lowering::LoweringRequest {
        request: Some(Kind::First(Box::new(m))),
        ..Default::default()
    }
}

/// The room that `m` needs (`needed_room`).
pub fn needed_room(m: lowering::Request) -> lowering::LoweringRequest {
    lowering::LoweringRequest {
        request: Some(Kind::NeededRoom(Box::new(m))),
        ..Default::default()
    }
}

/// The lowering's program's result of `request`, run as a process of its
/// own as lowered.py's `result_of` ran it: the request on its stdin and the
/// result on its stdout, given no flag, so at a build's limits; and read as
/// lowered.py's caller's side read it (`read`). A run that writes no
/// result, which the Python raised as the program's error, fails the test;
/// a case that expects one reads it by `malformed`.
pub fn result_of(request: &lowering::LoweringRequest) -> lowering::Result {
    let ran = run(request);
    assert!(
        ran.status.success(),
        "the lowering's program ended {}: {}",
        ran.status,
        String::from_utf8_lossy(&ran.stderr)
    );
    let result = lowering::Result::decode_from_slice(&ran.stdout).expect("a result");
    read(&result);
    result
}

/// The words in which the lowering's program refused `request` as
/// malformed, which lowered.py raised as a ProgramError: the program ended
/// 1, writing no result, its words on stderr, without the line's end; any
/// other end fails the test.
pub fn malformed(request: &lowering::LoweringRequest) -> String {
    let ran = run(request);
    assert_eq!(
        ran.status.code(),
        Some(1),
        "the program ended {}",
        ran.status
    );
    assert!(ran.stdout.is_empty(), "no result");
    String::from_utf8(ran.stderr)
        .expect("words of UTF-8")
        .trim_end_matches('\n')
        .to_string()
}

/// The lowering's program run on `request`, as lowered.py's `result_of`
/// ran it: the request on its stdin and the result on its stdout, given no
/// flag, so at a build's limits.
fn run(request: &lowering::LoweringRequest) -> std::process::Output {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var("LOWER").expect("the lowering's program's rlocation");
    let program = runfiles
        .rlocation(&rlocation)
        .expect("the lowering's program in the runfiles");
    let mut child = Command::new(program)
        .args(["-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the lowering's program runs");
    child
        .stdin
        .take()
        .expect("its stdin")
        .write_all(&request.encode_to_vec())
        .expect("the request written");
    child.wait_with_output().expect("the program ends")
}

/// That `result` reads as lowered.py's caller's side read it, which raised
/// a ProgramError of what its messages refused: what it drew, its decision,
/// its room or its failure, each by the lowering's own reading of its
/// message (the crate `messages`, as messages.py read them), or a result
/// of no kind; else the test fails, as the Python's did. Its limits,
/// which messages.py's `result_limits` read too, are left unread, as no
/// crate of the lowering reads them.
fn read(result: &lowering::Result) {
    let refused = match &result.result {
        Some(Given::Drawn(drawn)) => messages::drawn_of_message(drawn).err(),
        Some(Given::Decision(decision)) => messages::decision_of_message(decision).err(),
        Some(Given::Room(room)) => messages::room_of_message(room).err(),
        Some(Given::Failure(failure)) => messages::error_of_message(failure).err(),
        Some(Given::NoRoom(_)) => None,
        None => Some("a result of no kind".to_string()),
    };
    if let Some(words) = refused {
        panic!("the lowering wrote a result that its messages refuse: {words}");
    }
}

/// The refusal of `result`, its kind and its words, or a panic naming what
/// it gave instead.
pub fn refused(result: &lowering::Result) -> (lowering::refused::Kind, String) {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Refused(refused)) = &failure.failure
    else {
        panic!("a refusal: {failure:?}");
    };
    (
        refused.kind.as_known().expect("a known kind"),
        refused.text.clone(),
    )
}

/// The failure that `result` gave, as the lowering's messages read it
/// (messages.py's `error_of_message`), or a panic naming what it gave
/// instead.
pub fn failure(result: &lowering::Result) -> failures::Failure {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    messages::error_of_message(failure).expect("the failure read")
}

/// The room that `result` gave, as the lowering's messages read it
/// (messages.py's `room_of_message`), or a panic naming what it gave
/// instead.
pub fn room(result: &lowering::Result) -> results::Room {
    let Some(Given::Room(room)) = &result.result else {
        panic!("a room: {result:?}");
    };
    messages::room_of_message(room).expect("the room read")
}

/// The lowering's messages' reading of `m`, a drawing request, as
/// messages.py's `drawing_of_message` read it: its refusal's words where it
/// refuses it.
pub fn drawing_read(m: &lowering::Drawing) -> Result<(), String> {
    messages::drawing_of_message(m).map(|_| ())
}

/// The decision of `m`, a drawing request, as the lowering's messages read
/// it and write it again (`encoding::decision_message`), or the words that
/// they refuse `m` with. Of a drawing request's parts, the lowering's
/// messages write the decision alone again: the lowering only reads
/// requests, and the drawing builds them as messages of its own.
pub fn decision_again(m: &lowering::Drawing) -> Result<lowering::Decision, String> {
    messages::drawing_of_message(m).map(|read| messages::encoding::decision_message(&read.decision))
}

/// What the lowering's messages read of a drawing request's rows, of the
/// parts that requests_test.py's edits of them change, each value as read
/// (`rows_read`): each row's frame, the gaps that they state, each object's
/// row, their reaches, each stepped row with its steps, and their
/// alignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowsRead {
    pub frames: Vec<String>,
    pub stated: Vec<placed::Gap>,
    pub objects: Vec<String>,
    pub reaches: Vec<placed::Reach>,
    pub stepped: Vec<placed::Stepped>,
    pub align: Option<placed::Align>,
}

/// What the lowering's messages read of `m`'s rows (`RowsRead`), its first
/// request's and its own, in that order, or the words that they refuse `m`
/// with.
pub fn rows_read(m: &lowering::Drawing) -> Result<[RowsRead; 2], String> {
    let read = messages::drawing_of_message(m)?;
    let first = read
        .first
        .placed
        .native_rows
        .as_ref()
        .ok_or_else(|| "the first request holds no rows".to_string())?;
    Ok([read_rows(first), read_rows(&read.native_rows)])
}

/// What `rows` hold of a `RowsRead`.
fn read_rows(rows: &lowered_rows::Rows) -> RowsRead {
    RowsRead {
        frames: rows.rows.iter().map(|r| r.frame.clone()).collect(),
        stated: rows.stated.clone(),
        objects: rows.objects.iter().map(|(_, o)| o.row.clone()).collect(),
        reaches: rows.reaches.clone(),
        stepped: rows.stepped.clone(),
        align: rows.align.clone(),
    }
}

/// What `result` drew, or a panic naming what it gave instead.
pub fn drawn(result: &lowering::Result) -> &lowering::Drawn {
    let Some(Given::Drawn(drawn)) = &result.result else {
        panic!("a drawing: {result:?}");
    };
    drawn
}

/// The choices of what `result` drew, as the drawing program reads them
/// before it applies the drawing (draw/lowering.rs's `read`): the drawing
/// read by the lowering's messages, its choices written again
/// (`encoding::choices_message`), as lowered.py's `_choices_message` wrote
/// them for `Layout.apply`.
pub fn choices(result: &lowering::Result) -> lowering::Choices {
    let read = messages::drawn_of_message(drawn(result)).expect("the drawing read");
    messages::encoding::choices_message(&read.choices)
}

/// The way of each via's cuts that `choices` took, a lowering's choices
/// as the drawing holds them once applied, by via's name: the lowering's
/// own reading of a drawing's choices (`messages::drawn_of_message`) and
/// its own ways of them (`Choices::ways`, results.py's `Choices.ways`),
/// each way as the message names it.
pub fn ways(choices: &lowering::Choices) -> Vec<(String, lowering::cut_choice::Way)> {
    use lowering::cut_choice::Way as Named;
    // A drawing of these choices alone, the other fields that its reading
    // requires given empty, as the ways read the choices alone.
    let drawn = lowering::Drawn {
        choices: buffa::MessageField::some(choices.clone()),
        discovery: buffa::MessageField::some(Default::default()),
        objective: buffa::MessageField::some(Default::default()),
        work: buffa::MessageField::some(Default::default()),
        ..Default::default()
    };
    let read = messages::drawn_of_message(&drawn).expect("the choices read");
    read.choices
        .ways()
        .into_iter()
        .map(|(via, way)| {
            let named = match way {
                results::Way::X => Named::X,
                results::Way::Y => Named::Y,
                results::Way::One => Named::ONE_CUT,
            };
            (via.to_string(), named)
        })
        .collect()
}

/// Restores environment variables modified by `record_lowered_requests` on drop.
struct RestoreEnv(Vec<(&'static str, Option<OsString>)>);

impl Drop for RestoreEnv {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            // SAFETY: serialized by `ENV_LOCK` in `record_lowered_requests`;
            // test binaries run single-threaded (`--test-threads=1`).
            unsafe {
                match value {
                    Some(v) => std::env::set_var(key, v),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Runs `f` with a recording stand-in for the lowering program in `RUNFILES_DIR`
/// under `work` (as `draw_compare.py`'s `stand_in` does, forwarding each
/// request's bytes to the real `lower`), returning `f`'s result and every
/// `LoweringRequest` that `draw_lowering::lowered` / `lowered_from` actually
/// wrote on stdin in order.
pub fn record_lowered_requests<T>(
    work: &Path,
    f: impl FnOnce() -> T,
) -> (T, Vec<lowering::LoweringRequest>) {
    static ENV_LOCK: Mutex<()> = Mutex::new(());
    // A case that panicked under the lock left the environment restored
    // (`RestoreEnv` drops as it unwinds), so the next takes the lock still.
    let lock = ENV_LOCK.lock().unwrap_or_else(PoisonError::into_inner);

    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var("LOWER").expect("the lowering's program's rlocation");
    let real_lower = runfiles
        .rlocation(&rlocation)
        .expect("the lowering's program in the runfiles");
    let asked = work.join("requests");
    let runfiles_root = work.join("runfiles");
    // Must match `draw/lowering.rs`'s `PROGRAM`.
    let stand_in = runfiles_root.join("_main/ledare/layout/routing/lowering/program/lower");
    std::fs::create_dir_all(&asked).expect("requests dir");
    std::fs::create_dir_all(stand_in.parent().expect("stand-in parent")).expect("runfiles dir");
    let script = format!(
        "#!/bin/sh\nset -eu\ndir={}\nn=$(ls -1 \"$dir\" | wc -l | tr -d ' ')\n\
         req=\"$dir/$n.binpb\"\ncat > \"$req\"\nexec {} \"$@\" < \"$req\"\n",
        sh_quote(asked.to_str().expect("utf-8 requests dir")),
        sh_quote(real_lower.to_str().expect("utf-8 lower path")),
    );
    std::fs::write(&stand_in, script).expect("write lower stand-in");
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755))
        .expect("chmod lower stand-in");

    const VARS: [&str; 4] = [
        "RUNFILES_DIR",
        "RUNFILES_MANIFEST_FILE",
        "RUNFILES_MANIFEST_ONLY",
        "TEST_SRCDIR",
    ];
    let saved = VARS
        .iter()
        .map(|&k| (k, std::env::var_os(k)))
        .collect::<Vec<_>>();
    let restore = RestoreEnv(saved);
    // SAFETY: serialized by `ENV_LOCK` and restored by `RestoreEnv` on drop;
    // test binaries run single-threaded (`--test-threads=1`).
    unsafe {
        for &k in &VARS[1..] {
            std::env::remove_var(k);
        }
        std::env::set_var("RUNFILES_DIR", &runfiles_root);
    }
    let out = f();
    drop(restore);
    // The environment is the test's own again: the requests are read and
    // held to their encoding with the lock released, so that a case that
    // fails here leaves the next its own result.
    drop(lock);

    let mut entries = std::fs::read_dir(&asked)
        .expect("read recorded requests")
        .map(|e| e.expect("dir entry").path())
        .collect::<Vec<_>>();
    entries.sort_by_key(|p| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse::<usize>().ok())
            .expect("numeric request filename")
    });
    let requests = entries
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(&path).expect("read recorded request");
            let decoded =
                lowering::LoweringRequest::decode_from_slice(&bytes).expect("decode request");
            assert_eq!(
                decoded.encode_to_vec(),
                bytes,
                "recorded LoweringRequest bytes did not round-trip"
            );
            decoded
        })
        .collect();
    (out, requests)
}

/// Runs `f` under `record_lowered_requests`'s stand-in, in a directory of
/// its own under the test's temporary directory, and gives `f`'s result: a
/// case that keeps none of the requests that the drawing's lowering sends
/// the program, but holds each to its message's own encoding, its bytes
/// decoded and encoded again to themselves.
pub fn wire_checked<T>(f: impl FnOnce() -> T) -> T {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let work = root.join(format!(
        "wire_checked.{}.{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&work).expect("the stand-in's directory");
    let (out, _) = record_lowered_requests(&work, f);
    let _ = std::fs::remove_dir_all(&work);
    out
}
