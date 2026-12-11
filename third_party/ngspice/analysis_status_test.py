# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A regression test of analysis_status.patch: with LEDARE_STATUS set, ngspice
states on its error stream that each analysis and each `resume` started, how
each ended, an abort with the error by which its analysis failed, each
file that `write` wrote a plot to, and the end of an
analysis's output commands where a deck runs `ledare_end`, in the order
that it ran them, and sends a command's own to the file that its messages go
to (`op >& <file>`); without it, it states none, and `ledare_end` does
nothing. Without the patch the test fails, as no line states any, and
ngspice has no command `ledare_end`."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

# A transient that completes; one that aborts at 0.5 us, where the circuit
# loses its solution (a node's current law has no real root, so that the
# step falls too small); one that a breakpoint interrupts, which a `resume`
# interrupts again at once and then, with the breakpoint deleted, completes;
# and an operating point whose messages go to a file. Each `write` writes a
# plot, and the first two transients' output commands end with `ledare_end`;
# ngspice's own words of each analysis that didn't complete are on its
# error stream too, and a title and an `echo` print those of one that
# aborted.
_DECK = """tran simulation(s) aborted
.param lost=1
V1 a 0 1
R1 a b 1k
B1 b 0 I = (time > lost ? 1 : 0) * (1 + v(b) * v(b))
R2 b 0 1k
.control
set filetype=binary
optran 1 1 1 0 0 0
echo tran simulation(s) aborted
tran 1n 1u
write ./0.raw all
ledare_end
alterparam lost=0.5u
mc_source
tran 1n 1u
write ./1.raw all
ledare_end
alterparam lost=1
mc_source
stop when time > 0.5u
tran 1n 1u
resume
delete all
resume
write ./2.raw all
op >& ./captured.log
.endc
.end
"""

# What ngspice states of `_DECK`, in order, on its error stream.
_STATED = [
    "ledare-status: tran started",
    "ledare-status: tran completed",
    "ledare-status: write ./0.raw",
    "ledare-status: end",
    "ledare-status: tran started",
    # The error by which `doAnalyses` failed: E_TIMESTEP, 106.
    "ledare-status: tran aborted 106",
    "ledare-status: write ./1.raw",
    "ledare-status: end",
    "ledare-status: tran started",
    "ledare-status: tran interrupted",
    "ledare-status: resume started",
    "ledare-status: resume interrupted",
    "ledare-status: resume started",
    "ledare-status: resume completed",
    "ledare-status: write ./2.raw",
]


class AnalysisStatusTest(unittest.TestCase):
    def ran(
        self, status: bool, deck: str = ""
    ) -> tuple[subprocess.CompletedProcess[str], str]:
        """ngspice's run of `deck`, or `_DECK`, with LEDARE_STATUS set or
        not, and what it wrote to the operating point's file, where it wrote
        one."""
        files = runfiles.Create()
        assert files is not None
        ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
        assert ngspice is not None
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            (directory / "deck.cir").write_text(deck or _DECK)
            ran = subprocess.run(
                [ngspice, "-b", "deck.cir"],
                cwd=directory,
                env={
                    **files.EnvVars(),
                    "HOME": str(directory),
                    "PATH": "/usr/bin:/bin",
                    **({"LEDARE_STATUS": "1"} if status else {}),
                },
                capture_output=True,
                text=True,
                check=False,
            )
            log = directory / "captured.log"
            captured = log.read_text() if log.exists() else ""
        return ran, captured

    def test_ngspice_states_how_each_analysis_ended_where_asked(self) -> None:
        ran, captured = self.ran(True)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        stated = [
            line
            for line in ran.stderr.splitlines()
            if line.startswith("ledare-status:")
        ]
        self.assertEqual(stated, _STATED, ran.stderr)
        self.assertNotIn("ledare-status:", ran.stdout)
        # ngspice's own words, and the title's and the echo's, as before.
        self.assertIn("\ntran simulation(s) aborted\n", ran.stderr)
        self.assertIn("\ntran simulation interrupted\n", ran.stderr)
        self.assertIn("\ntran simulation(s) aborted\n", ran.stdout)
        self.assertEqual(
            [line for line in captured.splitlines() if line.startswith("ledare-")],
            ["ledare-status: op started", "ledare-status: op completed"],
        )

    def test_a_resume_of_nothing_is_stated_before_the_run_that_it_starts(
        self,
    ) -> None:
        """A `resume` with no interrupted analysis to go on with runs the
        circuit's analyses instead (`Note: run starting`): ngspice states the
        `resume`, then the run's outcome."""
        ran, _ = self.ran(
            True,
            "a divider\nV1 a 0 1\nR1 a 0 1k\n.tran 1n 1u\n"
            ".control\nset filetype=binary\nresume\n.endc\n.end\n",
        )
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertEqual(
            [line for line in ran.stderr.splitlines() if line.startswith("ledare-")],
            [
                "ledare-status: resume started",
                "ledare-status: resume not-started",
                "ledare-status: run started",
                "ledare-status: run completed",
            ],
            ran.stderr,
        )
        self.assertIn("Note: run starting", ran.stderr)

    def test_an_abort_states_the_error_by_which_its_analysis_failed(self) -> None:
        """An abort's statement gives the error by which `doAnalyses` failed:
        an operating point that ngspice doesn't find, of a node that a
        behavioural source holds at no DC solution, its iteration limit
        (E_ITERLIM, 103); one of a deck that saves a vector that the circuit
        hasn't, as no data is saved (E_NOTFOUND, 14)."""
        for label, circuit, saves, error in (
            (
                "an iteration limit",
                "V1 a 0 1\nR1 a 0 1k\n"
                "B1 bad 0 V = (v(a) > 0.4) ? ((v(bad) > 0) ? -1 : 1) : 0\n"
                "R2 bad 0 1k\n",
                "v(a) v(bad)",
                103,
            ),
            ("nothing saved", "V1 a 0 1\nR1 a 0 1k\n", "v(nonexistent)", 14),
        ):
            with self.subTest(case=label):
                ran, _ = self.ran(
                    True,
                    f"an abort\n{circuit}.control\nset filetype=binary\n"
                    f"optran 1 1 1 0 0 0\nsave {saves}\nop\nledare_end\n.endc\n.end\n",
                )
                self.assertEqual(
                    [
                        line
                        for line in ran.stderr.splitlines()
                        if line.startswith("ledare-status:")
                    ],
                    [
                        "ledare-status: op started",
                        f"ledare-status: op aborted {error}",
                        "ledare-status: end",
                    ],
                    ran.stderr,
                )

    def test_without_ledare_status_ngspice_states_nothing(self) -> None:
        ran, captured = self.ran(False)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertNotIn("ledare-status", ran.stdout + ran.stderr + captured)
        # `ledare_end` is a command, and does nothing.
        self.assertNotIn("ledare_end", ran.stdout + ran.stderr)


if __name__ == "__main__":
    unittest.main()
