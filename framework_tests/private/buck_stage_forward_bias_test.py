# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the voltage check's holding of a block's statements of its
forward-biased junctions (`ForwardBiased`) on a real block's report: the
buck stage's on gf180mcuD, whose activity pulls lx below vss in each dead
time, forward-biasing MN's drain junction past its figure, which its
schematic states, and never lx above vdd past MP's. Judged as the voltage
test judges it, by the tests' program (`reading voltages`), the statement
is the block's; without it the check fails, suggesting the statement; and a
statement of MP's drain, which no condition of the bench bears out, is
stale."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.signoff.reading_tests import processes
from ledare.signoff.voltages import voltages_report_pb2

TARGET = "//blocks/buck_stage:buck_stage"

# The runfiles path of the block's report on gf180mcuD, the test's
# argument.
REPORT = ""


def _read() -> voltages_report_pb2.VoltagesReport:
    """The block's report, as its action wrote it."""
    files = runfiles.Create()
    located = files.Rlocation(REPORT) if files is not None else None
    assert located is not None, REPORT
    return voltages_report_pb2.VoltagesReport.FromString(Path(located).read_bytes())


def _judged(
    report: voltages_report_pb2.VoltagesReport,
) -> tuple[voltages_report_pb2.VoltagesReport, list[str], str]:
    """`report` judged by the voltage test, the block taking none of
    Ledare's estimates nor giving a figure of its own for its transients:
    the report as it writes it, held and marked; its problems, each a line,
    holding's and judging's; and what it prints."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        given = Path(directory) / "voltages_report.binpb"
        given.write_bytes(report.SerializeToString())
        outputs = Path(directory) / "outputs"
        outputs.mkdir()
        _, printed = processes.run(
            processes.READING,
            ["voltages", f"--report={given}", f"--block={TARGET}"],
            outputs,
        )
        written = text_format.Parse(
            (outputs / "voltages_report.txtpb").read_text(),
            voltages_report_pb2.VoltagesReport(),
        )
    _, _, failing = printed.partition("\nThe voltage check fails:\n")
    problems = [
        line.removeprefix("  ") for line in failing.split("\n\n")[0].splitlines()
    ]
    return written, problems, printed


# The voltage test's words of an overshoot of a MOSFET's voltage, by lx or by
# vss's wiring, which the block lists and these cases don't.
_OVERSHOOT = (
    r"which (lx|vss) puts there by overshoot, which known_violations doesn't list on "
)


def _junctions(test: unittest.TestCase, problems: list[str]) -> list[str]:
    """Of the voltage test's `problems`, those of a junction's forward bias,
    each other held to be one of the block's overshoots, so that a problem of
    holding the report, which the program prints with them, fails `test`."""
    for problem in problems:
        if "forward V_" not in problem:
            test.assertRegex(problem, _OVERSHOOT)
    return [p for p in problems if "forward V_" in p]


class ForwardBiasTest(unittest.TestCase):
    def test_the_stated_junction_is_the_block_s(self) -> None:
        report = _read()
        self.assertTrue(report.latchup_marked)
        self.assertEqual([s.item for s in report.forward_biased], ["MN: forward V_DB"])
        report, said, printed = _judged(report)
        problems = _junctions(self, said)
        findings = [
            f
            for f in [*report.terminals, *report.transients]
            if f.item == "MN: forward V_DB"
        ]
        self.assertTrue(any(f.stated for f in findings), findings)
        self.assertFalse(any(f.over for f in findings), findings)
        self.assertEqual(list(report.stale_forward_bias), [])
        self.assertEqual(problems, [], printed)

    def test_without_the_statement_the_check_fails(self) -> None:
        report = _read()
        del report.forward_biased[:]
        _, said, printed = _judged(report)
        (problem,) = _junctions(self, said)
        self.assertTrue(
            problem.startswith(
                "MN: forward V_DB is forward-biased past its figure, which is the "
                "PDK package's rough estimate (estimated_forward_bias); "
                "GF180MCU's 14.3 asks a block to state such a junction "
                "(ForwardBiased)"
            ),
            problem,
        )
        # What the target would list, after its problems.
        listed = printed.partition("\nThe voltage check fails:\n")[2].partition("\n\n")[
            2
        ]
        self.assertIn('forward_biased(term("MN.d"), why = "<why>")', listed)
        self.assertNotIn("NMOS forward bias", listed)

    def test_a_statement_of_mp_s_drain_is_stale(self) -> None:
        report = _read()
        report.forward_biased.add(item="MP: forward V_DB", why="a test's")
        report, said, printed = _judged(report)
        (problem,) = _junctions(self, said)
        self.assertEqual(
            [s.item for s in report.stale_forward_bias], ["MP: forward V_DB"]
        )
        self.assertTrue(
            problem.startswith(
                "MP: forward V_DB is stated forward-biased (a test's), but no "
                "condition of the bench forward-biases it past its figure"
            ),
            problem,
        )


if __name__ == "__main__":
    REPORT = sys.argv.pop(1)
    unittest.main()
