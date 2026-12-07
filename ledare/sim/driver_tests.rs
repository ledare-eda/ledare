// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The driver of a PDK simulator's two programs (driver.rs), of stand-ins
//! for the programs: the class and the words of each exit, the command
//! lines that it gives them, the batch that it lists of the compile
//! program's files, and where it solves each session.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use sim_driver::{
    Batched, COMPILE_PROGRAM, Error, SOLVE_PROGRAM, Session, Simulator, Solving, classified,
    compile, execute, signal_name, solve, solve_request,
};

/// A directory of the test's own, made anew.
fn scratch(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = root.join(format!("driver-{name}-{}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    path
}

/// A program, `script`, a shell script, at `path`.
fn program(path: &Path, script: &str) -> OsString {
    fs::write(path, format!("#!/bin/sh\n{script}")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    path.as_os_str().to_owned()
}

/// A simulator of `compile`, with the sets `ordinary` and `mismatch`.
fn simulator(compile: OsString, solve: OsString, models: &Path) -> Simulator {
    Simulator {
        compile,
        arguments: vec!["--descriptor=d.binpb".into()],
        solve,
        sets: vec![
            ("ordinary".into(), models.join("ordinary")),
            ("mismatch".into(), models.join("mismatch")),
        ],
    }
}

/// What an exit status of `code` is, as `wait` gives it.
fn exited(code: i32) -> ExitStatus {
    ExitStatus::from_raw(code << 8)
}

/// The class and the words of `error`.
fn described(error: &Error) -> (&'static str, String) {
    match error {
        Error::Failed(why) => ("failed", why.clone()),
        Error::TimedOut(why) => ("timed out", why.clone()),
        Error::Refused(why) => ("refused", why.clone()),
        Error::Machine(why) => ("machine", why.clone()),
        Error::Io { error, path } => ("io", format!("{}: {error}", path.display())),
    }
}

#[test]
fn each_exit_status_is_its_class_in_the_programs_words() {
    for (code, deadline, class, words) in [
        (1, false, "failed", "said"),
        (1, true, "failed", "said"),
        (2, false, "refused", "said"),
        (2, true, "refused", "said"),
        (3, true, "timed out", "said"),
        (
            3,
            false,
            "machine",
            "the program exited with status 3, which it doesn't define: said",
        ),
        (4, false, "machine", "said"),
        (4, true, "machine", "said"),
        (
            17,
            true,
            "machine",
            "the program exited with status 17, which it doesn't define: said",
        ),
        (
            17,
            false,
            "machine",
            "the program exited with status 17, which it doesn't define: said",
        ),
    ] {
        let error = classified(exited(code), b"said\n", "the program", deadline).unwrap_err();
        assert_eq!(
            described(&error),
            (class, words.to_owned()),
            "{code} {deadline}"
        );
    }
    assert!(classified(exited(0), b"said\n", "the program", true).is_ok());
    // A failure that says nothing names its status; any other keeps its
    // words, and one final newline goes.
    assert_eq!(
        described(&classified(exited(1), b"", "the program", false).unwrap_err()),
        ("failed", "the program failed with status 1".to_owned())
    );
    assert_eq!(
        described(&classified(exited(2), b"one\n\n", "the program", false).unwrap_err()),
        ("refused", "one\n".to_owned())
    );
    assert_eq!(
        described(&classified(exited(4), b"", "the program", false).unwrap_err()),
        ("machine", String::new())
    );
}

#[test]
fn a_signal_that_stops_a_program_is_the_machines() {
    let error = classified(
        ExitStatus::from_raw(libc::SIGTERM),
        b"said\n",
        "the solve program",
        true,
    )
    .unwrap_err();
    assert_eq!(
        described(&error),
        (
            "machine",
            "the solve program was stopped by SIGTERM".to_owned()
        )
    );
}

#[test]
fn what_a_program_writes_is_decoded_as_python_decoded_it() {
    // Each invalid sequence one replacement, a truncated one whole, as
    // Python's `bytes.decode(errors="replace")` gave them:
    // 'a��� �x�����'.
    let error = classified(
        exited(1),
        b"a\xff\xfe\xe2\x82 \xf0\x9f\x98x\xed\xa0\x80\xc0\xaf\n",
        "the program",
        false,
    )
    .unwrap_err();
    assert_eq!(
        described(&error).1,
        "a\u{fffd}\u{fffd}\u{fffd} \u{fffd}x\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn signals_are_named_as_python_named_them() {
    // Python 3.12's `signal.Signals` on Linux: every number that it names,
    // and `signal <n>` of the rest.
    let named = [
        (1, "SIGHUP"),
        (2, "SIGINT"),
        (3, "SIGQUIT"),
        (4, "SIGILL"),
        (5, "SIGTRAP"),
        (6, "SIGABRT"),
        (7, "SIGBUS"),
        (8, "SIGFPE"),
        (9, "SIGKILL"),
        (10, "SIGUSR1"),
        (11, "SIGSEGV"),
        (12, "SIGUSR2"),
        (13, "SIGPIPE"),
        (14, "SIGALRM"),
        (15, "SIGTERM"),
        (16, "SIGSTKFLT"),
        (17, "SIGCHLD"),
        (18, "SIGCONT"),
        (19, "SIGSTOP"),
        (20, "SIGTSTP"),
        (21, "SIGTTIN"),
        (22, "SIGTTOU"),
        (23, "SIGURG"),
        (24, "SIGXCPU"),
        (25, "SIGXFSZ"),
        (26, "SIGVTALRM"),
        (27, "SIGPROF"),
        (28, "SIGWINCH"),
        (29, "SIGIO"),
        (30, "SIGPWR"),
        (31, "SIGSYS"),
        (34, "SIGRTMIN"),
        (64, "SIGRTMAX"),
    ];
    for number in 0..=70 {
        let expected = named
            .iter()
            .find(|(found, _)| *found == number)
            .map_or_else(
                || format!("signal {number}"),
                |(_, name)| (*name).to_owned(),
            );
        assert_eq!(signal_name(number), expected);
    }
}

#[test]
fn compile_gives_the_program_the_batch_interface_and_lists_its_sessions() {
    let here = scratch("compile");
    let batch = here.join("batch");
    fs::create_dir(&batch).unwrap();
    let seen = here.join("seen");
    // A compile program that writes its command line, then two sessions'
    // requests of the set `ordinary`, one of a hidden name, and a file that
    // isn't a request, their plots' markers, and none of `mismatch`.
    let compile_program = program(
        &here.join("compile"),
        &format!(
            "printf '%s\\n' \"$@\" > {seen}\n\
             for arg in \"$@\"; do case $arg in\n\
             --requests=ordinary=*) requests=${{arg#--requests=ordinary=}};;\n\
             --plots=*) plots=${{arg#--plots=}};;\n\
             esac; done\n\
             mkdir -p \"$requests\" \"$plots/b\" \"$plots/.h\"\n\
             printf 'b' > \"$requests/b.binpb\"\n\
             printf 'h' > \"$requests/.h.binpb\"\n\
             printf 'n' > \"$requests/notes.txt\"\n\
             touch \"$plots/b/z.arrow\" \"$plots/b/y.arrow\"\n",
            seen = seen.display()
        ),
    );
    let given = simulator(compile_program, "solve".into(), &here);
    let found = compile(b"simulations", &given, &batch).unwrap();
    assert_eq!(
        fs::read_to_string(&seen).unwrap(),
        [
            "--descriptor=d.binpb".to_owned(),
            format!("--simulations={}/simulations.binpb", batch.display()),
            "--stage=0".to_owned(),
            format!("--compiled={}/compiled.binpb", batch.display()),
            format!("--next-state={}/_state.binpb", batch.display()),
            format!("--requests=ordinary={}/_requests/ordinary", batch.display()),
            format!("--requests=mismatch={}/_requests/mismatch", batch.display()),
            format!("--plots={}/_plots", batch.display()),
            String::new(),
        ]
        .join("\n")
    );
    assert_eq!(
        fs::read(batch.join("simulations.binpb")).unwrap(),
        b"simulations"
    );
    assert_eq!(found.simulations, batch.join("simulations.binpb"));
    assert_eq!(found.index, batch.join("compiled.binpb"));
    assert_eq!(
        found.results,
        vec![
            ("ordinary".to_owned(), batch.join("ordinary")),
            ("mismatch".to_owned(), batch.join("mismatch")),
        ]
    );
    assert_eq!(
        found.requests,
        vec![
            ("ordinary".to_owned(), batch.join("_requests/ordinary")),
            ("mismatch".to_owned(), batch.join("_requests/mismatch")),
        ]
    );
    assert_eq!(
        found.sessions,
        vec![
            (
                "ordinary".to_owned(),
                vec![
                    Session {
                        name: ".h".into(),
                        plots: vec![],
                    },
                    Session {
                        name: "b".into(),
                        plots: vec!["y.arrow".into(), "z.arrow".into()],
                    },
                ]
            ),
            ("mismatch".to_owned(), vec![]),
        ]
    );
    assert_eq!(
        found.request(0, &found.sessions[0].1[1]),
        batch.join("_requests/ordinary/b.binpb")
    );
    // No set's directory of results is made.
    assert!(!batch.join("ordinary").exists());
}

#[test]
fn a_program_that_cant_start_is_the_drivers_io() {
    let here = scratch("missing");
    let missing = here.join("missing");
    let given = simulator(missing.clone().into(), "solve".into(), &here);
    match compile(b"", &given, &here).unwrap_err() {
        Error::Io { error, path } => {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            assert_eq!(path, missing);
        }
        other => panic!("{other:?}"),
    }
    // Nor a file of the batch that it can't write.
    match compile(b"", &given, &here.join("absent")).unwrap_err() {
        Error::Io { error, path } => {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            assert_eq!(path, here.join("absent/simulations.binpb"));
        }
        other => panic!("{other:?}"),
    }
}

/// A solve program that writes its command line to `seen`, and its
/// session's protobuf, `session`, where `--output` says.
fn recording_solve(here: &Path, seen: &Path) -> OsString {
    program(
        &here.join("solve"),
        &format!(
            "printf '%s\\n' \"$@\" >> {seen}\n\
             for arg in \"$@\"; do case $arg in\n\
             --output=*) out=${{arg#--output=}};;\n\
             --request=*) request=${{arg#--request=}};;\n\
             esac; done\n\
             mkdir -p \"$(dirname \"$out\")\"\n\
             cat \"$request\" > \"$out\"\n",
            seen = seen.display()
        ),
    )
}

#[test]
fn solve_gives_the_program_the_solvers_contract() {
    let here = scratch("solve");
    let seen = here.join("seen");
    let solve_program = recording_solve(&here, &seen);
    let request = here.join("request.binpb");
    fs::write(&request, b"request").unwrap();
    let directory = here.join("session");
    let environment = [
        (OsString::from("A"), OsString::from("1")),
        (OsString::from("B"), OsString::from("x=y")),
    ];
    let plots = [OsString::from("point.arrow"), OsString::from("tran.arrow")];
    let solving = Solving {
        request: &request,
        plots: &plots,
        model_root: Path::new("/models"),
        ngspice: OsStr::new("/bin/ngspice"),
        environment: &environment,
        timeout: Some(OsStr::new("17")),
        directory: &directory,
        program: &solve_program,
    };
    solve(&solving).unwrap();
    assert_eq!(
        fs::read_to_string(&seen).unwrap(),
        [
            format!("--request={}", request.display()),
            format!("--output={}/session.binpb", directory.display()),
            format!("--plot={}/point.arrow", directory.display()),
            format!("--plot={}/tran.arrow", directory.display()),
            "--model-root=/models".to_owned(),
            "--ngspice=/bin/ngspice".to_owned(),
            "--env=A=1".to_owned(),
            "--env=B=x=y".to_owned(),
            "--timeout-s=17".to_owned(),
            String::new(),
        ]
        .join("\n")
    );
    // No deadline, no flag.
    fs::remove_file(&seen).unwrap();
    fs::remove_dir_all(&directory).unwrap();
    solve(&Solving {
        timeout: None,
        ..solving
    })
    .unwrap();
    assert!(!fs::read_to_string(&seen).unwrap().contains("--timeout-s"));
    // Of a request's bytes: written in a directory of its own, which goes,
    // and the session's protobuf given.
    fs::remove_file(&seen).unwrap();
    fs::remove_dir_all(&directory).unwrap();
    let written = solve_request(b"bytes", &solving).unwrap();
    assert_eq!(written, b"bytes");
    let given = fs::read_to_string(&seen).unwrap();
    let file = given
        .lines()
        .find_map(|line| line.strip_prefix("--request="))
        .unwrap();
    assert!(file.ends_with("/request.binpb"), "{file}");
    assert!(!Path::new(file).parent().unwrap().exists(), "{file}");
}

#[test]
fn a_session_that_fails_is_its_class_in_the_solve_programs_words() {
    let here = scratch("failed");
    let request = here.join("request.binpb");
    fs::write(&request, b"request").unwrap();
    let directory = here.join("session");
    for (script, class, words) in [
        (
            "echo 'ngspice failed:' >&2; exit 1",
            "failed",
            "ngspice failed:",
        ),
        ("echo 'late' >&2; exit 3", "timed out", "late"),
        ("echo 'basenames' >&2; exit 2", "refused", "basenames"),
        ("echo 'disk' >&2; exit 4", "machine", "disk"),
        (
            "kill -TERM $$",
            "machine",
            "the solve program was stopped by SIGTERM",
        ),
    ] {
        let solve_program = program(&here.join("solve"), script);
        let solving = Solving {
            request: &request,
            plots: &[],
            model_root: &here,
            ngspice: OsStr::new("ngspice"),
            environment: &[],
            timeout: None,
            directory: &directory,
            program: &solve_program,
        };
        assert_eq!(
            described(&solve(&solving).unwrap_err()),
            (class, words.to_owned())
        );
        // And of the compile program, which defines no deadline.
        let given = simulator(solve_program.clone(), solve_program.clone(), &here);
        let (found, said) = described(&compile(b"", &given, &here).unwrap_err());
        match class {
            "timed out" => assert_eq!(
                (found, said.as_str()),
                (
                    "machine",
                    "the compile program exited with status 3, which it doesn't define: late"
                )
            ),
            _ => assert_eq!(
                (found, said),
                (class, words.replace(SOLVE_PROGRAM, COMPILE_PROGRAM))
            ),
        }
    }
}

#[test]
fn execute_solves_each_session_in_its_sets_directory_in_order() {
    let here = scratch("execute");
    let batch = here.join("batch");
    fs::create_dir(&batch).unwrap();
    let compile_program = program(
        &here.join("compile"),
        "for arg in \"$@\"; do case $arg in\n\
         --requests=ordinary=*) ordinary=${arg#--requests=ordinary=};;\n\
         --requests=mismatch=*) mismatch=${arg#--requests=mismatch=};;\n\
         --plots=*) plots=${arg#--plots=};;\n\
         esac; done\n\
         mkdir -p \"$ordinary\" \"$mismatch\" \"$plots/s1\" \"$plots/s2\" \"$plots/m1\"\n\
         printf 'one' > \"$ordinary/s2.binpb\"\n\
         printf 'two' > \"$ordinary/s1.binpb\"\n\
         printf 'mis' > \"$mismatch/m1.binpb\"\n\
         touch \"$plots/s1/a.arrow\" \"$plots/m1/b.arrow\"\n",
    );
    let seen = here.join("seen");
    let given = simulator(compile_program, recording_solve(&here, &seen), &here);
    let mut asked = Vec::new();
    let found = execute(b"", &given, &batch, |session: Batched<'_>| {
        asked.push((
            session.set,
            session.name.to_owned(),
            session.model_root.to_owned(),
            session.session.clone(),
            session.request.to_owned(),
            session.directory.to_owned(),
        ));
        // Its set's directory is made before its sessions are solved.
        assert!(session.directory.parent().unwrap().is_dir());
        solve(&Solving {
            request: session.request,
            plots: &session.session.plots,
            model_root: session.model_root,
            ngspice: OsStr::new("ngspice"),
            environment: &[],
            timeout: None,
            directory: session.directory,
            program: &given.solve,
        })
    })
    .unwrap();
    assert_eq!(
        asked,
        vec![
            (
                0,
                "ordinary".to_owned(),
                here.join("ordinary"),
                Session {
                    name: "s1".into(),
                    plots: vec!["a.arrow".into()],
                },
                batch.join("_requests/ordinary/s1.binpb"),
                batch.join("ordinary/s1"),
            ),
            (
                0,
                "ordinary".to_owned(),
                here.join("ordinary"),
                Session {
                    name: "s2".into(),
                    plots: vec![],
                },
                batch.join("_requests/ordinary/s2.binpb"),
                batch.join("ordinary/s2"),
            ),
            (
                1,
                "mismatch".to_owned(),
                here.join("mismatch"),
                Session {
                    name: "m1".into(),
                    plots: vec!["b.arrow".into()],
                },
                batch.join("_requests/mismatch/m1.binpb"),
                batch.join("mismatch/m1"),
            ),
        ]
    );
    assert_eq!(
        fs::read(batch.join("ordinary/s1/session.binpb")).unwrap(),
        b"two"
    );
    assert_eq!(
        fs::read(batch.join("mismatch/m1/session.binpb")).unwrap(),
        b"mis"
    );
    assert_eq!(found.results[1].1, batch.join("mismatch"));

    // A failure stops the batch, keeping the sessions solved before it.
    let again = here.join("again");
    fs::create_dir(&again).unwrap();
    let mut solved = 0;
    let error = execute(&[], &given, &again, |session: Batched<'_>| {
        if session.session.name == "s2" {
            return Err(Error::Failed("s2 failed".to_owned()));
        }
        solved += 1;
        Ok(())
    })
    .unwrap_err();
    assert_eq!(described(&error), ("failed", "s2 failed".to_owned()));
    assert_eq!(solved, 1);
    assert!(again.join("ordinary").is_dir());
    assert!(!again.join("mismatch").exists());
    // A set's directory that is there already is the driver's own I/O.
    let error = execute(b"", &given, &again, |_: Batched<'_>| Ok::<(), Error>(())).unwrap_err();
    match error {
        Error::Io { error, path } => {
            assert_eq!(error.kind(), ErrorKind::AlreadyExists);
            assert_eq!(path, again.join("ordinary"));
        }
        other => panic!("{other:?}"),
    }
}
