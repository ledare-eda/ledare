# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A meter that carries a probed node up to the testbench keeps the probe's
name (proposals/done/looks.md, step 15): the resistor preamplifier's `recovery`
measure probes its tail, `DUT/tail`, on which its tail source's drain, M0's,
sits, so that a look's meter of `i(term("DUT/M0.d"))` carries the tail up. Its
type reads the tail by the probe's name, of the node in the testbench: its
least and greatest voltage of the tail are those of the look's column of
it, and every figure of the metered call is the unmetered call's within the
tolerance that its unit states, as a meter changes the circuit's matrix and
its transient solves on SPARSE. The tail source's drain draws its current
from the tail."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")

METERED = '"metered/0/recovery/0"'
PLAIN = '"plain/0/recovery/0"'

# How far a metered figure may be from the unmetered one, by its unit: a
# tenth of a millivolt, where the meter moved the tail's by under 2e-14 V and
# ref's greatest, the most, by 1.1 uV (2026-12-11).
TOLERANCES = {'"V"': 1e-4}


class RecoveryTest(unittest.TestCase):
    def figures(self) -> dict[str, dict[str, tuple[float, str]]]:
        found: dict[str, dict[str, tuple[float, str]]] = {}
        for figure in DUMPS.table("figures.arrow").records():
            found.setdefault(figure["call"], {})[figure["field"]] = (
                float(figure["value"]),
                figure["unit"],
            )
        return found

    def plot(self, call: str) -> dict[str, list[float]]:
        plots = {p["call"]: p for p in DUMPS.table("plots.arrow").records()}
        return DUMPS.plot(plots[call]["file"].strip('"'))

    def test_the_metered_figures_are_the_unmetered_within_their_tolerances(
        self,
    ) -> None:
        figures = self.figures()
        self.assertEqual(sorted(figures[METERED]), sorted(figures[PLAIN]))
        for field, (value, unit) in sorted(figures[METERED].items()):
            plain, plain_unit = figures[PLAIN][field]
            self.assertEqual(unit, plain_unit, field)
            print(
                f"{field}: metered {value!r} {unit}, unmetered {plain!r}, {value - plain:+.3e}"
            )
            self.assertAlmostEqual(value, plain, delta=TOLERANCES[unit], msg=field)

    def test_the_probe_reads_the_tail_that_the_meter_carries_up(self) -> None:
        figures = self.figures()[METERED]
        tail = self.plot(METERED)["v(DUT/tail)"]
        least = [
            value
            for field, (value, _) in figures.items()
            if "least" in field and "tail" in field
        ]
        greatest = [
            value
            for field, (value, _) in figures.items()
            if "greatest" in field and "tail" in field
        ]
        self.assertEqual(least, [min(tail)])
        self.assertEqual(greatest, [max(tail)])

    def test_the_tail_sources_drain_draws_from_the_tail(self) -> None:
        drain = self.plot(METERED)["i(DUT/M0.d)"]
        print(f"i(DUT/M0.d) from {min(drain):.4e} A to {max(drain):.4e} A")
        self.assertGreater(min(drain), 0.0)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
