# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A regression test of analysis_status.patch: with LEDARE_STATUS set, ngspice
states on its error stream how each analysis that a command ran ended, how
each `resume` ended, each plot that an analysis made and each plot that
`write` wrote, by its name, and its file, in the order
that it ran them, and sends a command's own to the file that its messages go
to (`op >& <file>`); without it, it states none. Without the patch the test
fails, as no line states any."""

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
# plot; ngspice's own words of each analysis that didn't complete are on its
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
alterparam lost=0.5u
mc_source
tran 1n 1u
write ./1.raw all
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
    "ledare-status: plot tran1",
    "ledare-status: tran completed",
    "ledare-status: write tran1 ./0.raw",
    "ledare-status: plot tran2",
    "ledare-status: tran aborted",
    "ledare-status: write tran2 ./1.raw",
    "ledare-status: plot tran3",
    "ledare-status: tran interrupted",
    "ledare-status: resume interrupted",
    "ledare-status: resume completed",
    "ledare-status: write tran3 ./2.raw",
]


class AnalysisStatusTest(unittest.TestCase):
    def ran(self, status: bool) -> tuple[subprocess.CompletedProcess[str], str]:
        """ngspice's run of `_DECK`, with LEDARE_STATUS set or not, and what
        it wrote to the operating point's file."""
        files = runfiles.Create()
        assert files is not None
        ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
        assert ngspice is not None
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            (directory / "deck.cir").write_text(_DECK)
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
            captured = (directory / "captured.log").read_text()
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
            ["ledare-status: plot op3", "ledare-status: op completed"],
        )

    def test_without_ledare_status_ngspice_states_nothing(self) -> None:
        ran, captured = self.ran(False)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertNotIn("ledare-status", ran.stdout + ran.stderr + captured)


if __name__ == "__main__":
    unittest.main()
