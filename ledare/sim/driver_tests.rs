// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The driver of a PDK simulator's two programs (driver.rs), of stand-ins
//! for the programs: the class and the words of each exit, the command
//! lines that it gives them, the batch that it lists of the compile
//! program's files, and where it solves each session.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::ErrorKind;
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::{Duration, Instant};

use sim_driver::{
    ASK_EVERY, Batched, COMPILE_PROGRAM, Error, SOLVE_PROGRAM, Session, Simulator, Solving,
    classified, compile, execute, solve, solve_request, temporary_in,
};

/// A caller that never asks the driver to stop.
fn never() -> bool {
    false
}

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
        Error::Interrupted => ("interrupted", String::new()),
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
    // Imported here, as the test is Linux's alone: on another system the
    // import would go unused.
    use sim_driver::signal_name;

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
    let found = compile(b"simulations", &given, &batch, &mut never).unwrap();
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
    match compile(b"", &given, &here, &mut never).unwrap_err() {
        Error::Io { error, path } => {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            assert_eq!(path, missing);
        }
        other => panic!("{other:?}"),
    }
    // Nor a file of the batch that it can't write.
    match compile(b"", &given, &here.join("absent"), &mut never).unwrap_err() {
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
    solve(&solving, &mut never).unwrap();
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
    solve(
        &Solving {
            timeout: None,
            ..solving
        },
        &mut never,
    )
    .unwrap();
    assert!(!fs::read_to_string(&seen).unwrap().contains("--timeout-s"));
    // Of a request's bytes: written in a directory of its own, which goes,
    // and the session's protobuf given.
    fs::remove_file(&seen).unwrap();
    fs::remove_dir_all(&directory).unwrap();
    let written = solve_request(b"bytes", &solving, &here, &mut never).unwrap();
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
            described(&solve(&solving, &mut never).unwrap_err()),
            (class, words.to_owned())
        );
        // And of the compile program, which defines no deadline.
        let given = simulator(solve_program.clone(), solve_program.clone(), &here);
        let (found, said) = described(&compile(b"", &given, &here, &mut never).unwrap_err());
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
    let found = execute(b"", &given, &batch, &mut never, |session: Batched<'_>| {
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
        solve(
            &Solving {
                request: session.request,
                plots: &session.session.plots,
                model_root: session.model_root,
                ngspice: OsStr::new("ngspice"),
                environment: &[],
                timeout: None,
                directory: session.directory,
                program: &given.solve,
            },
            &mut never,
        )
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
    let error = execute(&[], &given, &again, &mut never, |session: Batched<'_>| {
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
    let error = execute(b"", &given, &again, &mut never, |_: Batched<'_>| {
        Ok::<(), Error>(())
    })
    .unwrap_err();
    match error {
        Error::Io { error, path } => {
            assert_eq!(error.kind(), ErrorKind::AlreadyExists);
            assert_eq!(path, again.join("ordinary"));
        }
        other => panic!("{other:?}"),
    }
}

/// A solving of `program`, a stand-in, of `request`, into `directory`.
fn stand_in<'a>(program: &'a OsStr, request: &'a Path, directory: &'a Path) -> Solving<'a> {
    Solving {
        request,
        plots: &[],
        model_root: Path::new("/models"),
        ngspice: OsStr::new("ngspice"),
        environment: &[],
        timeout: None,
        directory,
        program,
    }
}

/// Whether the process `pid` is gone, reaped: no signal reaches it.
fn gone(pid: i32) -> bool {
    // SAFETY: signal 0 sends nothing.
    let sent = unsafe { libc::kill(pid, 0) };
    sent != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

#[test]
fn a_program_that_its_caller_stops_is_killed_and_reaped_at_once() {
    let here = scratch("stopped");
    let pid = here.join("pid");
    let sleeper = program(
        &here.join("sleeper"),
        &format!("echo \"$$\" > {pid}\nexec sleep 30\n", pid = pid.display()),
    );
    let request = here.join("request.binpb");
    fs::write(&request, b"request").unwrap();
    let directory = here.join("session");
    for solving in [true, false] {
        let _ = fs::remove_file(&pid);
        let started = Instant::now();
        let mut asked = 0;
        // The caller asks to stop once the program has started.
        let mut stop = || {
            asked += 1;
            pid.exists() && fs::read_to_string(&pid).unwrap().ends_with('\n')
        };
        let error = if solving {
            solve(&stand_in(&sleeper, &request, &directory), &mut stop).unwrap_err()
        } else {
            let given = simulator(sleeper.clone(), sleeper.clone(), &here);
            compile(b"", &given, &here, &mut stop).unwrap_err()
        };
        assert_eq!(described(&error).0, "interrupted");
        // Within a few asks, not the program's 30 s.
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        assert!(asked >= 1);
        let killed: i32 = fs::read_to_string(&pid).unwrap().trim().parse().unwrap();
        assert!(gone(killed), "{killed} is still there, or a zombie");
    }
    // A caller that doesn't stop it is asked as it runs, and the program
    // runs to its end.
    let brief = program(&here.join("brief"), "sleep 0.3\n");
    let mut asked = 0;
    let mut stop = || {
        asked += 1;
        false
    };
    let given = simulator(brief.clone(), brief, &here);
    compile(b"", &given, &here, &mut stop).unwrap();
    assert!(
        asked >= 2,
        "asked {asked} times in 0.3 s, every {ASK_EVERY:?}"
    );
}

#[test]
fn a_program_gets_no_descriptor_of_its_caller_but_the_standard_streams() {
    let here = scratch("descriptors");
    // A descriptor that a child would inherit, as Python's
    // `os.set_inheritable` makes one.
    let file = fs::File::create(here.join("held")).unwrap();
    // SAFETY: `dup2` of a descriptor that `file` holds open.
    assert_eq!(unsafe { libc::dup2(file.as_raw_fd(), 200) }, 200);
    let checks = program(
        &here.join("checks"),
        "if [ -e /proc/self/fd/200 ]; then echo 'held 200' >&2; exit 1; fi\n",
    );
    let given = simulator(checks.clone(), checks.clone(), &here);
    let outcome = compile(b"", &given, &here, &mut never);
    // SAFETY: closes the descriptor that `dup2` made.
    unsafe { libc::close(200) };
    outcome.unwrap();
}

#[test]
fn a_program_gets_sigxfsz_at_its_default_where_its_caller_ignores_it() {
    let here = scratch("sigxfsz");
    // Python ignores SIGXFSZ, and so the caller that this test plays.
    // SAFETY: sets a signal's disposition, in a test of one thread.
    let before = unsafe { libc::signal(libc::SIGXFSZ, libc::SIG_IGN) };
    // A program that writes past its limit of 512 bytes, which SIGXFSZ
    // stops at its default, where it would fail with EFBIG ignored.
    let writes = program(
        &here.join("writes"),
        &format!(
            "ulimit -f 1\nexec 3>{big}\ni=0\nwhile [ $i -lt 100 ]; do \
             printf '%01000d' 0 >&3 || exit 7; i=$((i+1)); done\n",
            big = here.join("big").display()
        ),
    );
    let request = here.join("request.binpb");
    fs::write(&request, b"request").unwrap();
    let directory = here.join("session");
    let outcome = solve(&stand_in(&writes, &request, &directory), &mut never);
    // SAFETY: restores the disposition that it changed.
    unsafe { libc::signal(libc::SIGXFSZ, before) };
    assert_eq!(
        described(&outcome.unwrap_err()),
        (
            "machine",
            "the solve program was stopped by SIGXFSZ".to_owned()
        )
    );
}

#[test]
fn a_temporary_directory_is_made_in_the_callers_directory() {
    let here = scratch("temporary");
    let made = temporary_in(&here).unwrap();
    assert_eq!(made.parent(), Some(here.as_path()));
    assert!(made.is_dir());
    assert!(
        made.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("ledare-solve-")
    );
    // A second, of the same call's instant, takes the next try.
    assert_ne!(temporary_in(&here).unwrap(), made);
    let missing = here.join("missing");
    match temporary_in(&missing).unwrap_err() {
        Error::Io { error, path } => {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            assert_eq!(path.parent(), Some(missing.as_path()));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_caller_that_asks_to_stop_before_a_program_gets_none_run() {
    let here = scratch("before");
    let ran = here.join("ran");
    let marks = program(&here.join("marks"), &format!("touch {}\n", ran.display()));
    let given = simulator(marks.clone(), marks, &here);
    let error = compile(b"", &given, &here, &mut || true).unwrap_err();
    assert_eq!(described(&error).0, "interrupted");
    assert!(!ran.exists());
}

#[test]
fn a_program_that_exits_before_the_first_ask_is_asked_after() {
    // A program that ends at once: the caller, asked before it starts and
    // once it has exited, stops the batch after it, before any program that
    // would follow. The caller asks to stop only once the program has run,
    // as the program may take longer than `ASK_EVERY` to start where
    // starting a process is slow (macOS's sandbox): an ask while it runs,
    // before it has run, must not stop it, or the test would measure the
    // system's start-up time rather than the driver.
    let here = scratch("after");
    let ran = here.join("ran");
    let marks = program(&here.join("marks"), &format!("touch {}\n", ran.display()));
    let given = simulator(marks.clone(), marks, &here);
    let mut asked = 0;
    let error = compile(b"", &given, &here, &mut || {
        asked += 1;
        ran.exists()
    })
    .unwrap_err();
    assert_eq!(described(&error).0, "interrupted");
    assert!(ran.exists());
    // Once before it starts and at least once after it has run.
    assert!(asked >= 2, "asked {asked} times");
}

#[test]
fn a_program_stopped_takes_its_group_with_it() {
    // A program that starts a child of its own, as the solve program starts
    // ngspice, which the cancellation kills with it, in its group.
    let here = scratch("group");
    let pid = here.join("pid");
    let child = here.join("child");
    let parent = program(
        &here.join("parent"),
        &format!(
            "sleep 30 &\necho \"$!\" > {child}\necho \"$$\" > {pid}\nwait\n",
            child = child.display(),
            pid = pid.display()
        ),
    );
    let started = |path: &Path| path.exists() && fs::read_to_string(path).unwrap().ends_with('\n');
    let given = simulator(parent.clone(), parent, &here);
    let error = compile(b"", &given, &here, &mut || started(&pid) && started(&child)).unwrap_err();
    assert_eq!(described(&error).0, "interrupted");
    for found in [&pid, &child] {
        let killed: i32 = fs::read_to_string(found).unwrap().trim().parse().unwrap();
        // The child, reparented, is reaped by its new parent, at once.
        let deadline = Instant::now() + Duration::from_secs(10);
        while !gone(killed) {
            assert!(
                Instant::now() < deadline,
                "{killed} outlived its program's cancellation"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn the_caller_is_asked_by_a_deadline_whatever_comes_on_the_pipes() {
    // A program that writes a line every 40 ms, which would put off an ask
    // that waited for a quiet poll to 80 ms and more.
    let here = scratch("deadline");
    let chatty = program(
        &here.join("chatty"),
        "i=0\nwhile [ $i -lt 20 ]; do echo line; sleep 0.04; i=$((i+1)); done\n",
    );
    let given = simulator(chatty.clone(), chatty, &here);
    let mut asks = Vec::new();
    compile(b"", &given, &here, &mut || {
        asks.push(Instant::now());
        false
    })
    .unwrap();
    // The asks as it ran: not the one before it started, nor the one after.
    let during = &asks[1..asks.len() - 1];
    let gaps: Vec<Duration> = during.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(gaps.len() >= 8, "{gaps:?}");
    let late = gaps
        .iter()
        .filter(|gap| **gap > ASK_EVERY + Duration::from_millis(15))
        .count();
    assert!(
        late * 5 <= gaps.len(),
        "{late} of {} gaps late: {gaps:?}",
        gaps.len()
    );
}

/// A session whose result records an analysis that failed, which the solve
/// program wrote whole and exited 0 of, is a session that fails, in the
/// record's words: the first that it records, by its plots, ngspice's
/// words and the end of its log, of one that followed an abort the abort's
/// plots too; a session that records none is solved.
#[test]
fn a_session_whose_result_records_a_failure_fails_in_its_words() {
    use buffa::Message;
    use session_buffa_proto::ledare::sim::failed_analysis::Fate;
    use session_buffa_proto::ledare::sim::{FailedAnalysis, SessionResult};

    let here = scratch("recorded");
    let directory = here.join("session");
    let request = here.join("request.binpb");
    let solve_program = recording_solve(&here, &here.join("seen"));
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
    let aborted = FailedAnalysis {
        plots: vec!["2_0.arrow".to_owned()],
        fate: Fate::ABORTED.into(),
        words: "doAnalyses: TRAN:  Timestep too small\ntran simulation(s) aborted".to_owned(),
        log: "the log".to_owned(),
        ..Default::default()
    };
    for (failed, words) in [
        (
            vec![aborted.clone()],
            "ngspice aborted the analysis of 2_0.arrow:\ndoAnalyses: TRAN:  Timestep too \
             small\ntran simulation(s) aborted\nthe log",
        ),
        (
            vec![
                FailedAnalysis {
                    plots: vec!["m1_0_0.arrow".to_owned()],
                    fate: Fate::AFTER.into(),
                    abort: vec!["m0_0_0.arrow".to_owned()],
                    ..aborted.clone()
                },
                aborted.clone(),
            ],
            "the analysis of m1_0_0.arrow followed one that ngspice aborted in the same reading \
             of the circuit, of m0_0_0.arrow:\ndoAnalyses: TRAN:  Timestep too small\ntran \
             simulation(s) aborted\nthe log",
        ),
    ] {
        let _ = fs::remove_dir_all(&directory);
        let result = SessionResult {
            request_digest: "digest".to_owned(),
            failed,
            ..Default::default()
        };
        // The stand-in writes its request's bytes as the session's result.
        fs::write(&request, result.encode_to_vec()).unwrap();
        assert_eq!(
            described(&solve(&solving, &mut never).unwrap_err()),
            ("failed", words.to_owned())
        );
    }
    let _ = fs::remove_dir_all(&directory);
    let result = SessionResult {
        request_digest: "digest".to_owned(),
        ..Default::default()
    };
    fs::write(&request, result.encode_to_vec()).unwrap();
    solve(&solving, &mut never).unwrap();
}
