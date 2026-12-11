# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's meter in a search's later stages (proposals/done/looks.md, step 15): the
StrongARM's decision threshold, a search of three stages, metered at M1's
drain. `gather` gives every simulation of every stage the meter, and each
stage's compile action binds it, so each stage's transients hold the
drain's current, which flows into the drain while the comparator decides."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class SearchedTest(unittest.TestCase):
    def test_every_stage_meters_the_drain(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        stages = sorted({int(p["stage"]) for p in plots})
        print(f"{len(plots)} plots in stages {stages}")
        self.assertEqual(stages, [0, 1, 2])
        for plot in plots:
            self.assertEqual(plot["outcome"], '"completed"', plot)
            table = DUMPS.plot(plot["file"].strip('"'))
            self.assertEqual(list(table), ["time", "v(clk)", "i(DUT/M1.d)"], plot)
            self.assertGreater(max(table["i(DUT/M1.d)"]), 1e-6, plot)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
