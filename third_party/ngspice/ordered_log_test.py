# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A regression test of ordered_log.patch: what ngspice prints on its output
and its error streams, written to one pipe, is in the order that it printed
it, a line at a time, as the solver's kernel reads it. Without the patch it
fails: ngspice's output stream is buffered in blocks, so that each warning,
which it prints on its error stream at once, reaches the pipe before the
lines that it printed before it on its output, `first` and `write`'s
`binary raw file "./0_0.raw"`."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

# Lines on the output stream (`echo`, `write`'s) and on the error stream
# (`print`'s warning of a vector that isn't there), in turn.
_DECK = """* ordered_log
V1 a 0 1
R1 a 0 1k
.control
set filetype=binary
echo first
print v(nosuch)
echo second
op
write ./0_0.raw all
print v(another)
echo third
.endc
.end
"""

# The lines of `_DECK`'s that the test finds, in the order that ngspice
# printed them.
_PRINTED = [
    "first",
    "Warning from checkvalid: vector nosuch is not available or has zero length.",
    "second",
    'binary raw file "./0_0.raw"',
    "Warning from checkvalid: vector another is not available or has zero length.",
    "third",
]


class OrderedLogTest(unittest.TestCase):
    def test_both_streams_on_one_pipe_are_in_the_order_printed(self) -> None:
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
                },
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                check=False,
            )
        self.assertEqual(ran.returncode, 0, ran.stdout)
        found = [line for line in ran.stdout.splitlines() if line in _PRINTED]
        self.assertEqual(found, _PRINTED, ran.stdout)


if __name__ == "__main__":
    unittest.main()
