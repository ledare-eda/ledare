# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the sign-off test's verdict (the answers program's
`signoff`) on the tap distance's findings: the report that the sign-off
program wrote of an inverter on sky130A held to 0.5 um, where both its
devices fall short (tap_distance_fixtures.py, `at_500`). The check's own
tests are Rust's, on the fixtures (tap_distance_fixtures_test.rs), and the
program's reports of them are the golden test's."""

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

REPORT = own_path("ledare/signoff/tap_distance/fixtures/at_500_sky130A.report.binpb")


def _report() -> report_pb2.SignoffReport:
    files = runfiles.Create()
    located = files.Rlocation(REPORT) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{REPORT} is not in the runfiles")
    return report_pb2.SignoffReport.FromString(Path(located).read_bytes())


class SignoffTestTest(unittest.TestCase):
    """The sign-off test of the report of the inverter on sky130A held to
    0.5 um, where both devices fall short: it passes exactly where the
    target lists both within their `at_most`."""

    def setUp(self) -> None:
        found = _report()
        self.ratios = {f.item: f.ratio for f in found.findings}
        self.tap_distances = {
            f.item: f.ratio for f in found.findings if f.hazard == "tap_distance"
        }
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = self.directory / "signoff_report.binpb"
        self.report.write_bytes(found.SerializeToString())
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()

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
                    f"--config={signoff_lib.tool_config_path(pdk_testing.load('sky130A'))}",
                    *listed,
                ],
                self.outputs,
            )
        return code, " ".join(printed.split())

    def _entry(self, item: str, more: float = 0.01) -> str:
        return f"tap_distance|{item}|{self.ratios[item] + more:.3f}|a test's"

    def test_both_devices_fall_short(self) -> None:
        """The fixture is what the verdicts below read: the findings are both
        devices' tap distances, each beyond 0.5 um."""
        self.assertEqual(sorted(self.tap_distances), ["MN", "MP"])
        self.assertTrue(all(ratio > 1 for ratio in self.tap_distances.values()))

    def test_it_passes_when_each_is_listed_within_its_at_most(self) -> None:
        code, printed = self._test(self._entry("MN"), self._entry("MP"))
        self.assertEqual(code, 0, printed)
        self.assertIn("known, at most", printed)
        self.assertIn("well_bias: none falls short", printed)
        self.assertIn("well_bias: against the PDK package's rough estimate", printed)
        self.assertTrue((self.outputs / "signoff_report.txtpb").exists())

    def test_an_unlisted_shortfall_fails(self) -> None:
        code, printed = self._test(self._entry("MN"))
        self.assertEqual(code, 1, printed)
        self.assertIn("tap_distance: MP: ", printed)
        self.assertIn("which known_violations doesn't list on sky130A", printed)

    def test_one_beyond_its_at_most_fails(self) -> None:
        code, printed = self._test(self._entry("MN", -0.01), self._entry("MP"))
        self.assertEqual(code, 1, printed)
        self.assertIn("that known_violations accepts on sky130A", printed)

    def test_an_entry_that_falls_short_of_nothing_fails(self) -> None:
        code, printed = self._test(
            self._entry("MN"), self._entry("MP"), "tap_distance|M9|1.5|misspelt"
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists tap_distance's M9 on sky130A, which doesn't "
            "fall short",
            printed,
        )


if __name__ == "__main__":
    unittest.main()
