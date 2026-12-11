# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The guide's `fine_scan` (docs/looks.md; proposals/done/looks.md, step 10): the
StrongARM's decision threshold at ss, 125 degC and a common mode of 0.8 of
the supply, its plots chosen by `named = ["fine scan"]`, read without
PyArrow. The one call keeps its row and its figures, and of the search's
four scans in three stages, the fine scan alone, its second stage, is
exported, with the name that the type gave it."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class FineScanTablesTest(unittest.TestCase):
    def test_the_call_keeps_its_row_and_its_figures(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            [
                (
                    c["call"],
                    c["corner"],
                    c["temperature"],
                    c["common_mode"],
                    c["status"],
                )
                for c in calls
            ],
            [
                (
                    '"systematic_offset/17/bracket/0"',
                    '"ss"',
                    "125.0",
                    "0.8",
                    '"measured"',
                )
            ],
        )
        fields = {f["field"] for f in DUMPS.table("figures.arrow").records()}
        self.assertTrue(
            {'"lower"', '"upper"', '"half_width"'} <= fields, sorted(fields)
        )

    def test_the_fine_scan_alone_is_exported_by_its_name(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        self.assertEqual(
            [
                (p["stage"], p["simulation"], p["name"], p["role"], p["file"])
                for p in plots
            ],
            [("1", "0", '"fine scan"', '"tran"', '"plots/0.arrow"')],
        )
        plot = DUMPS.plot("plots/0.arrow")
        self.assertEqual(
            list(plot), ["time", "v(clk)", "v(inp)", "v(inn)", "v(outp)", "v(outn)"]
        )
        self.assertEqual(len(plot["time"]), int(plots[0]["rows"]))
        # The scan's transient, a warm-up cycle and the scan's cycles of a
        # 5 ns clock, 310 ns.
        self.assertAlmostEqual(plot["time"][-1], 310e-9, delta=1e-15)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
