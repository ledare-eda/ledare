# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Leg 5 of the worked exploration, "Look at a failure" (proposals/done/looks.md,
step 12), of a fixture block: a look's pool of its own of a transient that
ngspice aborts where its time step falls too small. The call is `aborted`, in
ngspice's words, with the log's tail; its plot's row says so; and its table
holds the rows that ngspice stored, to where it stopped, before the
transient's 1 us stop, marked as the stored plot is, beside the block and the
PDK. Read without PyArrow, by the plots' package's dumps."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class AbortingTest(unittest.TestCase):
    def test_the_call_is_aborted_in_ngspices_words(self) -> None:
        (call,) = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            (call["query"], call["call"], call["pool"], call["status"]),
            ('"grows"', '"grows/0/growing/0"', '"look"', '"aborted"'),
        )
        self.assertIn("Timestep too small", call["error"])
        self.assertIn("tran simulation(s) aborted", call["error"])
        self.assertIn("ledare-status: tran aborted", call["log"])
        self.assertEqual(call["abort"], "null")
        # A failed call has no figures.
        self.assertEqual(DUMPS.table("figures.arrow").records(), [])

    def test_its_plot_holds_what_ngspice_stored_to_where_it_stopped(self) -> None:
        (plot,) = DUMPS.table("plots.arrow").records()
        self.assertEqual((plot["role"], plot["outcome"]), ('"tran"', '"aborted"'))
        rows = int(plot["rows"])
        self.assertGreater(rows, 100)
        file = plot["file"].strip('"')
        vectors = DUMPS.plot(file)
        self.assertEqual(list(vectors), ["time", "v(n)", "v(k)"])
        time = vectors["time"]
        self.assertEqual(len(time), rows)
        # Well before the transient's stop, where n had grown past any
        # bound that a circuit holds.
        self.assertLess(time[-1], 1e-6)
        self.assertGreater(time[-1], 1e-7)
        self.assertGreater(abs(vectors["v(n)"][-1]), 1e6)
        self.assertEqual(
            DUMPS.keys(file),
            {
                "ledare.look.block": "//ledare/tests/scheduling_test:scheduled",
                "ledare.look.pdk": "gf180mcuD",
                "ledare.waveforms.failed": "aborted",
            },
        )


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
