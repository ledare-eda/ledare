# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""format_check.py's verdict: the last line of its output, after the
checks' own, says whether the checks passed, and it exits with their
status, as a shell gives it; and an interrupt of the wrapper alone reaches
the checks, which end before the verdict."""

import os
import signal
import subprocess
import sys
import tempfile
import unittest

from tools.format import format_check


def _exiting(status: int) -> list[str]:
    """A command that prints a line, as a check does, and exits with
    `status`."""
    return [sys.executable, "-c", f"print('checked'); raise SystemExit({status})"]


class FormatCheckTest(unittest.TestCase):
    def _run(self, status: int) -> tuple[int, list[str]]:
        """The status and the lines of the output, the command's and the
        verdict, of checks that exit with `status`: standard output's file
        descriptor, which the command shares, held in a file."""
        return self._run_command(_exiting(status))

    def test_checks_that_pass(self) -> None:
        status, lines = self._run(0)
        self.assertEqual(status, 0)
        self.assertEqual(
            lines,
            [
                "checked",
                "format.check: PASSED. No file needs `bazel run //:format`.",
            ],
        )

    def test_checks_that_fail(self) -> None:
        status, lines = self._run(1)
        self.assertEqual(status, 1)
        self.assertEqual(
            lines,
            [
                "checked",
                "format.check: FAILED (exit status 1). The output above says "
                "what failed; `bazel run //:format` fixes what it can.",
            ],
        )

    def test_another_status(self) -> None:
        """Any status but 0 and an interruption's is a failure, and is the
        wrapper's own."""
        status, lines = self._run(3)
        self.assertEqual(status, 3)
        self.assertTrue(lines[-1].startswith("format.check: FAILED (exit status 3)."))

    def test_an_interrupted_check(self) -> None:
        status, lines = self._run(format_check.INTERRUPTED)
        self.assertEqual(status, 130)
        self.assertEqual(
            lines[-1], "format.check: INTERRUPTED. It neither passed nor failed."
        )

    def test_a_check_that_a_signal_ended(self) -> None:
        """A check that a signal ended, which the wrapper didn't receive,
        failed, with a shell's status for it, 128 + 15 for SIGTERM, not
        `subprocess`'s -15."""
        status, lines = self._run_command(
            [
                sys.executable,
                "-c",
                "import os, signal; print('checked', flush=True); "
                "os.kill(os.getpid(), signal.SIGTERM)",
            ]
        )
        self.assertEqual(status, 143)
        self.assertEqual(lines[0], "checked")
        self.assertTrue(lines[-1].startswith("format.check: FAILED (exit status 143)."))

    def test_an_interrupt_of_the_wrapper_alone_reaches_the_check(self) -> None:
        """An interrupt of the wrapper's process alone, as a `kill` of its PID
        sends it, reaches the check, which the wrapper runs as the multirun:
        the check cleans up rather than printing "late", and the verdict, the
        interrupt's, comes after its cleaning up."""
        status, lines = self._interrupted(_CHECK_THAT_CLEANS_UP)
        self.assertEqual(status, 130)
        self.assertEqual(
            lines,
            [
                "cleaned up",
                "format.check: INTERRUPTED (SIGINT). It neither passed nor failed.",
            ],
        )

    def test_a_check_that_exits_0_on_an_interrupt(self) -> None:
        """A check that an interrupt ends with status 0, as one that handles
        it may, neither passed nor failed: the verdict and the status are
        the interrupt's."""
        status, lines = self._interrupted(_CHECK_THAT_EXITS_0_ON_AN_INTERRUPT)
        self.assertEqual(status, 130)
        self.assertEqual(
            lines,
            ["format.check: INTERRUPTED (SIGINT). It neither passed nor failed."],
        )

    def _interrupted(self, check: str) -> tuple[int, list[str]]:
        """The status, and the lines of the output after "ready", of the
        wrapper of the Python program `check`, which prints "ready" when it
        is, interrupted then at the wrapper's PID alone."""
        wrapper = subprocess.Popen(
            [
                sys.executable,
                "-c",
                "import os, sys; from tools.format import format_check; "
                "sys.exit(format_check.run(sys.argv[1:], os.environ))",
                sys.executable,
                "-c",
                check,
            ],
            env={**os.environ, "PYTHONPATH": os.pathsep.join(sys.path)},
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            start_new_session=True,
        )
        assert wrapper.stdout is not None
        self.assertEqual(wrapper.stdout.readline(), "ready\n")
        wrapper.send_signal(signal.SIGINT)
        rest, _ = wrapper.communicate(timeout=60)
        return wrapper.returncode, rest.splitlines()

    def _run_command(self, command: list[str]) -> tuple[int, list[str]]:
        """As `_run`, of `command`."""
        with tempfile.TemporaryFile(mode="w+") as output:
            sys.stdout.flush()
            saved = os.dup(1)
            os.dup2(output.fileno(), 1)
            try:
                found = format_check.run(command, os.environ)
            finally:
                sys.stdout.flush()
                os.dup2(saved, 1)
                os.close(saved)
            output.seek(0)
            return found, output.read().splitlines()


# A check that says it's ready once it handles an interrupt, and prints
# "late" after 20 s unless an interrupt reaches it, on which it cleans up
# for a second, says so, and exits as Ctrl-C's would.
_CHECK_THAT_CLEANS_UP = """
import signal, sys, time
def cleaned_up(number, frame):
    time.sleep(1)
    print("cleaned up", flush=True)
    sys.exit(130)
signal.signal(signal.SIGINT, cleaned_up)
print("ready", flush=True)
time.sleep(20)
print("late", flush=True)
"""

# A check that handles an interrupt by exiting with status 0.
_CHECK_THAT_EXITS_0_ON_AN_INTERRUPT = """
import signal, sys, time
signal.signal(signal.SIGINT, lambda number, frame: sys.exit(0))
print("ready", flush=True)
time.sleep(20)
"""


if __name__ == "__main__":
    unittest.main()
