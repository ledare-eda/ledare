"""The action deadline applies to a tool and the subprocesses it starts."""

from __future__ import annotations

import subprocess
import sys
import unittest

from tools.python import timeout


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
                timeout.__file__,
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
        )
        self.assertEqual(result.returncode, 124)
        self.assertIn("started", result.stdout)
        self.assertIn("exceeded", result.stderr)

    def test_invalid_deadlines_are_rejected(self) -> None:
        for seconds in (0, -1, float("inf"), float("nan")):
            with self.subTest(seconds=seconds), self.assertRaises(ValueError):
                timeout.run([sys.executable, "-c", "pass"], seconds)


if __name__ == "__main__":
    unittest.main()
