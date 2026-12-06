# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off test's verdict (the answers program's
`signoff`) on the tap contacts' findings: the report that the sign-off
program wrote of the inverter of Ledare's layout tests on gf180mcuD, held
to 99 % of its channels' area, where both its regions fall short
(tap_contacts_fixtures.py, `lu7`). The check's own tests are Rust's, on
the fixtures (tap_contacts_fixtures_test.rs), and the program's reports of
them are the golden test's."""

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

REPORT = own_path("ledare/signoff/tap_contacts/fixtures/lu7_gf180mcuD.report.binpb")


def _report() -> report_pb2.SignoffReport:
    files = runfiles.Create()
    located = files.Rlocation(REPORT) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{REPORT} is not in the runfiles")
    return report_pb2.SignoffReport.FromString(Path(located).read_bytes())


class SignoffTestTest(unittest.TestCase):
    """The sign-off test of the inverter's report held to 99 % of its
    channels' area, where both regions fall short: it passes exactly where
    the target lists both within their `at_most`, the worst ratio of the
    figure to the value that it accepts."""

    def setUp(self) -> None:
        found = _report()
        self.ratios = {
            f.item: f.ratio for f in found.findings if f.hazard == "tap_contacts"
        }
        self.stated_cuts = [
            f"redundant_cuts|{s.item}|{s.cuts}|{s.why}" for s in found.stated
        ]
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = self.directory / "signoff_report.binpb"
        self.report.write_bytes(found.SerializeToString())
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()

    def _test(self, *known: str) -> tuple[int, str]:
        by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
        for entry in (*self.stated_cuts, *known):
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

    def _entry(self, item: str, more: float = 0.01) -> str:
        return f"tap_contacts|{item}|{self.ratios[item] + more:.3f}|a test's"

    def test_both_regions_fall_short(self) -> None:
        """The fixture is what the verdicts below read: both regions fall
        short of 99 %."""
        self.assertEqual(sorted(self.ratios), ["n-well of MP", "substrate"])
        self.assertTrue(all(ratio > 1 for ratio in self.ratios.values()))

    def test_it_passes_when_each_is_listed_within_its_at_most(self) -> None:
        code, printed = self._test(*(self._entry(item) for item in self.ratios))
        self.assertEqual(code, 0, printed)
        self.assertIn("of at least 99 %, the figure", printed)
        self.assertIn("(GF180MCU design manual, 14.3.1 (LU.7), a guideline)", printed)

    def test_an_unlisted_shortfall_fails(self) -> None:
        code, printed = self._test(self._entry("substrate"))
        self.assertEqual(code, 1, printed)
        self.assertIn("tap_contacts: n-well of MP: ", printed)
        self.assertIn("which guideline_declines doesn't list on gf180mcuD", printed)

    def test_one_beyond_its_at_most_fails(self) -> None:
        code, printed = self._test(
            self._entry("substrate", -0.01), self._entry("n-well of MP")
        )
        self.assertEqual(code, 1, printed)
        self.assertIn("that guideline_declines accepts on gf180mcuD", printed)


if __name__ == "__main__":
    unittest.main()
