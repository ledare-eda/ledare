# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`kernel.solve`, which runs the ngspice simulator's solve program
(ledare/toolbox/ngspice/solver, whose kernel_test holds its plots to
ngspice's raw plots and its failures to the Python kernel's words) for
in-process callers, of a stand-in for ngspice: what it gives the solve
program and ngspice, where it writes a session's files, and what it raises;
and `kernel.ngspice`, where those callers find ngspice. The driver of the
two programs (ledare/sim/driver.rs) through its bindings, of stand-ins for
the programs: the class and the words of each exit, a program that can't
start, how `execute` calls a `Solve` given and holds each session's result
to its protobuf, a child forked as another thread is in the driver, a
signal that the caller alone is sent as a program runs, what a program
inherits of its caller, and where a request's temporary directory goes. `kernel.execute` of a PDK's own programs the tests
that simulate in process run (combined_test.py, sessions_test.py)."""

from __future__ import annotations

import os
import signal
import struct
import tempfile
import threading
import time
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import cast
from unittest import mock

from google.protobuf.message import DecodeError

from ledare.pdk import pdk as pdk_lib
from ledare.sim import kernel, session_pb2, vector_pb2
from ledare.toolbox.ngspice import request_pb2

_HEADER = (
    b"Title: fixed\nPlotname: Operating Point\nFlags: real\nNo. Variables: 1\n"
    b"No. Points: 1\nVariables:\n\t0\tv(out)\tvoltage\nBinary:\n"
)

# The deadlines, in seconds, that the test of the deadline gives in turn,
# until its stand-in has written its marker in the first half of one: a
# loaded machine may not run the stand-in that far by a second. The last
# leaves the test well within its timeout (BUILD.bazel).
_DEADLINES = (1, 2, 4, 8, 16)


def _in_time(marker: Path, started: int, deadline: int) -> bool:
    """Whether the stand-in wrote `marker`, a line, in the first half of its
    `deadline`, which began after `started` (`time.time_ns`). What it wrote
    before then the kernel has read by its deadline: it had the other half
    to read it."""
    try:
        text, written = marker.read_text(), marker.stat().st_mtime_ns
    except FileNotFoundError:
        return False
    return text.endswith("\n") and written - started < deadline * 500_000_000


def _raw() -> bytes:
    return _HEADER.replace(
        b"Plotname", b"Date: today\nCommand: x\nPlotname"
    ) + struct.pack("<d", 1.25)


# What the pinned ngspice states on its error stream of `_request`'s
# operating point where it completes it.
_STATED = (
    "ledare-status: op started\nledare-status: op completed\n"
    "ledare-status: write ./point.raw\nledare-status: end\n"
)


def _request() -> request_pb2.SessionRequest:
    """A request of an operating point's plot of `v(out)`, the net `out`,
    as the ngspice simulator's compile program writes one, with the
    sequence of its one analysis."""
    return request_pb2.SessionRequest(
        analyses=[request_pb2.Analysis(command="op", plots=[0])],
        deck=".include @LEDARE_MODELS@/model.spice\nwrite @LEDARE_OUTPUT@/point.raw\n",
        spiceinit=["set ngbehavior=hsa"],
        outputs=[
            request_pb2.Output(
                name="point.raw",
                kind=request_pb2.Output.PLOT,
                plot_prefix="operating point",
                role="op",
                table=0,
                result="point.arrow",
            )
        ],
        tables=[
            request_pb2.Table(
                vectors=[
                    request_pb2.Named(
                        ngspice="v(out)",
                        vector=vector_pb2.Vector(
                            quantity="voltage", path=["out"], kind="voltage", unit="V"
                        ),
                    )
                ]
            )
        ],
    )


def _solve(
    request: request_pb2.SessionRequest,
    model_root: Path,
    ngspice: str,
    environment: dict[str, str],
    *,
    timeout: int | None,
    directory: Path,
) -> session_pb2.SessionResult:
    """`kernel.solve` of `request`, of its one plot."""
    return kernel.solve(
        request.SerializeToString(deterministic=True),
        ["point.arrow"],
        model_root,
        ngspice,
        environment,
        timeout=timeout,
        directory=directory,
    )


def _program(path: Path, script: str) -> str:
    """A stand-in for a program, the shell script `script`, at `path`."""
    path.write_text(f"#!/bin/sh\n{script}")
    path.chmod(0o755)
    return str(path)


def _simulator(compile_program: str, solve_program: str) -> kernel.Simulator:
    """A simulator of stand-ins, of one set of models, `ordinary`."""
    return kernel.Simulator(
        compile=compile_program,
        arguments=("--descriptor=d.binpb",),
        solve=solve_program,
        sets=(("ordinary", Path("/models/ordinary")),),
    )


# A stand-in for a compile program that compiles one session, `s1`, of a plot
# of its own, `point.arrow`.
_COMPILES_ONE = """\
for arg in "$@"; do case $arg in
--requests=ordinary=*) requests=${arg#--requests=ordinary=};;
--plots=*) plots=${arg#--plots=};;
--compiled=*) compiled=${arg#--compiled=};;
esac; done
mkdir -p "$requests" "$plots/s1"
printf 'request' > "$requests/s1.binpb"
touch "$plots/s1/point.arrow" "$compiled"
"""

# A stand-in for a solve program that writes its session's protobuf, empty.
_SOLVES = """\
for arg in "$@"; do case $arg in --output=*) out=${arg#--output=};; esac; done
mkdir -p "$(dirname "$out")"
touch "$out"
"""


class KernelTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        (self.directory / "plot.raw").write_bytes(_raw())
        self.out = self.directory / "out"
        self.out.mkdir()

    def stand_in(self, script: str) -> str:
        ngspice = self.directory / "ngspice"
        ngspice.write_text(script)
        ngspice.chmod(0o755)
        return str(ngspice)

    def test_execution_substitutes_paths_and_writes_where_it_is_told(self) -> None:
        """The kernel gives ngspice the deck with its placeholders
        substituted, the session's directory as `.`, where ngspice runs, the
        caller's environment and the session's directory as its HOME, and
        writes the session's files in the caller's directory: its protobuf,
        of its digest, which `solve` returns, and its plot's Arrow file."""
        ngspice = self.stand_in(
            '#!/bin/sh\nset -e\ncp "$2" "$WHERE/deck"\n'
            'echo "$HOME $MODEL_FLAG" > "$WHERE/seen"\n'
            'cp "$WHERE/plot.raw" point.raw\n'
            f"printf '%s' '{_STATED}' >&2\n"
        )
        environment = {
            "PATH": os.environ["PATH"],
            "MODEL_FLAG": "value",
            "WHERE": str(self.directory),
        }
        request = _request()
        written = self.directory / "session"
        written.mkdir()
        result = _solve(
            request,
            Path("/models"),
            ngspice,
            environment,
            timeout=17,
            directory=written,
        )
        self.assertEqual(
            result.request_digest,
            kernel.digest(request.SerializeToString(deterministic=True)),
        )
        self.assertEqual(
            sorted(path.name for path in written.iterdir()),
            ["point.arrow", "session.binpb"],
        )
        self.assertEqual(
            kernel.files(["point.arrow"], written),
            [written / "session.binpb", written / "point.arrow"],
        )
        home, flag = (self.directory / "seen").read_text().split()
        self.assertEqual(flag, "value")
        self.assertEqual(
            (self.directory / "deck").read_text(),
            ".include /models/model.spice\nwrite ./point.raw\n",
        )
        self.assertFalse(Path(home).exists())

    def test_a_failed_session_raises_with_the_kernels_message(self) -> None:
        ngspice = self.stand_in("#!/bin/sh\necho 'Error: no such model'\nexit 1\n")
        with self.assertRaises(kernel.SimulationError) as raised:
            _solve(
                _request(),
                self.directory,
                ngspice,
                {},
                timeout=None,
                directory=self.out,
            )
        self.assertNotIsInstance(raised.exception, kernel.SimulationTimeout)
        self.assertEqual(str(raised.exception), "ngspice failed:\nError: no such model")
        self.assertEqual(list(self.out.iterdir()), [])
        request = _request()
        request.outputs[0].name = "../escape.raw"
        # A request that its compile program got wrong is its caller's
        # mistake, refused before ngspice runs (exit 2).
        with self.assertRaisesRegex(ValueError, "basenames"):
            _solve(
                request, self.directory, ngspice, {}, timeout=None, directory=self.out
            )

    def test_a_recorded_failure_raises_as_a_failed_session(self) -> None:
        """A session whose analysis ngspice aborted, which the kernel
        records in its result and writes whole, exiting 0, `solve` raises
        as a session that fails, `SimulationError`, in the record's words:
        an in-process caller measures no analysis that failed."""
        ngspice = self.stand_in(
            "#!/bin/sh\n"
            "printf '%s' 'ledare-status: op started\n"
            "Error: The operating point could not be simulated successfully.\n"
            "op simulation(s) aborted\nledare-status: op aborted 103\n"
            "Error during '\"'\"'write'\"'\"': no writable vector found.\n"
            "ledare-status: end\n' >&2\n"
            'printf \'Error: incomplete or empty netlist\n       or no ".plot", '
            '".print", or ".fourier" lines in batch mode;\nno simulations run!\n\' >&2\n'
            "exit 1\n"
        )
        with self.assertRaises(kernel.SimulationError) as raised:
            _solve(
                _request(),
                self.directory,
                ngspice,
                {},
                timeout=None,
                directory=self.out,
            )
        self.assertNotIsInstance(raised.exception, kernel.SimulationTimeout)
        self.assertTrue(
            str(raised.exception).startswith(
                "ngspice aborted the analysis of point.arrow:\n"
                "Error: The operating point could not be simulated successfully.\n"
                "op simulation(s) aborted\n"
            ),
            str(raised.exception),
        )

    def test_the_kernels_own_io_failure_raises_os_error(self) -> None:
        """Where the kernel's own I/O fails, not the session, as where
        ngspice isn't there, `solve` raises OSError, as the Python kernel
        raised it, which session_cache doesn't keep, not SimulationError."""
        missing = str(self.directory / "missing")
        with self.assertRaises(OSError) as raised:
            _solve(
                _request(),
                self.directory,
                missing,
                {},
                timeout=None,
                directory=self.out,
            )
        self.assertNotIsInstance(raised.exception, kernel.SimulationError)
        self.assertEqual(
            str(raised.exception),
            "can't run ngspice: No such file or directory (os error 2)",
        )

    def test_a_kernel_that_a_signal_stops_raises_os_error(self) -> None:
        """A kernel that a signal stops, as one of a test or a script that
        is interrupted, says nothing of the session: `solve` raises OSError,
        which session_cache doesn't keep, not SimulationError."""
        stopped = self.directory / "stopped"
        stopped.write_text("#!/bin/sh\nkill -TERM $$\n")
        stopped.chmod(0o755)
        with mock.patch.object(kernel, "_kernel", return_value=str(stopped)):
            with self.assertRaises(OSError) as raised:
                _solve(
                    _request(),
                    self.directory,
                    "ngspice",
                    {},
                    timeout=None,
                    directory=self.out,
                )
        self.assertNotIsInstance(raised.exception, kernel.SimulationError)
        self.assertEqual(
            str(raised.exception), "the solve program was stopped by SIGTERM"
        )

    def test_each_exit_status_raises_its_class(self) -> None:
        """Each program's exit status raises its class, in the program's
        words, as the adapter in Python raised them (sim_driver::classified):
        1 SimulationError, 2 ValueError, 3 SimulationTimeout of the solve
        program alone, which alone defines it, 4 OSError; and a status that
        neither defines, the compile program's 3 among them, OSError, never
        SimulationError, naming the program and the status."""
        for status, solving, raised_as, words in (
            (1, False, kernel.SimulationError, "said"),
            (1, True, kernel.SimulationError, "said"),
            (2, False, ValueError, "said"),
            (2, True, ValueError, "said"),
            (3, True, kernel.SimulationTimeout, "said"),
            (
                3,
                False,
                OSError,
                "the compile program exited with status 3, which it doesn't "
                "define: said",
            ),
            (4, False, OSError, "said"),
            (4, True, OSError, "said"),
            (
                17,
                True,
                OSError,
                "the solve program exited with status 17, which it doesn't "
                "define: said",
            ),
            (
                17,
                False,
                OSError,
                "the compile program exited with status 17, which it doesn't "
                "define: said",
            ),
        ):
            with self.subTest(status=status, solving=solving):
                program = _program(
                    self.directory / f"exits_{status}",
                    f"echo 'said' >&2\nexit {status}\n",
                )
                with self.assertRaises(raised_as) as raised:
                    self.ran(program, solving)
                self.assertIs(type(raised.exception), raised_as)
                self.assertEqual(str(raised.exception), words)
        # A failure that says nothing names its status; a signal that stops
        # either program is the machine's, by the signal's name.
        for solving, what in ((False, "compile"), (True, "solve")):
            with self.subTest(solving=solving):
                silent = _program(self.directory / "silent", "exit 1\n")
                with self.assertRaises(kernel.SimulationError) as raised:
                    self.ran(silent, solving)
                self.assertEqual(
                    str(raised.exception), f"the {what} program failed with status 1"
                )
                stopped = _program(self.directory / "stopped", "kill -TERM $$\n")
                with self.assertRaises(OSError) as raised:
                    self.ran(stopped, solving)
                self.assertIs(type(raised.exception), OSError)
                self.assertEqual(
                    str(raised.exception), f"the {what} program was stopped by SIGTERM"
                )

    def ran(self, program: str, solving: bool) -> None:
        """Runs `program` as a solve program where `solving`, of a request
        and a fresh directory, and as a compile program otherwise, of a
        batch's directory."""
        if solving:
            out = self.directory / "solved"
            out.mkdir(exist_ok=True)
            kernel.solve(
                b"request",
                [],
                self.directory,
                "ngspice",
                {},
                timeout=None,
                directory=out,
                program=program,
            )
        else:
            batch = Path(tempfile.mkdtemp(dir=self.directory))
            kernel.compile_batch(b"simulations", _simulator(program, program), batch)

    def test_a_program_that_cant_start_raises_its_os_error(self) -> None:
        """A program that isn't there raises the OSError of its errno, its
        class and its words, naming it, as Python's `subprocess.run` raised
        it; a file of the batch that can't be written raises as Python's own
        I/O did."""
        missing = str(self.directory / "missing")
        with self.assertRaises(FileNotFoundError) as raised:
            self.ran(missing, False)
        self.assertEqual(
            str(raised.exception), f"[Errno 2] No such file or directory: '{missing}'"
        )
        self.assertEqual(raised.exception.filename, missing)
        with self.assertRaises(FileNotFoundError) as raised:
            self.ran(missing, True)
        self.assertEqual(
            str(raised.exception), f"[Errno 2] No such file or directory: '{missing}'"
        )
        absent = self.directory / "absent"
        with self.assertRaises(FileNotFoundError) as raised:
            kernel.compile_batch(b"", _simulator(missing, missing), absent)
        self.assertEqual(
            str(raised.exception),
            f"[Errno 2] No such file or directory: '{absent / 'simulations.binpb'}'",
        )

    def test_a_simulation_past_its_deadline_is_killed_and_fails(self) -> None:
        """Given a deadline, as an in-process caller gives it, the
        kernel bounds ngspice's time: past it, ngspice is killed, and
        `solve` raises SimulationTimeout with what ngspice wrote. (The
        stand-in execs its sleep, as //third_party/ngspice's launcher execs
        ngspice.) The stand-in writes its pid after its output, and the test
        retries with a longer deadline (`_DEADLINES`) until it had written
        it in time, as on a loaded machine the stand-in may not have written
        anything by a deadline of a second."""
        ngspice = self.stand_in(
            '#!/bin/sh\necho started\necho "$$" > "$PID_FILE"\nexec sleep 60\n'
        )
        pid = self.directory / "pid"
        environment = {"PATH": os.environ["PATH"], "PID_FILE": str(pid)}
        for deadline in _DEADLINES:
            pid.unlink(missing_ok=True)
            started = time.time_ns()
            with self.assertRaises(kernel.SimulationTimeout) as raised:
                _solve(
                    _request(),
                    self.directory,
                    ngspice,
                    environment,
                    timeout=deadline,
                    directory=self.out,
                )
            written = pid.read_text() if pid.is_file() else ""
            if written.endswith("\n"):
                # Killed and reaped, in an attempt that counts or not.
                with self.assertRaises(ProcessLookupError):
                    os.kill(int(written), 0)
            if _in_time(pid, started, deadline):
                break
        else:
            self.fail(
                f"the stand-in wrote no pid in time by deadlines of {_DEADLINES} s"
            )
        self.assertEqual(
            str(raised.exception),
            f"ngspice exceeded its {deadline} second timeout:\nstarted",
        )


class ExecuteTest(unittest.TestCase):
    """`execute` of stand-ins for a PDK's programs, its simulator given in
    the PDK's place."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.batch = self.directory / "batch"
        self.batch.mkdir()
        self.given = _simulator(
            _program(self.directory / "compile", _COMPILES_ONE),
            _program(self.directory / "solve", _SOLVES),
        )
        patched = mock.patch.object(kernel, "simulator", return_value=self.given)
        patched.start()
        self.addCleanup(patched.stop)

    def execute(self, solve: kernel.Solve = kernel.solve) -> kernel.Compiled:
        return kernel.execute(
            b"simulations",
            cast(pdk_lib.Pdk, None),
            "ngspice",
            self.environment,
            timeout=7,
            directory=self.batch,
            solve=solve,
        )

    environment: dict[str, str] = {"A": "1"}

    def test_it_solves_each_session_with_the_solve_program(self) -> None:
        compiled = self.execute()
        self.assertEqual(
            compiled,
            kernel.Compiled(
                simulations=self.batch / "simulations.binpb",
                index=self.batch / "compiled.binpb",
                results=(("ordinary", self.batch / "ordinary"),),
                requests=(("ordinary", self.batch / "_requests" / "ordinary"),),
            ),
        )
        self.assertEqual(
            (self.batch / "simulations.binpb").read_bytes(), b"simulations"
        )
        self.assertEqual(compiled.request("ordinary", "s1"), b"request")
        self.assertTrue((self.batch / "ordinary" / "s1" / kernel.SESSION).is_file())

    def test_a_given_solve_is_called_as_the_adapter_called_it(self) -> None:
        """A `Solve` given, as session_cache's, solves each session in the
        driver's place, given the very objects that `execute` was, and the
        session's directory in its set's."""
        calls = []

        def solved(
            request: bytes,
            plots: Sequence[str],
            model_root: Path,
            ngspice: str,
            environment: Mapping[str, str],
            *,
            timeout: int | None,
            directory: Path,
            program: str | None = None,
        ) -> session_pb2.SessionResult:
            calls.append(
                (request, plots, model_root, ngspice, environment, timeout, directory)
            )
            self.assertIs(model_root, self.given.sets[0][1])
            self.assertIs(environment, self.environment)
            self.assertEqual(program, self.given.solve)
            self.assertTrue(directory.parent.is_dir())
            return session_pb2.SessionResult()

        self.execute(solved)
        self.assertEqual(
            calls,
            [
                (
                    b"request",
                    ["point.arrow"],
                    Path("/models/ordinary"),
                    "ngspice",
                    {"A": "1"},
                    7,
                    self.batch / "ordinary" / "s1",
                )
            ],
        )
        self.assertFalse((self.batch / "ordinary" / "s1").exists())
        # What it raises is raised.
        again = self.directory / "again"
        again.mkdir()

        def failed(*args: object, **keywords: object) -> session_pb2.SessionResult:
            raise kernel.SimulationError("the session failed")

        with self.assertRaisesRegex(kernel.SimulationError, "the session failed"):
            kernel.execute(
                b"",
                cast(pdk_lib.Pdk, None),
                "ngspice",
                {},
                timeout=None,
                directory=again,
                solve=failed,
            )

    def test_a_session_without_its_protobuf_raises_as_solve_does(self) -> None:
        """A solve program that exits 0 but leaves no session's protobuf, or
        one that doesn't decode, fails the batch as `kernel.solve` fails,
        `FileNotFoundError` and `DecodeError`, before the next session."""
        for script, raised_as in (
            ("exit 0\n", FileNotFoundError),
            (
                'for arg in "$@"; do case $arg in --output=*) out=${arg#--output=};; '
                'esac; done\nmkdir -p "$(dirname "$out")"\n'
                "printf '\\377\\377' > \"$out\"\n",
                DecodeError,
            ),
        ):
            with self.subTest(raised_as=raised_as):
                broken = _simulator(
                    self.given.compile, _program(self.directory / "broken", script)
                )
                batch = Path(tempfile.mkdtemp(dir=self.directory))
                with (
                    mock.patch.object(kernel, "simulator", return_value=broken),
                    self.assertRaises(raised_as) as raised,
                ):
                    kernel.execute(
                        b"",
                        cast(pdk_lib.Pdk, None),
                        "ngspice",
                        {},
                        timeout=None,
                        directory=batch,
                    )
                if raised_as is FileNotFoundError:
                    self.assertEqual(
                        str(raised.exception),
                        "[Errno 2] No such file or directory: "
                        f"'{batch / 'ordinary' / 's1' / kernel.SESSION}'",
                    )


class _Stopped(Exception):
    """What the test's SIGTERM handler raises."""


def _stopped(number: int, frame: object) -> None:
    raise _Stopped(f"signal {number}")


class CancellationTest(unittest.TestCase):
    """A signal that the caller alone is sent as a program runs, not the
    program's process group, runs its Python handler within the driver's
    asks (`sim_driver::ASK_EVERY`, 50 ms); where the handler raises, the
    program is killed, with every process of its group, as the solve
    program's ngspice, and reaped, and the handler's exception raised at
    once, as `subprocess.run` raised it for the adapter in Python: SIGINT's
    `KeyboardInterrupt`, and a SIGTERM handler's own exception, each of a
    program that would run 30 s, and a child of its own as long. And a
    signal sent as a session that ends at once ran stops the batch before
    its next session."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.pid = self.directory / "pid"
        self.child = self.directory / "child"
        self.sleeper = _program(
            self.directory / "sleeper",
            f'sleep 30 &\necho "$!" > {self.child}\necho "$$" > {self.pid}\nwait\n',
        )
        for number, handler in (
            (signal.SIGINT, signal.default_int_handler),
            (signal.SIGTERM, _stopped),
        ):
            self.addCleanup(signal.signal, number, signal.signal(number, handler))

    def interrupted(self, number: int, run: object) -> BaseException:
        """What `run` raises, sent the signal `number` as its program runs."""
        assert callable(run)
        self.pid.unlink(missing_ok=True)

        def send() -> None:
            deadline = time.monotonic() + 30
            while not (self.pid.is_file() and self.pid.read_text().endswith("\n")):
                if time.monotonic() > deadline:
                    return
                time.sleep(0.01)
            os.kill(os.getpid(), number)

        sender = threading.Thread(target=send)
        started = time.monotonic()
        sender.start()
        try:
            run()
        except BaseException as error:  # noqa: BLE001
            raised = error
        else:
            self.fail("the program ran to its end")
        finally:
            sender.join()
        self.assertLess(time.monotonic() - started, 10)
        with self.assertRaises(ProcessLookupError):
            os.kill(int(self.pid.read_text()), 0)
        # The program's child, which its new parent reaps.
        child = int(self.child.read_text())
        deadline = time.monotonic() + 10
        while True:
            try:
                os.kill(child, 0)
            except ProcessLookupError:
                break
            self.assertLess(time.monotonic(), deadline, "the program's child lives on")
            time.sleep(0.01)
        return raised

    def test_a_signal_that_raises_stops_the_program_at_once(self) -> None:
        out = self.directory / "out"

        def solved() -> None:
            kernel.solve(
                b"request",
                [],
                self.directory,
                "ngspice",
                {},
                timeout=None,
                directory=out,
                program=self.sleeper,
            )

        def compiled() -> None:
            batch = Path(tempfile.mkdtemp(dir=self.directory))
            kernel.compile_batch(b"", _simulator(self.sleeper, self.sleeper), batch)

        def executed() -> None:
            given = _simulator(
                _program(self.directory / "compile", _COMPILES_ONE), self.sleeper
            )
            with mock.patch.object(kernel, "simulator", return_value=given):
                kernel.execute(
                    b"",
                    cast(pdk_lib.Pdk, None),
                    "ngspice",
                    {},
                    timeout=None,
                    directory=Path(tempfile.mkdtemp(dir=self.directory)),
                )

        for name, run in (
            ("solve", solved),
            ("compile", compiled),
            ("execute", executed),
        ):
            with self.subTest(run=name):
                self.assertIsInstance(
                    self.interrupted(signal.SIGINT, run), KeyboardInterrupt
                )
                raised = self.interrupted(signal.SIGTERM, run)
                self.assertIsInstance(raised, _Stopped)
                self.assertEqual(str(raised), f"signal {int(signal.SIGTERM)}")

    def test_a_signal_as_a_short_session_runs_stops_the_next(self) -> None:
        """A batch of 30 sessions, each of which ends at once, its first
        sending SIGTERM to the caller alone: the handler's exception is
        raised once the first has exited, and no other session runs, as the
        adapter in Python raised it as `subprocess.run` returned."""
        log = self.directory / "log"
        sent = self.directory / "sent"
        compiles = _program(
            self.directory / "compile",
            """for arg in "$@"; do case $arg in
--requests=ordinary=*) requests=${arg#--requests=ordinary=};;
--compiled=*) compiled=${arg#--compiled=};;
--plots=*) plots=${arg#--plots=};;
esac; done
mkdir -p "$requests" "$plots"
i=10
while [ $i -lt 40 ]; do printf 'request' > "$requests/s$i.binpb"; i=$((i+1)); done
touch "$compiled"
""",
        )
        solves = _program(
            self.directory / "solve",
            f"echo ran >> {log}\n"
            f"if [ ! -e {sent} ]; then touch {sent}; kill -TERM $PPID; fi\n" + _SOLVES,
        )
        given = _simulator(compiles, solves)
        batch = Path(tempfile.mkdtemp(dir=self.directory))
        with (
            mock.patch.object(kernel, "simulator", return_value=given),
            self.assertRaises(_Stopped),
        ):
            kernel.execute(
                b"",
                cast(pdk_lib.Pdk, None),
                "ngspice",
                {},
                timeout=None,
                directory=batch,
            )
        self.assertEqual(log.read_text(), "ran\n")
        self.assertEqual(
            [path.name for path in (batch / "ordinary").iterdir()], ["s10"]
        )


class InheritedTest(unittest.TestCase):
    """What a program inherits of its caller, as Python's `subprocess` gave
    it (`close_fds`, `restore_signals`): no descriptor but the standard
    streams, and SIGXFSZ, which Python ignores, at its default."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)

    def run_both(self, script: str) -> list[BaseException | None]:
        """What the compile program and the solve program of `script` raise,
        each, or None."""
        found: list[BaseException | None] = []
        # The solve program's protobuf, of a command line that names one.
        written = (
            'for arg in "$@"; do case $arg in --output=*) out=${arg#--output=};; '
            'esac; done\nif [ -n "$out" ]; then mkdir -p "$(dirname "$out")"; '
            'touch "$out"; fi\n'
        )
        program = _program(self.directory / "program", script + written)
        for solving in (False, True):
            try:
                if solving:
                    out = Path(tempfile.mkdtemp(dir=self.directory)) / "out"
                    kernel.solve(
                        b"request",
                        [],
                        self.directory,
                        "ngspice",
                        {},
                        timeout=None,
                        directory=out,
                        program=program,
                    )
                else:
                    batch = Path(tempfile.mkdtemp(dir=self.directory))
                    kernel.compile_batch(b"", _simulator(program, program), batch)
                found.append(None)
            except Exception as error:  # noqa: BLE001
                found.append(error)
        return found

    def test_an_inheritable_descriptor_isnt_the_programs(self) -> None:
        reading, writing = os.pipe()
        os.dup2(writing, 200, inheritable=True)
        self.addCleanup(os.close, reading)
        self.addCleanup(os.close, writing)
        self.addCleanup(os.close, 200)
        self.assertEqual(
            self.run_both(
                "if [ -e /proc/self/fd/200 ]; then echo 'held 200' >&2; exit 1; fi\n"
            ),
            [None, None],
        )

    def test_a_write_past_the_limit_is_stopped_by_sigxfsz(self) -> None:
        self.addCleanup(
            signal.signal, signal.SIGXFSZ, signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        )
        big = self.directory / "big"
        raised = self.run_both(
            f"ulimit -f 1\nexec 3>{big}\ni=0\n"
            "while [ $i -lt 100 ]; do printf '%01000d' 0 >&3 || exit 7; "
            "i=$((i+1)); done\n"
        )
        self.assertEqual(
            [(type(error), str(error)) for error in raised],
            [
                (OSError, "the compile program was stopped by SIGXFSZ"),
                (OSError, "the solve program was stopped by SIGXFSZ"),
            ],
        )


class TemporaryTest(unittest.TestCase):
    """`solve` writes a request's bytes in a directory of its own in
    Python's `tempfile.gettempdir()`, as the adapter in Python made it
    there: `tempfile.tempdir` where a caller sets it, and otherwise the first
    directory that `gettempdir` takes."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.seen = self.directory / "seen"
        self.program = _program(
            self.directory / "solve", f"printf '%s\\n' \"$@\" > {self.seen}\n" + _SOLVES
        )

    def request(self) -> str:
        """Where `solve` wrote its request's bytes."""
        out = Path(tempfile.mkdtemp(dir=self.directory)) / "out"
        kernel.solve(
            b"request",
            [],
            self.directory,
            "ngspice",
            {},
            timeout=None,
            directory=out,
            program=self.program,
        )
        (request,) = [
            line.removeprefix("--request=")
            for line in self.seen.read_text().splitlines()
            if line.startswith("--request=")
        ]
        self.assertFalse(Path(request).exists())
        return request

    def test_a_callers_tempdir_takes_it(self) -> None:
        own = self.directory / "own"
        own.mkdir()
        with mock.patch.object(tempfile, "tempdir", str(own)):
            request = self.request()
        self.assertTrue(request.startswith(f"{own}/ledare-solve-"), request)

    def test_past_a_tmpdir_that_isnt_there(self) -> None:
        with (
            mock.patch.object(tempfile, "tempdir", None),
            mock.patch.dict(
                os.environ,
                {"TMPDIR": str(self.directory / "missing"), "TEMP": "", "TMP": ""},
            ),
        ):
            request = self.request()
        self.assertTrue(request.startswith("/tmp/ledare-solve-"), request)


class ForkTest(unittest.TestCase):
    """A child forked of a process while another of its threads is in the
    driver drives the programs itself: the driver holds no lock and no
    global that the fork could leave held. Each child's alarm ends it where
    it would wait on one."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.started = self.directory / "started"
        self.release = self.directory / "release"
        self.given = _simulator(
            _program(self.directory / "compile", _COMPILES_ONE),
            _program(self.directory / "solve", _SOLVES),
        )

    def forked(self) -> int:
        """A child that compiles and solves a batch of the stand-ins and a
        session alone, through the driver; its exit status."""
        child = os.fork()
        if child == 0:
            code = 1
            try:
                signal.alarm(10)
                own = Path(tempfile.mkdtemp(dir=self.directory))
                compiled, sessions = kernel.compile_batch(b"", self.given, own)
                assert sessions == {"ordinary": [("s1", ["point.arrow"])]}, sessions
                kernel.solve(
                    compiled.request("ordinary", "s1"),
                    ["point.arrow"],
                    Path("/models"),
                    "ngspice",
                    {},
                    timeout=None,
                    directory=own / "solved",
                    program=self.given.solve,
                )
                with mock.patch.object(kernel, "simulator", return_value=self.given):
                    kernel.execute(
                        b"",
                        cast(pdk_lib.Pdk, None),
                        "ngspice",
                        {},
                        timeout=None,
                        directory=Path(tempfile.mkdtemp(dir=self.directory)),
                    )
                code = 0
            finally:
                os._exit(code)
        _, status = os.waitpid(child, 0)
        return os.waitstatus_to_exitcode(status)

    def wait_started(self) -> None:
        deadline = time.monotonic() + 30
        while not self.started.exists():
            self.assertLess(
                time.monotonic(), deadline, "the other thread never started"
            )
            time.sleep(0.01)

    def test_a_child_forked_as_a_thread_waits_on_a_program(self) -> None:
        """The other thread waits on a solve program, outside the GIL."""
        waits = _program(
            self.directory / "waits",
            f"touch {self.started}\n"
            f"while [ ! -e {self.release} ]; do sleep 0.01; done\n"
            "echo 'released' >&2\nexit 1\n",
        )
        raised: list[BaseException] = []

        def other() -> None:
            out = self.directory / "other"
            out.mkdir()
            try:
                kernel.solve(
                    b"request",
                    [],
                    self.directory,
                    "ngspice",
                    {},
                    timeout=None,
                    directory=out,
                    program=waits,
                )
            except kernel.SimulationError as error:
                raised.append(error)

        thread = threading.Thread(target=other)
        thread.start()
        try:
            self.wait_started()
            status = self.forked()
        finally:
            self.release.touch()
            thread.join()
        self.assertEqual(status, 0)
        self.assertEqual([str(error) for error in raised], ["released"])

    def test_a_child_forked_as_a_thread_is_in_a_given_solve(self) -> None:
        """The other thread is in the driver's call of its caller's `Solve`,
        holding the GIL as it runs Python, which waits on an event."""
        release = threading.Event()

        def solved(*args: object, **keywords: object) -> session_pb2.SessionResult:
            self.started.touch()
            release.wait(30)
            return session_pb2.SessionResult()

        def other() -> None:
            with mock.patch.object(kernel, "simulator", return_value=self.given):
                kernel.execute(
                    b"",
                    cast(pdk_lib.Pdk, None),
                    "ngspice",
                    {},
                    timeout=None,
                    directory=Path(tempfile.mkdtemp(dir=self.directory)),
                    solve=solved,
                )

        thread = threading.Thread(target=other)
        thread.start()
        try:
            self.wait_started()
            status = self.forked()
        finally:
            release.set()
            thread.join()
        self.assertEqual(status, 0)


class NgspiceTest(unittest.TestCase):
    def test_ngspice_is_found_in_the_runfiles_with_their_environment(self) -> None:
        """This test carries //third_party/ngspice: `ngspice` gives its
        launcher, a program, and the runfiles' environment, by which the
        launcher finds ngspice's own files."""
        path, environment = kernel.ngspice()
        self.assertTrue(path.endswith("third_party/ngspice/ngspice"), path)
        self.assertTrue(os.access(path, os.X_OK), path)
        self.assertTrue(
            {"RUNFILES_DIR", "RUNFILES_MANIFEST_FILE"} & environment.keys(),
            environment,
        )

    def test_ngspice_missing_from_the_runfiles_is_refused(self) -> None:
        missing = mock.Mock()
        missing.Rlocation.return_value = "/nowhere/ngspice"
        for files in (None, missing):
            with self.subTest(files=files):
                with mock.patch.object(kernel.runfiles, "Create", return_value=files):
                    with self.assertRaises(kernel.SimulationError) as raised:
                        kernel.ngspice()
                self.assertEqual(
                    str(raised.exception),
                    "ngspice is not in the runfiles; depend on //third_party/ngspice",
                )


if __name__ == "__main__":
    unittest.main()
