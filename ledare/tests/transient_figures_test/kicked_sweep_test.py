# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The transistor's sweep without layout (`ledare_sweep`'s `layout = False`,
`:kicked_circuit`), whose circuit-only sign-off simulates the pool of its
activity for the voltage check: its table counts `volts` as the block's
voltage test holds them, its gate's quantities within the block's own
figure for its core devices' transients, so that it reads "ok", where
without the figure the node that kicks them, `g`, would be one shortfall
(decided by the user on commit ca077a802), as the tests' program counts it;
and the record keeps the check's own report, its items over their figures
as the check measured them.

Usage: kicked_sweep_test.py <the rlocation of the tests' program>
    <the rlocations of kicked_circuit_all>...
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff.reading_tests import shortfalls_pb2
from ledare.tests import sweep_record

READING = ""
ARGUMENTS: list[str] = []


def _shortfalls(check: str, report: bytes) -> list[str]:
    """The shortfalls of `report`, `check`'s, as the tests' program counts
    them, with none of the block's figures."""
    files = runfiles.Create()
    program = files.Rlocation(READING) if files is not None else None
    assert program is not None, READING
    with tempfile.TemporaryDirectory() as directory:
        here = Path(directory)
        (here / "report.binpb").write_bytes(report)
        subprocess.run(
            [
                program,
                "counts",
                f"--check={check}",
                "--report=report.binpb",
                "--out=shortfalls.binpb",
            ],
            check=True,
            cwd=here,
        )
        return list(
            shortfalls_pb2.Shortfalls.FromString(
                (here / "shortfalls.binpb").read_bytes()
            ).keys
        )


class KickedSweepTest(unittest.TestCase):
    def test_volts_counts_as_the_voltage_test_holds_them(self) -> None:
        table = sweep_record.table(ARGUMENTS)
        lines = table.splitlines()
        (header,) = [line for line in lines if line.startswith("variant ")]
        (base,) = [line for line in lines if line.startswith("base ")]
        column = header.split().index("volts")
        self.assertEqual(base.split()[column], "ok", table)
        # The record keeps the report that the check measured, its gate's
        # items over 1.95 V, which no figure held: one shortfall, `g`.
        (variant,) = sweep_record.record(ARGUMENTS).variants
        self.assertEqual(variant.error, "")
        self.assertEqual(
            sorted(f.item for f in variant.voltages.transients if f.over),
            ["M1: V_GB", "M1: V_GD", "M1: V_GS"],
        )
        self.assertEqual(
            _shortfalls("voltages", variant.voltages.SerializeToString()),
            ["g: overshoot"],
        )


if __name__ == "__main__":
    READING, *ARGUMENTS = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
