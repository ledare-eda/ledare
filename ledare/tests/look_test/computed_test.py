# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's computed columns of a fixture block's test (proposals/done/looks.md,
step 13), read without PyArrow, by the plots' package's dumps: a bare term
beside columns that the evaluator's row walk computes of it and of a column
formula, which no table exports, each in the unit that its operators give,
or that `to(...)` states; a formula of values read at every row; a level in
dB; and of the bias point, a computed column of its one row."""

import math
import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


class ComputedTest(unittest.TestCase):
    def test_columns_are_computed_of_the_plots_vectors(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        self.assertEqual(
            [(p["query"], p["role"], p["file"]) for p in plots],
            [
                ('"computed"', '"op"', '"plots/0.arrow"'),
                ('"sits"', '"capture"', '"plots/1.arrow"'),
            ],
        )
        plot = DUMPS.plot("plots/0.arrow")
        # The column formula drawn, which a column reads, is no column.
        self.assertEqual(
            list(plot), ["v(a)", "resistance", "power", "above", "gain_db"]
        )
        self.assertEqual(
            DUMPS.kinds("plots/0.arrow"),
            {
                "v(a)": "voltage",
                "resistance": "computed",
                "power": "computed",
                "above": "computed",
                "gain_db": "computed",
            },
        )
        volts = plot["v(a)"][0]
        self.assertEqual(volts, 1.0)
        # The figure is the operating point type's, of the other sign than
        # the source's current that drawn negates.
        figure = next(
            f
            for f in DUMPS.table("figures.arrow").records()
            if f["query"] == '"computed"'
        )
        drawn = float(figure["value"])
        self.assertAlmostEqual(plot["power"][0], volts * drawn, delta=1e-18)
        # About 10.3 kohm at 40 degC, its current about 97 uA.
        self.assertAlmostEqual(plot["resistance"][0], volts / drawn, delta=1e-9)
        self.assertGreater(plot["resistance"][0], 9e3)
        self.assertLess(plot["resistance"][0], 12e3)
        # 1 V less half a volt, in mV, and 1 V over 1 V, 0 dB.
        self.assertEqual(plot["above"], [500.0])
        self.assertEqual(plot["gain_db"], [0.0])

    def test_a_computed_column_of_the_bias_point_is_of_its_one_row(self) -> None:
        capture = DUMPS.plot("plots/1.arrow")
        self.assertEqual(list(capture), ["power"])
        self.assertEqual(DUMPS.kinds("plots/1.arrow"), {"power": "computed"})
        (power,) = capture["power"]
        self.assertTrue(math.isfinite(power))
        self.assertAlmostEqual(
            power, DUMPS.plot("plots/0.arrow")["power"][0], delta=1e-15
        )


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
