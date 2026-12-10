# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Leg 1 of the looks proposal's worked exploration, "Read what the check
judged" (proposals/looks.md, step 4): the tables of the StrongARM's test
`decisions` at ss and 125 degC on gf180mcuD, read without PyArrow. Each
call that the test runs there, each cycle's figures as the type extracted
them, and each call's transient, its time and the clock and both outputs,
every row that the solver stored."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class DecisionsTablesTest(unittest.TestCase):
    def test_each_call_at_ss_and_125_degc_is_measured(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            [(c["call"], c["common_mode"], c["status"]) for c in calls],
            [
                ('"decisions/10/cycles/0"', "0.5", '"measured"'),
                ('"decisions/11/cycles/0"', "0.8", '"measured"'),
            ],
        )
        for call in calls:
            self.assertEqual((call["corner"], call["temperature"]), ('"ss"', "125.0"))
            self.assertEqual(
                (call["simulated_corner"], call["simulated_temperature"]),
                ('"ss"', "125.0"),
            )

    def test_each_cycle_has_its_decision_time_and_was_decided(self) -> None:
        figures = DUMPS.table("figures.arrow").records()
        for call in ('"decisions/10/cycles/0"', '"decisions/11/cycles/0"'):
            own = [f for f in figures if f["call"] == call]
            times = [f for f in own if f["field"].endswith('.decision_time"')]
            decided = [f for f in own if f["field"].endswith('.decided"')]
            self.assertGreater(len(times), 0)
            self.assertEqual(len(times), len(decided))
            self.assertEqual({f["unit"] for f in times}, {'"s"'})
            self.assertEqual(
                {(f["kind"], f["value"]) for f in decided}, {('"boolean"', "1.0")}
            )
            for found in times:
                self.assertGreater(float(found["value"]), 0)

    def test_each_calls_transient_is_every_row_that_was_stored(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        self.assertEqual(
            [(p["call"], p["stage"], p["role"], p["file"]) for p in plots],
            [
                ('"decisions/10/cycles/0"', "0", '"tran"', '"plots/0.arrow"'),
                ('"decisions/11/cycles/0"', "0", '"tran"', '"plots/1.arrow"'),
            ],
        )
        for found in plots:
            plot = DUMPS.plot(found["file"].strip('"'))
            self.assertEqual(list(plot), ["time", "v(clk)", "v(outp)", "v(outn)"])
            time = plot["time"]
            self.assertEqual(len(time), int(found["rows"]))
            self.assertEqual(time[0], 0.0)
            self.assertTrue(all(a < b for a, b in zip(time, time[1:], strict=False)))
            # The decisions' transient, 20 ns.
            self.assertAlmostEqual(time[-1], 20e-9, delta=1e-15)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
