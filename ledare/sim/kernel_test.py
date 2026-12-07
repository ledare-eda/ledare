# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`kernel.solve`, which runs the ngspice simulator's solve program
(ledare/toolbox/ngspice/solver, whose kernel_test holds its plots to
ngspice's raw plots and its failures to the Python kernel's words) for
in-process callers, of a stand-in for ngspice: what it gives the solve
program and ngspice, where it writes a session's files, and what it raises;
and `kernel.ngspice`, where those callers find ngspice. `kernel.execute`
runs a PDK's compile program before it, which the tests that simulate in
process run (combined_test.py, sessions_test.py)."""

from __future__ import annotations

import os
import struct
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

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


def _request() -> request_pb2.SessionRequest:
    """A request of an operating point's plot of `v(out)`, the net `out`,
    as the ngspice simulator's compile program writes one."""
    return request_pb2.SessionRequest(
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
        """Each program's exit status raises its class: 1 SimulationError,
        2 ValueError, 3 SimulationTimeout of the solve program alone, which
        alone defines it, 4 OSError; and a status that neither defines, the
        compile program's 3 among them, OSError, never SimulationError."""
        for status, deadline, raised_as in (
            (1, False, kernel.SimulationError),
            (1, True, kernel.SimulationError),
            (2, False, ValueError),
            (3, True, kernel.SimulationTimeout),
            (3, False, OSError),
            (4, True, OSError),
            (17, True, OSError),
            (17, False, OSError),
        ):
            with self.subTest(status=status, deadline=deadline):
                program = self.directory / f"exits_{status}"
                program.write_text(f"#!/bin/sh\necho 'said' >&2\nexit {status}\n")
                program.chmod(0o755)
                with self.assertRaises(raised_as) as raised:
                    kernel._ran([str(program)], "the program", deadline=deadline)
                if raised_as is OSError:
                    self.assertNotIsInstance(raised.exception, kernel.SimulationError)
                if status == 17 or (status == 3 and not deadline):
                    self.assertEqual(
                        str(raised.exception),
                        f"the program exited with status {status}, which it "
                        "doesn't define: said",
                    )
                else:
                    self.assertEqual(str(raised.exception), "said")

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
