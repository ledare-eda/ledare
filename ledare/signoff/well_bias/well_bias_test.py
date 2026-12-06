# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off test's verdict (the answers program's
`signoff`) on the well bias's findings: the reports that the sign-off
program wrote of the circuit alone of an inverter on gf180mcuD whose PMOS
is in a well of its own, on its source, and of one whose bodies are on its
supply and ground (well_bias_fixtures.py, `tied` and `inverter`), each the
check's part of it, its findings and its run. The check's own tests are
Rust's, on the fixtures (well_bias_fixtures_test.rs), and the program's
reports of them are the golden test's."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import exceptions_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import report_pb2
from ledare.signoff.reading_tests import processes

HAZARD = "well_bias"


def _report(fixture: str) -> report_pb2.SignoffReport:
    """The check's part of the report of the circuit of `fixture` on
    gf180mcuD: its findings and its run."""
    rlocation = own_path(
        f"ledare/signoff/well_bias/fixtures/{fixture}_gf180mcuD.circuit_report.binpb"
    )
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    whole = report_pb2.SignoffReport.FromString(Path(located).read_bytes())
    return report_pb2.SignoffReport(
        cell=whole.cell,
        pdk=whole.pdk,
        findings=[f for f in whole.findings if f.hazard == HAZARD],
        errors=[e for e in whole.errors if e.hazard == HAZARD],
        checked=[h for h in whole.checked if h == HAZARD],
    )


class SignoffTestTest(unittest.TestCase):
    """The sign-off test of a report with the well bias's findings: it
    passes exactly where the target lists each, without `at_most`, as the
    rule states no figure; and of one where the check ran and found
    nothing, which it says."""

    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = self.directory / "signoff_report.binpb"
        self._write("tied")
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()

    def _write(self, fixture: str) -> None:
        """Writes the well bias's part of `fixture`'s report."""
        self.report.write_bytes(_report(fixture).SerializeToString())

    def _test(self, *known: str) -> tuple[int, str]:
        by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
        for entry in known:
            check, item, at_most, why = entry.split("|", 3)
            message = by_check.setdefault(
                check, exceptions_pb2.CheckExceptions(check=check)
            )
            added = message.items.add(name=item, why=why)
            if at_most:
                added.at_most = float(at_most)
        listed: list[str] = []
        with tempfile.TemporaryDirectory(dir=self.directory) as listed_dir:
            for check, message in by_check.items():
                path = Path(listed_dir) / f"{check}.binpb"
                path.write_bytes(message.SerializeToString())
                listed.append(f"--listed={check}|{path}")
            code, printed = processes.run(
                processes.ANSWERS,
                [
                    "signoff",
                    f"--report={self.report}",
                    f"--config={signoff_lib.tool_config_path(pdk_testing.load('gf180mcuD'))}",
                    *listed,
                ],
                self.outputs,
            )
        return code, " ".join(printed.split())

    def test_the_tied_pmos_falls_short_and_ran(self) -> None:
        """The fixtures are what the verdicts below read: the tied
        inverter's PMOS falls short, and the check ran on both."""
        found = _report("tied")
        self.assertEqual([f.item for f in found.findings], ["MP"])
        self.assertEqual(list(found.checked), [HAZARD])
        self.assertEqual(list(_report("inverter").findings), [])
        self.assertEqual(list(_report("inverter").checked), [HAZARD])

    def test_it_passes_where_the_device_is_listed(self) -> None:
        code, printed = self._test("well_bias|MP||a test's")
        self.assertEqual(code, 0, printed)
        self.assertIn("well_bias: MP: breaks the rule; its body, an n-well", printed)
        self.assertIn("known: a test's", printed)
        self.assertIn(
            "(GF180MCU design manual, 14.3.1 (LU.9 and LU.10), a guideline)", printed
        )

    def test_an_unlisted_one_fails(self) -> None:
        code, printed = self._test()
        self.assertEqual(code, 1, printed)
        self.assertIn("which guideline_declines doesn't list on gf180mcuD", printed)

    def test_a_check_that_finds_nothing_says_so(self) -> None:
        self._write("inverter")
        code, printed = self._test()
        self.assertEqual(code, 0, printed)
        self.assertIn(
            "well_bias: none falls short (GF180MCU design manual, 14.3.1 (LU.9 "
            "and LU.10), a guideline)",
            printed,
        )

    def test_an_entry_that_breaks_nothing_fails(self) -> None:
        code, printed = self._test("well_bias|MP||a test's", "well_bias|MN||misread")
        self.assertEqual(code, 1, printed)
        self.assertIn("guideline_declines lists well_bias's MN on gf180mcuD", printed)


if __name__ == "__main__":
    unittest.main()
