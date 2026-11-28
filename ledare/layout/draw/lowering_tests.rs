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
    let room = results::Room {
        gaps: None,
        of: String::new(),
        conflict: None,
        frames: Vec::new(),
        framed: false,
        undetermined: None,
    };
    assert_eq!(Read::Room(Box::new(room)).kind(), "a Room");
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

#[test]
fn an_os_error_is_worded_as_pythons() {
    // `str(OSError(errno, strerror, path))`, as `subprocess` raises it of a
    // program that can't be run: its number, the C library's words and the
    // path's repr.
    let error = std::io::Error::from_raw_os_error(13);
    assert_eq!(
        os_words(&error, std::path::Path::new("/x/l'o")),
        "[Errno 13] Permission denied: \"/x/l'o\""
    );
    let other = std::io::Error::other("none");
    assert_eq!(os_words(&other, std::path::Path::new("/x")), "none");
}

#[test]
fn a_room_is_asked_of_a_conflict_between_native_rows_alone() {
    // lowered.py's `_failed`: none of a failure that isn't a conflict, of
    // a conflict without crossings, which the lowering met before it made
    // its constraints, or of rows that aren't native; else the conflict
    // anew, of no kind, no reason, its default lead and no notes, with the
    // first request.
    let conflict = conflicts::Conflict {
        rows: vec![conflicts::Row::new(&[("a.x", 1)], 5, None, "r")],
        grid: 5,
        factors: None,
        of: 1,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
    };
    let error = failures::ConstraintFailure {
        held: None,
        conflict: Some(conflict.clone()),
        reason: "why".to_string(),
        lead: failures::Lead::Rows,
        notes: vec!["a note".to_string()],
        orders: Vec::new(),
        crossings: Some(Default::default()),
    };
    let mut first = RequestMessage::default();
    let native = |first: &mut RequestMessage| {
        first
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
    };
    let found = failures::Failure::Constraint(error.clone());
    assert!(room(&found, &first).is_none(), "rows that aren't native");
    native(&mut first);
    let (asking, request) = room(&found, &first)
        .expect("a room's request")
        .expect("a conflict that can be written");
    assert_eq!(
        asking,
        failures::Failure::Constraint(failures::ConstraintFailure {
            reason: String::new(),
            lead: failures::Lead::Conflict,
            notes: Vec::new(),
            ..error.clone()
        })
    );
    assert_eq!(request.request.as_option(), Some(&first));
    let unmade = failures::Failure::Constraint(failures::ConstraintFailure {
        crossings: None,
        ..error.clone()
    });
    assert!(room(&unmade, &first).is_none(), "no crossings");
    let held = failures::Failure::Constraint(failures::ConstraintFailure {
        conflict: None,
        ..error.clone()
    });
    assert!(room(&held, &first).is_none(), "no conflict");
    // Of a kind held, which its decoding took, and of an excess past a
    // float's range in um: refused asked anew, before its room's request.
    let mut past = conflict.clone();
    past.factors = Some(vec![num_bigint::BigInt::from(10).pow(400)]);
    let unwritable = failures::Failure::Constraint(failures::ConstraintFailure {
        held: Some(conflicts::Held::RunCycle),
        conflict: Some(past),
        ..error.clone()
    });
    assert_eq!(
        room(&unwritable, &first).expect("a conflict between native rows"),
        Err(
            "a conflict's factors add up to an excess past a float's range in um, in which its \
             text says it"
                .to_string()
        )
    );
    assert!(room(&failures::Failure::BoxDependent(Vec::new()), &first).is_none());
}

#[test]
fn an_os_error_is_of_its_errnos_class() {
    // CPython's OSError of each errno that it names a class of, as
    // `type(OSError(errno, "")).__name__` names it on Linux; any other a
    // plain OSError (Sol's review of !1362).
    for (errno, expected) in [
        (1, "PermissionError"),
        (2, "FileNotFoundError"),
        (3, "ProcessLookupError"),
        (4, "InterruptedError"),
        (10, "ChildProcessError"),
        (11, "BlockingIOError"),
        (13, "PermissionError"),
        (17, "FileExistsError"),
        (20, "NotADirectoryError"),
        (21, "IsADirectoryError"),
        (32, "BrokenPipeError"),
        (103, "ConnectionAbortedError"),
        (104, "ConnectionResetError"),
        (108, "BrokenPipeError"),
        (110, "TimeoutError"),
        (111, "ConnectionRefusedError"),
        (114, "BlockingIOError"),
        (115, "BlockingIOError"),
        (5, "OSError"),
        (12, "OSError"),
    ] {
        let error = std::io::Error::from_raw_os_error(errno);
        let Stopped::Raised { class, .. } = spawn_error(std::path::Path::new("/x"), &error) else {
            panic!("an OSError");
        };
        assert_eq!(class, expected, "errno {errno}");
    }
}

#[test]
fn a_lengths_refusal_is_of_the_pythons_class() {
    // A pin's place unset, NaN or no whole number of nm, each units.py's
    // ValueError, refused in its words of that class, which the failure's
    // record holds (draw_failure.proto's `refusal_class`); an infinity
    // `round`'s OverflowError, a traceback of no refusal's class.
    use units_rust_proto::ledare::{Length, length::Value};
    let refused = |value: Option<Value>| {
        let length = Length {
            value,
            ..Default::default()
        };
        match length_nm(&length, "b") {
            Err(refusal) => (refusal.failure, refusal.class),
            Ok(_) => panic!("{length:?} taken"),
        }
    };
    for (value, words) in [
        (None, "length is unset"),
        (
            Some(Value::Um(f64::NAN)),
            "cannot convert float NaN to integer",
        ),
        (
            Some(Value::Um(0.0001)),
            "0.0001 um is not a whole number of nanometers",
        ),
    ] {
        assert_eq!(
            refused(value),
            (Failure::Refused(words.to_string()), "ValueError")
        );
    }
    let (failure, class) = refused(Some(Value::Um(f64::INFINITY)));
    assert!(matches!(failure, Failure::Raised(_)), "{failure:?}");
    assert_eq!(class, "");
}

#[test]
fn what_the_statements_check_raised_is_refused_of_its_class() {
    // A statement's ValueError and the rules' TechError, each said after
    // the step's banner, of its class; an IndexError a traceback, of no
    // refusal's class.
    let value = raised_failure(
        "m",
        statements::Raised::Value(statements::Failure::Value("two rows".to_string())),
    );
    assert_eq!(
        (value.failure, value.class),
        (Failure::Refused("two rows".to_string()), "ValueError")
    );
    let rules = raised_failure(
        "m",
        statements::Raised::Rules(tech::Error::Rules("no rule x".to_string())),
    );
    assert_eq!(
        (rules.failure, rules.class),
        (Failure::Refused("no rule x".to_string()), "TechError")
    );
    let index = raised_failure("m", statements::Raised::Index("list index out of range"));
    assert!(
        matches!(index.failure, Failure::Raised(_)),
        "{:?}",
        index.failure
    );
    assert_eq!(index.class, "");
}
