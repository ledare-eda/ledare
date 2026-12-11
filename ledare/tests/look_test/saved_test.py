# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tables of a look that saves a net that its type doesn't probe
(proposals/done/looks.md, step 9), read without PyArrow, by the plots' package's
dumps: the look's own call's transient holds the saved net's column beside
the fixture's, and its type's figures are the check's, of the same delay
without the save, to the bit, as are the fixture's vectors that both
tables hold."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")

# The look's own call and the check's, of the same delay.
OWN = '"mid/0/delay_a/0"'
CHECKED = '"driven/0/through_a/0"'


class SavedTest(unittest.TestCase):
    def test_the_types_figures_are_the_checks_to_the_bit(self) -> None:
        figures = DUMPS.table("figures.arrow").records()
        of = {
            call: [
                (f["field"], f["kind"], f["value"], f["unit"])
                for f in figures
                if f["call"] == call
            ]
            for call in (OWN, CHECKED)
        }
        self.assertTrue(of[OWN])
        # Each value as the tables write a double, to round trip.
        self.assertEqual(of[OWN], of[CHECKED])

    def test_the_saved_net_is_a_column_beside_the_fixtures(self) -> None:
        plots = {p["call"]: p for p in DUMPS.table("plots.arrow").records()}
        own = DUMPS.plot(plots[OWN]["file"].strip('"'))
        checked = DUMPS.plot(plots[CHECKED]["file"].strip('"'))
        self.assertEqual(list(own), ["time", "v(in)", "v(out)", "v(DUT/mid)"])
        self.assertEqual(list(checked), ["time", "v(in)", "v(out)"])
        for name in checked:
            self.assertEqual(own[name], checked[name], name)
        # The net between the NMOS in series swings with the input.
        self.assertGreater(max(own["v(DUT/mid)"]) - min(own["v(DUT/mid)"]), 0.1)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
