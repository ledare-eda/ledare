//! The routing's cases that the Python's tests lowered through lowered.py,
//! built in Rust (proposals/layout_in_rust.md, step 17): each case's
//! requests, in the order that its Python test made them, built of the
//! same inputs, which the cases' tests (cases_test) run through the
//! lowering's program as lowered.py's `result_of` ran them, and which the
//! parity gate (parity.rs) holds byte for byte to the requests that the
//! Python's tests made at a base, as the recorder of the lowering's
//! requests recorded them. A test's library alone, which no action's
//! program links.

#![allow(
    dead_code,
    reason = "each case's test reads what it needs of request_testing's helpers"
)]

#[path = "../testing/request_testing.rs"]
pub mod request_testing;

pub mod gate;
pub mod hand_written;
pub mod no_rows;

use std::io::Write;
use std::process::{Command, Stdio};

use buffa::Message;
use lowering_rust_proto::ledare::lowering;

pub use lowering::__buffa::oneof::lowering_request::Request as Kind;
pub use lowering::__buffa::oneof::result::Result as Given;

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
/// result, which the Python raised as a refusal or the program's error,
/// fails the test, as no case here expects one.
pub fn result_of(request: &lowering::LoweringRequest) -> lowering::Result {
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
    let ran = child.wait_with_output().expect("the program ends");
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

/// Each ported case by the id of the Python test that made its requests,
/// as the recorder names its entry, with the requests that it made, in
/// their order: what the parity gate holds to a recording.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let mut all = hand_written::cases();
    all.extend(no_rows::cases());
    all
}
