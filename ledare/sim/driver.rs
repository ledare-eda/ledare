// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The driver of a PDK simulator's two programs for in-process callers
//! (proposals/done/pdk_packages.md, "In-process callers"): it compiles a batch
//! of simulations with the PDK's compile program once, as a pool's first stage
//! (`compile`), and solves each of its sessions' requests with the PDK's solve
//! program (`solve`, `solved`), each a process, as a pool's round runs them
//! (ledare/spec/simulation.bzl, `LedareCompile` and the solver actions).
//!
//! What it knows of the programs is what the PDK's manifest names of them
//! and their interfaces: the compile program's batch interface and the
//! solver's contract (proposals/done/pdk_packages.md, "The compile program's
//! batch interface" and "The solver's contract"). It reads no simulator's
//! format: a request is bytes that it hands on.
//!
//! A session whose result records an analysis that failed (proposals/
//! looks.md, "What the solve program writes"), which the solve program
//! writes whole and exits 0 of, it raises as it raises a session that fails
//! ([`Error::Failed`]), in the record's words ([`recorded`]), so that an
//! in-process caller measures no analysis that failed.
//!
//! It leaves a batch in the directory that its caller gives: the stage's
//! simulations (`simulations.binpb`), the compile program's index of them
//! (`compiled.binpb`), and each session's result in its set's directory,
//! `<set>/<session>/`, its protobuf, `session.binpb` ([`SESSION`]), and each
//! plot's Arrow file, which the runner's reader reads through the index.
//!
//! Its failures keep their classes, by the programs' exit statuses
//! ([`classified`]): a simulation that doesn't compile, the compile
//! program's 1, and a session that fails, the solve program's 1, are
//! [`Error::Failed`]; a deadline passed, the solve program's 3,
//! [`Error::TimedOut`]; either's 2, its caller's mistake, refused before it
//! simulates, [`Error::Refused`]; and either's 4, a signal that stops it, or
//! a status that it doesn't define, the compile program's 3 among them,
//! [`Error::Machine`], which says nothing of the simulations. The deadline
//! is its caller's alone, which it gives the solve program (`--timeout-s`),
//! as a solver action's command line has none.
//!
//! It runs each program as Python's `subprocess.run` ran it for the adapter
//! that this replaces ([`ran`]): with the caller's standard input and
//! environment, every other descriptor closed at its exec and the signals
//! that Python ignores, SIGPIPE and SIGXFSZ, at their defaults
//! (`close_fds`, `restore_signals`), in a process group of its own. It asks
//! its caller whether to stop before each program starts, at least every
//! [`ASK_EVERY`] as it runs, and once it has exited, so that a signal that
//! the caller alone is sent, which a Python handler raises of, stops the
//! batch as it stopped `subprocess.run`, before the next program: a program
//! that runs killed, with every process of its group, as ngspice, and
//! reaped, and the handler's exception raised ([`Error::Interrupted`]).
//!
//! It holds no lock and no global, so that a process forked of its caller
//! while another thread is in it drives the programs as its parent does: each
//! call's state is its own, and a request's temporary directory is named by
//! the process, the clock and a try, made exclusively, in the directory that
//! its caller gives, Python's `tempfile.gettempdir()` ([`temporary_in`]).

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use buffa::Message;
use session_buffa_proto::ledare::sim::SessionResult;
use session_buffa_proto::ledare::sim::failed_analysis::Fate;

/// The file of a session's protobuf in its directory, as the solve program
/// writes it (ledare/toolbox/ngspice/solver/lib.rs, `SESSION`).
pub const SESSION: &str = "session.binpb";

/// The batch's files in its directory, beside each set's directory of
/// sessions, whose names, lower-case letters and digits, none of these is.
pub const SIMULATIONS: &str = "simulations.binpb";
pub const COMPILED: &str = "compiled.binpb";
const STATE: &str = "_state.binpb";
const REQUESTS: &str = "_requests";
const PLOTS: &str = "_plots";

/// A request's file in its set's directory of requests, as the compile
/// program writes it, named by its session.
const REQUEST: &str = ".binpb";

/// The programs' exit statuses where a simulation doesn't compile or a
/// session fails; where their command line is wrong, the caller's mistake;
/// where ngspice ran past its deadline (the solve program's alone); and
/// where their own I/O failed, not the simulations.
const FAILED: i32 = 1;
const USAGE: i32 = 2;
const TIMEOUT: i32 = 3;
const IO: i32 = 4;

/// What the compile program is called in its words.
pub const COMPILE_PROGRAM: &str = "the compile program";

/// What the solve program is called in its words.
pub const SOLVE_PROGRAM: &str = "the solve program";

/// How often, at most, a running program goes without the driver asking its
/// caller whether to stop it: a signal's Python handler runs within it.
pub const ASK_EVERY: Duration = Duration::from_millis(50);

/// The most descriptors below the process's limit that a child marks to
/// close at its exec one by one, on a kernel that can't mark them all at
/// once (`close_range`'s `CLOSE_RANGE_CLOEXEC`, Linux 5.11), beside every one
/// that the process holds open.
const MARKED_ONE_BY_ONE: libc::c_int = 1 << 20;

/// How the driver asks its caller whether to stop the program that runs:
/// true to stop it.
pub type Stop<'a> = &'a mut dyn FnMut() -> bool;

/// Why a program, or the driver, failed, in its class.
#[derive(Debug)]
pub enum Error {
    /// A simulation that doesn't compile, or a session that fails: a
    /// program's 1, in its words.
    Failed(String),
    /// The solve program's deadline passed: its 3, in its words.
    TimedOut(String),
    /// Its caller's mistake, refused before it simulates: a program's 2, in
    /// its words.
    Refused(String),
    /// The machine's, which says nothing of the simulations: a program's 4,
    /// a signal that stopped it, or a status that it doesn't define.
    Machine(String),
    /// The driver's own I/O, of the file `path`, or a program that it
    /// couldn't start, or wait on, `path` the program.
    Io { error: io::Error, path: PathBuf },
    /// Its caller asked it to stop: before a program started, as it ran,
    /// which it killed, with its group, and reaped, or once it had exited.
    Interrupted,
}

impl Error {
    fn io(error: io::Error, path: &Path) -> Error {
        Error::Io {
            error,
            path: path.to_owned(),
        }
    }
}

/// A PDK's simulator, as its manifest names it: its compile program and the
/// arguments that give it the PDK's descriptor and its own files, in the
/// order of its compile action; its solve program; and each set of models,
/// by its name, with its directory, in the simulator's order.
#[derive(Clone, Debug)]
pub struct Simulator {
    pub compile: OsString,
    pub arguments: Vec<OsString>,
    pub solve: OsString,
    pub sets: Vec<(String, PathBuf)>,
}

/// A session of a batch: its name, the SHA-256 of its request, and its
/// plots' files, as the compile program's markers name them, in their
/// names' order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub name: OsString,
    pub plots: Vec<OsString>,
}

/// A batch compiled, and solved where [`execute`] made it: its file of
/// simulations, the compile program's index of them, each set's directory
/// of sessions and of their requests, by the set's name, in the simulator's
/// order, and each set's sessions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub simulations: PathBuf,
    pub index: PathBuf,
    pub results: Vec<(String, PathBuf)>,
    pub requests: Vec<(String, PathBuf)>,
    pub sessions: Vec<(String, Vec<Session>)>,
}

impl Batch {
    /// The file of the request of the session `session` of the set at
    /// `set`, in the simulator's format.
    pub fn request(&self, set: usize, session: &Session) -> PathBuf {
        let mut name = session.name.clone();
        name.push(REQUEST);
        self.requests[set].1.join(name)
    }
}

/// A session to solve: its request's file, its plots' files, its set's
/// models, ngspice and the environment to run it in, the caller's deadline
/// in seconds, as the caller spells it, the session's directory, and the
/// solve program.
#[derive(Clone, Copy, Debug)]
pub struct Solving<'a> {
    pub request: &'a Path,
    pub plots: &'a [OsString],
    pub model_root: &'a Path,
    pub ngspice: &'a OsStr,
    pub environment: &'a [(OsString, OsString)],
    pub timeout: Option<&'a OsStr>,
    pub directory: &'a Path,
    pub program: &'a OsStr,
}

/// A session of a batch to solve, as [`solved`] gives it: its set, by its
/// position and its name, its set's models, the session, its request's file
/// and its directory.
#[derive(Clone, Copy, Debug)]
pub struct Batched<'a> {
    pub set: usize,
    pub name: &'a str,
    pub model_root: &'a Path,
    pub session: &'a Session,
    pub request: &'a Path,
    pub directory: &'a Path,
}

/// `prefix` and `value`, as one argument.
fn flag(prefix: &str, value: &OsStr) -> OsString {
    let mut found = OsString::from(prefix);
    found.push(value);
    found
}

/// The name of the signal `number`, as Python's `signal.Signals` names it
/// on this platform, or `signal <number>` of one that it doesn't name: the
/// words of the in-process adapter in Python, which this replaces.
pub fn signal_name(number: i32) -> String {
    let mut named: Vec<(i32, &str)> = vec![
        (libc::SIGHUP, "SIGHUP"),
        (libc::SIGINT, "SIGINT"),
        (libc::SIGQUIT, "SIGQUIT"),
        (libc::SIGILL, "SIGILL"),
        (libc::SIGTRAP, "SIGTRAP"),
        (libc::SIGABRT, "SIGABRT"),
        (libc::SIGBUS, "SIGBUS"),
        (libc::SIGFPE, "SIGFPE"),
        (libc::SIGKILL, "SIGKILL"),
        (libc::SIGUSR1, "SIGUSR1"),
        (libc::SIGSEGV, "SIGSEGV"),
        (libc::SIGUSR2, "SIGUSR2"),
        (libc::SIGPIPE, "SIGPIPE"),
        (libc::SIGALRM, "SIGALRM"),
        (libc::SIGTERM, "SIGTERM"),
        (libc::SIGCHLD, "SIGCHLD"),
        (libc::SIGCONT, "SIGCONT"),
        (libc::SIGSTOP, "SIGSTOP"),
        (libc::SIGTSTP, "SIGTSTP"),
        (libc::SIGTTIN, "SIGTTIN"),
        (libc::SIGTTOU, "SIGTTOU"),
        (libc::SIGURG, "SIGURG"),
        (libc::SIGXCPU, "SIGXCPU"),
        (libc::SIGXFSZ, "SIGXFSZ"),
        (libc::SIGVTALRM, "SIGVTALRM"),
        (libc::SIGPROF, "SIGPROF"),
        (libc::SIGWINCH, "SIGWINCH"),
        (libc::SIGIO, "SIGIO"),
        (libc::SIGSYS, "SIGSYS"),
    ];
    #[cfg(target_os = "linux")]
    named.extend([
        (libc::SIGSTKFLT, "SIGSTKFLT"),
        (libc::SIGPWR, "SIGPWR"),
        (libc::SIGRTMIN(), "SIGRTMIN"),
        (libc::SIGRTMAX(), "SIGRTMAX"),
    ]);
    #[cfg(target_vendor = "apple")]
    named.extend([(libc::SIGEMT, "SIGEMT"), (libc::SIGINFO, "SIGINFO")]);
    named
        .into_iter()
        .find(|(found, _)| *found == number)
        .map_or_else(|| format!("signal {number}"), |(_, name)| name.to_owned())
}

/// The class of the program `what`'s exit, `status`, of what it wrote on
/// its standard error, `stderr`, decoded as UTF-8 with each invalid
/// sequence replaced and one final newline removed: a signal that stopped
/// it [`Error::Machine`]; 1 [`Error::Failed`], in its words, or naming its
/// status where it wrote none; 2 [`Error::Refused`]; 3 [`Error::TimedOut`]
/// of a program that defines it, one given a `deadline`, the solve program;
/// 4 [`Error::Machine`]; and any other status, which neither program
/// defines, the compile program's 3 among them, [`Error::Machine`] too, as
/// a program that doesn't keep its contract.
pub fn classified(
    status: ExitStatus,
    stderr: &[u8],
    what: &str,
    deadline: bool,
) -> Result<(), Error> {
    if let Some(signal) = status.signal() {
        return Err(Error::Machine(format!(
            "{what} was stopped by {}",
            signal_name(signal)
        )));
    }
    let Some(code) = status.code() else {
        return Err(Error::Machine(format!(
            "{what} ended with {status}, which is neither an exit nor a signal"
        )));
    };
    if code == 0 {
        return Ok(());
    }
    let message = String::from_utf8_lossy(stderr);
    let message = message.strip_suffix('\n').unwrap_or(&message).to_owned();
    Err(match code {
        FAILED if message.is_empty() => Error::Failed(format!("{what} failed with status {code}")),
        FAILED => Error::Failed(message),
        USAGE => Error::Refused(message),
        TIMEOUT if deadline => Error::TimedOut(message),
        IO => Error::Machine(message),
        _ => Error::Machine(format!(
            "{what} exited with status {code}, which it doesn't define: {message}"
        )),
    })
}

/// Runs `command`, the program `program`, `what`, until it exits, and gives
/// its exit's class ([`classified`]), as Python's `subprocess.run` ran the
/// adapter's programs: with its caller's standard input and environment,
/// what it writes on its standard output and error held, every other
/// descriptor closed at its exec and SIGPIPE and SIGXFSZ at their defaults
/// ([`restored`]), in a process group of its own. `stop` is asked whether to
/// stop before it starts, at least every [`ASK_EVERY`] as it runs, and once
/// it has exited: where it says so, a program that runs is killed, with its
/// group, and reaped, and this is [`Error::Interrupted`].
fn ran(
    command: Command,
    program: &OsStr,
    what: &str,
    deadline: bool,
    stop: Stop<'_>,
) -> Result<(), Error> {
    ran_with(command, program, what, deadline, stop, true)
}

/// [`ran`], marking the child's descriptors at once (`close_range`) where
/// `at_once` and the kernel can, and else each that [`highest_open`]
/// bounds: a test's way to the path of a kernel that can't.
fn ran_with(
    mut command: Command,
    program: &OsStr,
    what: &str,
    deadline: bool,
    stop: Stop<'_>,
    at_once: bool,
) -> Result<(), Error> {
    // A signal that the caller was sent since its last program, which
    // exited before it was asked, stops the batch before this one.
    if stop() {
        return Err(Error::Interrupted);
    }
    command
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // A group of its own, which a cancellation kills whole, ngspice
        // with the solve program, and which a terminal's interrupt, sent to
        // the caller's group, doesn't reach: the caller's handler stops it.
        .process_group(0);
    // Read before the fork, as the child may call only what is safe in a
    // signal's handler.
    let highest = highest_open();
    // SAFETY: `restored` runs in the child between its fork and its exec,
    // and calls only functions that are safe in a signal's handler
    // (`syscall`, `fcntl`, `signal`), allocating nothing and touching no
    // lock.
    unsafe {
        command.pre_exec(move || {
            restored(highest, at_once);
            Ok(())
        });
    }
    let failed = |error: io::Error| Error::io(error, Path::new(program));
    let mut child = command.spawn().map_err(failed)?;
    match waited(&mut child, stop) {
        Ok(Some((status, said))) => {
            // A signal sent as it ran, which it exited before the driver
            // asked, stops the batch before the next program, as Python
            // raised it as `subprocess.run` returned.
            if stop() {
                return Err(Error::Interrupted);
            }
            classified(status, &said, what, deadline)
        }
        Ok(None) => Err(Error::Interrupted),
        Err(error) => {
            // The program goes with its caller's failure, as
            // `subprocess.run` killed it.
            let _ = killed(&mut child);
            Err(failed(error))
        }
    }
}

/// `child`, a program in a group of its own, killed with every process of
/// its group, which it may already be, and reaped.
fn killed(child: &mut Child) -> io::Result<()> {
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: `kill` sends a signal to the group that the program
        // leads, which, not yet reaped, no other group can be.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    let _ = child.kill();
    child.wait().map(drop)
}

/// The highest descriptor that the child marks to close at its exec one by
/// one, where its kernel can't mark them all at once: the highest that this
/// process holds open, which it lists before the fork (`/proc/self/fd`),
/// and at least its limit's, but [`MARKED_ONE_BY_ONE`], for one opened
/// since by another thread.
fn highest_open() -> libc::c_int {
    // SAFETY: `sysconf` reads a limit.
    let limit = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) };
    let limit = if limit <= 0 {
        1024
    } else {
        libc::c_int::try_from(limit).map_or(MARKED_ONE_BY_ONE, |found| found.min(MARKED_ONE_BY_ONE))
    };
    let listed = fs::read_dir("/proc/self/fd").ok().and_then(|found| {
        found
            .filter_map(|entry| {
                entry
                    .ok()?
                    .file_name()
                    .to_str()?
                    .parse::<libc::c_int>()
                    .ok()
            })
            .max()
    });
    listed.map_or(limit, |highest| highest.max(limit))
}

/// In the child, between its fork and its exec, what Python's
/// `subprocess` gave a program (`close_fds`, `restore_signals`): every
/// descriptor above the standard streams marked to close at the exec, at once
/// where `at_once` and the kernel can (`close_range`), else each up to
/// `highest`; and SIGPIPE and SIGXFSZ, which Python ignores, at their
/// defaults. Marked, not closed, so that the pipe by which Rust's `Command`
/// hears of an exec that fails stays open until the exec. Calls only what is
/// safe in a signal's handler.
fn restored(highest: libc::c_int, at_once: bool) {
    #[cfg(target_os = "linux")]
    // SAFETY: `close_range` takes three integers and touches no memory.
    let marked = at_once
        && unsafe {
            libc::syscall(
                libc::SYS_close_range,
                3 as libc::c_uint,
                libc::c_uint::MAX,
                libc::CLOSE_RANGE_CLOEXEC,
            )
        } == 0;
    // Only Linux's kernel can mark them all at once, so elsewhere `at_once`
    // has nothing to choose.
    #[cfg(not(target_os = "linux"))]
    let marked = {
        let _ = at_once;
        false
    };
    if !marked {
        for descriptor in 3..=highest {
            // SAFETY: `fcntl` of a descriptor that isn't open fails, and
            // changes nothing.
            unsafe { libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC) };
        }
    }
    for signal in [libc::SIGPIPE, libc::SIGXFSZ] {
        // SAFETY: `signal` sets the disposition of a signal.
        unsafe { libc::signal(signal, libc::SIG_DFL) };
    }
}

/// What `child` wrote on its standard error, and its exit, once both of its
/// pipes have ended and it has exited, its standard output read and dropped
/// as it comes; asking `stop` whether to stop by a deadline, every
/// [`ASK_EVERY`] whatever comes on its pipes, and None where it says so,
/// `child` killed, with its group, and reaped.
fn waited(child: &mut Child, stop: Stop<'_>) -> io::Result<Option<(ExitStatus, Vec<u8>)>> {
    let mut output = child.stdout.take();
    let mut error = child.stderr.take();
    let mut said = Vec::new();
    let mut buffer = vec![0u8; 1 << 16];
    let mut next = Instant::now() + ASK_EVERY;
    let mut stopped = |child: &mut Child, next: &mut Instant| -> io::Result<bool> {
        if Instant::now() < *next {
            return Ok(false);
        }
        *next = Instant::now() + ASK_EVERY;
        if !stop() {
            return Ok(false);
        }
        killed(child)?;
        Ok(true)
    };
    while output.is_some() || error.is_some() {
        let mut descriptors: Vec<libc::pollfd> = [
            output.as_ref().map(AsRawFd::as_raw_fd),
            error.as_ref().map(AsRawFd::as_raw_fd),
        ]
        .into_iter()
        .flatten()
        .map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
        let count = libc::nfds_t::try_from(descriptors.len()).expect("two descriptors");
        // Until the next ask, rounded up, so that what comes on the pipes
        // puts it off no further.
        let left = next.saturating_duration_since(Instant::now());
        let wait = libc::c_int::try_from(left.as_micros().div_ceil(1000)).expect("a short wait");
        // SAFETY: `descriptors` holds `count` descriptors, which `poll`
        // writes the events of.
        if unsafe { libc::poll(descriptors.as_mut_ptr(), count, wait) } < 0 {
            let failed = io::Error::last_os_error();
            if failed.kind() != ErrorKind::Interrupted {
                return Err(failed);
            }
        }
        for found in descriptors.iter().filter(|found| found.revents != 0) {
            let of_error = error.as_ref().map(AsRawFd::as_raw_fd) == Some(found.fd);
            let read = if of_error {
                error.as_mut().map(|pipe| pipe.read(&mut buffer))
            } else {
                output.as_mut().map(|pipe| pipe.read(&mut buffer))
            };
            match read {
                Some(Ok(0)) if of_error => error = None,
                Some(Ok(0)) => output = None,
                Some(Ok(length)) if of_error => said.extend_from_slice(&buffer[..length]),
                Some(Ok(_)) | None => {}
                Some(Err(failed)) if failed.kind() == ErrorKind::Interrupted => {}
                Some(Err(failed)) => return Err(failed),
            }
        }
        if stopped(child, &mut next)? {
            return Ok(None);
        }
    }
    // Both pipes have ended, as a program's do as it exits: its exit comes
    // at once, and the waits between tries grow, to the next ask at most,
    // for one that closed them and runs on.
    let mut pause = Duration::from_millis(1);
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some((status, said)));
        }
        if stopped(child, &mut next)? {
            return Ok(None);
        }
        std::thread::sleep(pause.min(next.saturating_duration_since(Instant::now())));
        pause = (pause * 2).min(ASK_EVERY);
    }
}

/// The names of the entries of `directory` that `keep` takes, in their
/// bytes' order; none where it can't be read, as Python's `Path.glob` of
/// the adapter that this replaces gave none.
fn entries(directory: &Path, keep: impl Fn(&OsStr) -> bool) -> Vec<OsString> {
    let Ok(found) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut names: Vec<OsString> = found
        .map_while(Result::ok)
        .map(|entry| entry.file_name())
        .filter(|name| keep(name))
        .collect();
    names.sort_by(|one, other| one.as_bytes().cmp(other.as_bytes()));
    names
}

/// Compiles `simulations`, a `StageSimulations`' bytes, as a pool's first
/// stage, with `simulator`'s compile program, into `directory`, an empty
/// directory of the caller's: the batch, each set's directory of sessions
/// not yet made, and each set's sessions, each its name and its plots'
/// files, in their names' order. A simulation that doesn't compile is
/// [`Error::Failed`], in the compile program's words. `stop` is asked
/// whether to stop it as it runs ([`ran`]).
pub fn compile(
    simulations: &[u8],
    simulator: &Simulator,
    directory: &Path,
    stop: Stop<'_>,
) -> Result<Batch, Error> {
    let path = directory.join(SIMULATIONS);
    fs::write(&path, simulations).map_err(|error| Error::io(error, &path))?;
    let index = directory.join(COMPILED);
    let requests = directory.join(REQUESTS);
    let plots = directory.join(PLOTS);
    let mut command = Command::new(&simulator.compile);
    command
        .args(&simulator.arguments)
        .arg(flag("--simulations=", path.as_os_str()))
        .arg("--stage=0")
        .arg(flag("--compiled=", index.as_os_str()))
        .arg(flag("--next-state=", directory.join(STATE).as_os_str()));
    for (name, _) in &simulator.sets {
        let mut given = flag("--requests=", OsStr::new(name));
        given.push("=");
        given.push(requests.join(name));
        command.arg(given);
    }
    command.arg(flag("--plots=", plots.as_os_str()));
    ran(command, &simulator.compile, COMPILE_PROGRAM, false, stop)?;
    let sessions = simulator
        .sets
        .iter()
        .map(|(name, _)| {
            let found = entries(&requests.join(name), |file| {
                file.as_bytes().ends_with(REQUEST.as_bytes())
            })
            .into_iter()
            .map(|file| {
                // The request's stem, as Python's `Path.stem` gave it of a
                // name that ends with `.binpb`.
                let name = Path::new(&file)
                    .file_stem()
                    .map_or_else(|| file.clone(), OsStr::to_owned);
                let plots = entries(&plots.join(&name), |_| true);
                Session { name, plots }
            })
            .collect();
            (name.clone(), found)
        })
        .collect();
    Ok(Batch {
        simulations: path,
        index,
        results: simulator
            .sets
            .iter()
            .map(|(name, _)| (name.clone(), directory.join(name)))
            .collect(),
        requests: simulator
            .sets
            .iter()
            .map(|(name, _)| (name.clone(), requests.join(name)))
            .collect(),
        sessions,
    })
}

/// Solves `solving`'s request with its solve program on its set's models
/// into its directory, the caller's, writing its protobuf and each of its
/// plots' files. Its directory is a fresh one of each session, absent or an
/// empty directory, which the solve program replaces with the session's
/// directory, which it writes beside it and renames, so that it holds one
/// run's whole session, or is left as it was where the session fails; any
/// other is refused, [`Error::Refused`], before ngspice runs. It runs
/// ngspice in its environment and, given a deadline, kills ngspice past it,
/// [`Error::TimedOut`]; a session that fails is [`Error::Failed`], and the
/// program's own I/O, or a signal that stops it, [`Error::Machine`]. `stop`
/// is asked whether to stop it as it runs ([`ran`]).
pub fn solve(solving: &Solving, stop: Stop<'_>) -> Result<(), Error> {
    let mut command = Command::new(solving.program);
    command
        .arg(flag("--request=", solving.request.as_os_str()))
        .arg(flag(
            "--output=",
            solving.directory.join(SESSION).as_os_str(),
        ));
    for plot in solving.plots {
        command.arg(flag("--plot=", solving.directory.join(plot).as_os_str()));
    }
    command
        .arg(flag("--model-root=", solving.model_root.as_os_str()))
        .arg(flag("--ngspice=", solving.ngspice));
    for (name, value) in solving.environment {
        let mut given = flag("--env=", name);
        given.push("=");
        given.push(value);
        command.arg(given);
    }
    if let Some(timeout) = solving.timeout {
        command.arg(flag("--timeout-s=", timeout));
    }
    ran(command, solving.program, SOLVE_PROGRAM, true, stop)?;
    // A result that is missing or doesn't decode its reader refuses, as of
    // the data.
    let session = solving.directory.join(SESSION);
    let bytes = match fs::read(&session) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(Error::io(error, &session)),
    };
    match SessionResult::decode_from_slice(&bytes)
        .ok()
        .as_ref()
        .and_then(recorded)
    {
        Some(why) => Err(Error::Failed(why)),
        None => Ok(()),
    }
}

/// The words of the first analysis that `result`, a session's, records as
/// failed (`SessionResult.failed`), as a session that fails is raised: its
/// plots, ngspice's words of the abort, of one that followed it the abort's
/// plots before them, and the end of ngspice's log; none of a session that
/// records none.
pub fn recorded(result: &SessionResult) -> Option<String> {
    let failed = result.failed.first()?;
    let plots = failed.plots.join(", ");
    let what = match failed.fate.as_known() {
        Some(Fate::AFTER) => format!(
            "the analysis of {plots} followed one that ngspice aborted in the same reading of \
             the circuit, of {}",
            failed.abort.join(", ")
        ),
        _ => format!("ngspice aborted the analysis of {plots}"),
    };
    Some(format!("{what}:\n{}\n{}", failed.words, failed.log))
}

/// A new directory of this call's own in `parent`, the caller's temporary
/// directory, which Python's `tempfile.gettempdir()` gives, as the adapter
/// that this replaces made its own there: `ledare-solve-<pid>-<nanoseconds>-
/// <try>`, mode 0700, made exclusively, a name that is taken, by another
/// thread or process, taking the next try.
pub fn temporary_in(parent: &Path) -> Result<PathBuf, Error> {
    let process = std::process::id();
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    let mut attempt = 0u32;
    loop {
        let path = parent.join(format!("ledare-solve-{process}-{started}-{attempt}"));
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists && attempt < 1000 => {
                attempt += 1;
            }
            Err(error) => return Err(Error::io(error, &path)),
        }
    }
}

/// Solves `request`, a session's request's bytes in the simulator's format,
/// as [`solve`] solves the file `solving.request`, which it writes in a
/// directory of its own in `temporary` (`request.binpb`, [`temporary_in`])
/// and removes after, and gives its directory's protobuf's bytes. Where the
/// session fails, it fails as [`solve`] does; where only the removal does,
/// it fails as the driver's own I/O.
pub fn solve_request(
    request: &[u8],
    solving: &Solving,
    temporary: &Path,
    stop: Stop<'_>,
) -> Result<Vec<u8>, Error> {
    let own = temporary_in(temporary)?;
    let given = own.join("request.binpb");
    let solved = fs::write(&given, request)
        .map_err(|error| Error::io(error, &given))
        .and_then(|()| {
            solve(
                &Solving {
                    request: &given,
                    ..*solving
                },
                stop,
            )
        });
    let removed = fs::remove_dir_all(&own).map_err(|error| Error::io(error, &own));
    solved?;
    removed?;
    let session = solving.directory.join(SESSION);
    fs::read(&session).map_err(|error| Error::io(error, &session))
}

/// Solves each session of `batch`, compiled of `simulator` into `directory`,
/// with `solve`: each set's, in the simulator's order, in a directory of its
/// set's own, `<set>`, which it makes first, each session's in the
/// directory `<set>/<session>`, in their names' order. Stops at the first
/// that fails, which keeps the sessions solved before it.
pub fn solved<E: From<Error>>(
    batch: &Batch,
    simulator: &Simulator,
    mut solve: impl FnMut(Batched<'_>) -> Result<(), E>,
) -> Result<(), E> {
    for (set, ((name, model_root), (results, (listed, sessions)))) in simulator
        .sets
        .iter()
        .zip(
            batch
                .results
                .iter()
                .map(|(_, path)| path)
                .zip(&batch.sessions),
        )
        .enumerate()
    {
        debug_assert_eq!(name, listed);
        fs::create_dir(results).map_err(|error| Error::io(error, results))?;
        for session in sessions {
            let request = batch.request(set, session);
            let directory = results.join(&session.name);
            solve(Batched {
                set,
                name,
                model_root,
                session,
                request: &request,
                directory: &directory,
            })?;
        }
    }
    Ok(())
}

/// Compiles `simulations`, a `StageSimulations`' bytes, with `simulator`'s
/// compile program once ([`compile`], asking `stop`), and solves each of its
/// sessions with `solve` ([`solved`]), into `directory`, the caller's, an
/// empty directory. Fails as they do; a failure leaves the sessions solved
/// before it.
pub fn execute<E: From<Error>>(
    simulations: &[u8],
    simulator: &Simulator,
    directory: &Path,
    stop: Stop<'_>,
    solve: impl FnMut(Batched<'_>) -> Result<(), E>,
) -> Result<Batch, E> {
    let batch = compile(simulations, simulator, directory, stop)?;
    solved(&batch, simulator, solve)?;
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program run with its descriptors marked one by one, as on a kernel
    /// without `CLOSE_RANGE_CLOEXEC`, holds no descriptor of its caller's
    /// above the caller's limit: the caller's limit lowered to 64, below a
    /// descriptor that it holds, 200, which a child would inherit.
    #[test]
    fn one_by_one_marks_a_descriptor_above_the_limit() {
        let held = fs::File::open("/dev/null").unwrap();
        // SAFETY: `dup2` of a descriptor that `held` holds open.
        assert_eq!(unsafe { libc::dup2(held.as_raw_fd(), 200) }, 200);
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `getrlimit` writes `limit`.
        assert_eq!(
            unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) },
            0
        );
        let lowered = libc::rlimit {
            rlim_cur: 64,
            rlim_max: limit.rlim_max,
        };
        // SAFETY: `setrlimit` reads `lowered`.
        assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &lowered) }, 0);
        let mut command = Command::new("/bin/sh");
        command.args([
            "-c",
            "if [ -e /proc/self/fd/200 ]; then echo 'held 200' >&2; exit 1; fi",
        ]);
        let outcome = ran_with(
            command,
            OsStr::new("/bin/sh"),
            "the program",
            false,
            &mut || false,
            false,
        );
        // SAFETY: restores the limit and closes the descriptor that it made.
        unsafe {
            libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
            libc::close(200);
        }
        assert!(outcome.is_ok(), "{outcome:?}");
    }
}
