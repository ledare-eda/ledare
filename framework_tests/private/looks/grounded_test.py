# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables of the buffer's activity (proposals/done/looks.md, step 7),
read at its inverters' pins (proposals/done/names_and_terminals.md, step 5): a
child's pin on a net inside the block, the first inverter's output and the
second's input, reads that net, `mid`, to the bit, and a child's pin on the
testbench's ground, the first inverter's `vss`, reads 0 V, where the check
refuses the block's own ground port's path, `DUT/vss`."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class GroundedTest(unittest.TestCase):
    def test_a_childs_pin_reads_its_net_and_one_on_the_ground_0_v(self) -> None:
        plots = [
            p for p in DUMPS.table("plots.arrow").records() if p["query"] == '"pins"'
        ]
        (row,) = plots
        plot = DUMPS.plot(row["file"].strip('"'))
        self.assertEqual(
            list(plot),
            ["time", "v(DUT/mid)", "v(DUT/X1.y)", "v(DUT/X2.a)", "v(DUT/X1.vss)"],
        )
        # mid swings, so that reading it to the bit says something.
        self.assertGreater(max(plot["v(DUT/mid)"]) - min(plot["v(DUT/mid)"]), 1.0)
        self.assertEqual(plot["v(DUT/X1.y)"], plot["v(DUT/mid)"])
        self.assertEqual(plot["v(DUT/X2.a)"], plot["v(DUT/mid)"])
        self.assertEqual(set(plot["v(DUT/X1.vss)"]), {0.0})


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
