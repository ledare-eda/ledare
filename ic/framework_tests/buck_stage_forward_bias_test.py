"""Tests the voltage check's holding of a block's statements of its
forward-biased junctions (`ForwardBiased`) on a real block's report: the
buck stage's on gf180mcuD, whose activity pulls lx below vss in each dead
time, forward-biasing MN's drain junction past its figure, which its
schematic states, and never lx above vdd past MP's. Held as the voltage
test holds it, the statement is the block's; without it the check fails,
suggesting the statement; and a statement of MP's drain, which no
condition of the bench bears out, is stale."""

from __future__ import annotations

import sys
import unittest

from ic.ledare import listing
from ic.ledare.signoff.report_files import read_report
from ic.ledare.signoff.voltages import voltages_reading, voltages_report_pb2

TARGET = "//ic/blocks/buck_stage:buck_stage"

# The runfiles path of the block's report on gf180mcuD, the test's
# argument.
REPORT = ""

# The block takes none of Ledare's estimates otherwise, nor gives a figure
# of its own for its transients.
_NOTHING_TAKEN = listing.Taken({}, {}, {})


def _read() -> voltages_report_pb2.VoltagesReport:
    """The block's report, as its action wrote it."""
    return read_report(voltages_report_pb2.VoltagesReport, REPORT)


def _hold(report: voltages_report_pb2.VoltagesReport) -> list[str]:
    """Holds `report` to what the target takes of the estimates, its own
    figures and its statements, as the voltage test holds it before it
    judges: what is wrong with what it takes."""
    problems = voltages_reading.as_taken(report, _NOTHING_TAKEN)
    problems += voltages_reading.own_figures(report, {}, _NOTHING_TAKEN)
    return problems


def _junctions(problems: list[str]) -> list[str]:
    """Of `problems`, those of a junction's forward bias: the block's
    listed excursions of lx, MP's voltages across it, are no concern
    here."""
    return [p for p in problems if "forward V_" in p]


class ForwardBiasTest(unittest.TestCase):
    def test_the_stated_junction_is_the_block_s(self) -> None:
        report = _read()
        self.assertTrue(report.latchup_marked)
        self.assertEqual([s.item for s in report.forward_biased], ["MN: forward V_DB"])
        self.assertEqual(_hold(report), [])
        findings = [
            f
            for f in [*report.terminals, *report.transients]
            if f.item == "MN: forward V_DB"
        ]
        self.assertTrue(any(f.stated for f in findings), findings)
        self.assertFalse(any(f.over for f in findings), findings)
        self.assertEqual(list(report.stale_forward_bias), [])
        self.assertEqual(_junctions(voltages_reading.judge(report, TARGET, "", {})), [])

    def test_without_the_statement_the_check_fails(self) -> None:
        report = _read()
        del report.forward_biased[:]
        self.assertEqual(_hold(report), [])
        (problem,) = _junctions(voltages_reading.judge(report, TARGET, "", {}))
        self.assertTrue(
            problem.startswith(
                "MN: forward V_DB is forward-biased past its figure, which "
                "GF180MCU's 14.3 asks a block to state (ForwardBiased)"
            ),
            problem,
        )
        listed = voltages_reading.to_list(report, {}, _NOTHING_TAKEN)
        self.assertIn('ForwardBiased("MN", "d", "<why>")', listed)
        self.assertNotIn("NMOS forward bias", listed)

    def test_a_statement_of_mp_s_drain_is_stale(self) -> None:
        report = _read()
        report.forward_biased.add(item="MP: forward V_DB", why="a test's")
        self.assertEqual(_hold(report), [])
        self.assertEqual(
            [s.item for s in report.stale_forward_bias], ["MP: forward V_DB"]
        )
        (problem,) = _junctions(voltages_reading.judge(report, TARGET, "", {}))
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
