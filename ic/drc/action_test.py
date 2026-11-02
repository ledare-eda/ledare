"""The build action writes a usable report even when the fixture fails DRC."""

from __future__ import annotations

import sys
import unittest

from ic.drc import report_pb2
from ic.drc.resources import locate

REPORT = sys.argv.pop(1)


class ActionTest(unittest.TestCase):
    def test_report(self) -> None:
        report = report_pb2.Report.FromString(locate(REPORT).read_bytes())
        self.assertEqual((report.cell, report.pdk), ("metal", "sky130A"))
        by_id = {d.configuration.id: d for d in report.decks}
        self.assertGreater(by_id["magic_drc"].violations, 0)
        self.assertGreater(by_id["klayout_drc"].violations, 0)
        self.assertEqual(by_id["magic_antenna"].violations, 0)


if __name__ == "__main__":
    unittest.main()
