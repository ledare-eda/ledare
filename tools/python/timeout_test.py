"""The action deadline applies to a tool and the subprocesses it starts."""

from __future__ import annotations

import contextlib
import io
import os
import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

from tools.python import phases, timeout


class TimeoutTest(unittest.TestCase):
    def test_exit_status_is_preserved(self) -> None:
        self.assertEqual(timeout.run([sys.executable, "-c", "pass"], 5), 0)
        self.assertEqual(
            timeout.run([sys.executable, "-c", "raise SystemExit(7)"], 5), 7
        )

    def test_signal_status_is_preserved(self) -> None:
        self.assertEqual(
            timeout.run(
                [
                    sys.executable,
                    "-c",
                    "import os,signal; os.kill(os.getpid(),signal.SIGTERM)",
                ],
                5,
            ),
            143,
        )

    def test_timeout_kills_the_tools_subprocesses_too(self) -> None:
        # The descendant inherits stdout. If it survived the timeout, it
        # would keep the capture pipe open and this outer deadline would
        # expire. The test completes in a fraction of a second.
        program = (
            "import subprocess,sys,time; "
            "subprocess.Popen([sys.executable,'-c','import time; time.sleep(30)']); "
            "print('started',flush=True); time.sleep(30)"
        )
        result = subprocess.run(
            [
                sys.executable,
                "-m",
                "tools.python.timeout",
                "--seconds=0.3",
                "--",
                sys.executable,
                "-c",
                program,
            ],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
            env={**os.environ, "PYTHONPATH": str(Path(phases.__file__).parents[2])},
        )
        self.assertEqual(result.returncode, 124)
        self.assertIn("started", result.stdout)
        self.assertIn("exceeded", result.stderr)

    def test_a_timeout_reports_the_phases_that_ran(self) -> None:
        # The tool marks its phases, one within another, and the deadline
        # stops it in the innermost.
        program = (
            "import time\n"
            "from tools.python import phases\n"
            "with phases.phase('building'):\n"
            "    pass\n"
            "with phases.phase('planning'):\n"
            "    with phases.phase('drawing'):\n"
            "        time.sleep(30)\n"
        )
        root = str(Path(phases.__file__).parents[2])
        stderr = io.StringIO()
        with (
            mock.patch.dict(os.environ, {"PYTHONPATH": root}),
            contextlib.redirect_stderr(stderr),
        ):
            code = timeout.run([sys.executable, "-c", program], 2)
        self.assertEqual(code, 124)
        self.assertRegex(
            stderr.getvalue(),
            r"^Action exceeded its 2 second timeout, in these phases:\n"
            r"  building: 0 s\n"
            r"  planning: \d s, still running\n"
            r"    drawing: \d s, still running\n$",
        )

    def test_the_report_nests_and_times_each_phase(self) -> None:
        lines = [
            "+100.000 a",
            "-101.400 a",
            "+102.000 b",
            "+103.000 c",
            "-110.000 c",
            "+111.000 c",
        ]
        self.assertEqual(
            phases.report(lines, 120.0),
            [
                "  a: 1 s",
                "  b: 18 s, still running",
                "    c: 7 s",
                "    c: 9 s, still running",
            ],
        )

    def test_without_a_file_a_phase_records_nothing(self) -> None:
        with mock.patch.dict(os.environ, clear=True), phases.phase("nothing"):
            pass

    def test_invalid_deadlines_are_rejected(self) -> None:
        for seconds in (0, -1, float("inf"), float("nan")):
            with self.subTest(seconds=seconds), self.assertRaises(ValueError):
                timeout.run([sys.executable, "-c", "pass"], seconds)


if __name__ == "__main__":
    unittest.main()
