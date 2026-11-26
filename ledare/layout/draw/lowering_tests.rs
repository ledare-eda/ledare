// Tests of lowering.rs's own words: the signals and results that the
// lowering's program may end in, and the edges that the expansion names.
// draw_test.py holds the step to the Python's on the same command lines.

use super::*;

#[test]
fn a_signal_is_named_as_python_names_it() {
    // `signal.Signals(n).name` on Linux, each number's first name.
    for (number, name) in [
        (1, "SIGHUP"),
        (6, "SIGABRT"),
        (9, "SIGKILL"),
        (17, "SIGCHLD"),
        (24, "SIGXCPU"),
        (29, "SIGIO"),
        (31, "SIGSYS"),
        (34, "SIGRTMIN"),
        (64, "SIGRTMAX"),
    ] {
        assert_eq!(signal_name(number), name);
    }
    for number in [32, 33, 35, 63, 65] {
        assert_eq!(signal_name(number), format!("signal {number}"));
    }
}

#[test]
fn a_result_is_named_by_its_kind() {
    assert_eq!(Read::NoRoom.kind(), "no room");
    assert_eq!(Read::Drawn(Box::default()).kind(), "a Drawn");
    assert_eq!(Read::Room.kind(), "a Room");
}

#[test]
fn a_word_of_no_edge_is_refused_in_the_pythons_words() {
    let mut drawing = Drawing::default();
    let expanded = Expanded {
        abut: vec!["top".to_string(), "middle".to_string()],
        ..Default::default()
    };
    assert_eq!(
        abut(&mut drawing, &expanded),
        Err(Failure::Refused(
            "'middle' is no edge of a cell".to_string()
        ))
    );
    let expanded = Expanded {
        abut: vec!["top".to_string(), "left".to_string()],
        ..Default::default()
    };
    assert_eq!(abut(&mut drawing, &expanded), Ok(()));
    assert_eq!(
        drawing.own.abutting.iter().copied().collect::<Vec<_>>(),
        [Edge::Left, Edge::Top]
    );
}
