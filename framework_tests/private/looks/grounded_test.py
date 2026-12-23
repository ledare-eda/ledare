# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables of the buffer's activity (proposals/done/looks.md, step 7),
read at its inverters' ports (proposals/done/names_and_terminals.md, step 5). The
electromigration pool simulates the extraction, so a child's port on a net inside
the block, the first inverter's output and the second's input, reads the wire
where its cell joins it, near the net's own node, `mid`, and not on it; and a
child's port on the ground, the first inverter's `vss`, reads what the ground's
wire drops, where the check refuses the block's own ground port's path,
`DUT/vss`."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class GroundedTest(unittest.TestCase):
    def test_a_childs_port_reads_its_nets_wire_where_it_joins_it(self) -> None:
        plots = [
            p for p in DUMPS.table("plots.arrow").records() if p["query"] == '"pins"'
        ]
        (row,) = plots
        plot = DUMPS.plot(row["file"].strip('"'))
        self.assertEqual(
            list(plot),
            ["time", "v(DUT/mid)", "v(DUT/X1.y)", "v(DUT/X2.a)", "v(DUT/X1.vss)"],
        )
        mid = plot["v(DUT/mid)"]
        swing = max(mid) - min(mid)
        self.assertGreater(swing, 1.0)
        for port in ("v(DUT/X1.y)", "v(DUT/X2.a)"):
            apart = max(abs(at - net) for at, net in zip(plot[port], mid))
            self.assertGreater(apart, 0.0, port)
            self.assertLess(apart, 0.1 * swing, port)
        lifted = max(abs(volts) for volts in plot["v(DUT/X1.vss)"])
        self.assertGreater(lifted, 0.0)
        self.assertLess(lifted, 0.1 * swing)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
