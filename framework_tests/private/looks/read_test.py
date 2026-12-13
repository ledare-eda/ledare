# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's `v` of a device's terminal in a query that simulates, before layout
and after (proposals/done/names_and_terminals.md, step 5, "In a look"): the
resistor preamplifier's `recovery` measure, which probes its tail, read at its
tail source's drain, M0's, on the tail, and at its gate, on ibias, the drain
metered too, so that its meter carries up the nodes that its reading reads.
Before layout each is the net that it is on, to the bit; after layout each is
the mean of M0's fingers' nodes, the drain's apart from the tail's named node by
what the tail's current drops along its wiring, within the tolerance that the
test states. The type's figures are what they are without the readings, which
change no circuit."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")
EXTRACTED = False

CALL = '"read/0/recovery/0"'

# How far a terminal's reading may be from its net's named node after layout:
# 10 mV, where the mean of the tail source's 16 fingers' drains was at most
# 3.8 mV from the tail's named node over the transient, the drop of the
# tail's current along its wiring, and of their gates 2.8 mV from ibias's
# (2026-12-12).
TOLERANCE = 10e-3


class ReadTest(unittest.TestCase):
    def plot(self) -> dict[str, list[float]]:
        plots = {p["call"]: p for p in DUMPS.table("plots.arrow").records()}
        return DUMPS.plot(plots[CALL]["file"].strip('"'))

    def test_a_terminal_reads_the_net_that_it_is_on(self) -> None:
        plot = self.plot()
        self.assertEqual(
            list(plot),
            [
                "time",
                "v(DUT/tail)",
                "v(DUT/M0.d)",
                "v(ibias)",
                "v(DUT/M0.g)",
                "i(DUT/M0.d)",
            ],
        )
        offs = {}
        for terminal, net in (
            ("v(DUT/M0.d)", "v(DUT/tail)"),
            ("v(DUT/M0.g)", "v(ibias)"),
        ):
            read, named = plot[terminal], plot[net]
            offs[terminal] = max(abs(a - b) for a, b in zip(read, named, strict=True))
            print(f"{terminal} within {offs[terminal]:.3e} V of {net}")
            if not EXTRACTED:
                self.assertEqual(read, named, terminal)
        if EXTRACTED:
            for terminal, off in offs.items():
                self.assertLess(off, TOLERANCE, terminal)
            # The drain is its fingers' mean, apart from the tail's named
            # node by what the tail's current drops along its wiring.
            self.assertGreater(offs["v(DUT/M0.d)"], 0.0)

    def test_the_metered_drain_draws_from_the_tail(self) -> None:
        # The meter of the drain that the look reads too, of one block,
        # extracted after layout: the reading's nodes, which the meter
        # carries up, are read as the testbench's nets that they are.
        drain = self.plot()["i(DUT/M0.d)"]
        print(f"i(DUT/M0.d) from {min(drain):.4e} A to {max(drain):.4e} A")
        self.assertGreater(min(drain), 0.0)

    def test_the_figures_are_the_types(self) -> None:
        figures = [
            f for f in DUMPS.table("figures.arrow").records() if f["call"] == CALL
        ]
        self.assertTrue(figures)
        tail = self.plot()["v(DUT/tail)"]
        least = [
            float(f["value"])
            for f in figures
            if "least" in f["field"] and "tail" in f["field"]
        ]
        self.assertEqual(least, [min(tail)])


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path, and
    # whether the look reads the extracted netlist.
    DUMPS = Dumps(*sys.argv[1:4])
    EXTRACTED = sys.argv[4] == "extracted"
    del sys.argv[1:]
    unittest.main()
