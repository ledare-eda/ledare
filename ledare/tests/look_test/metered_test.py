# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tables of a look that meters devices' terminals (proposals/done/looks.md,
step 15), read without PyArrow, by the plots' package's dumps: the look's
own call's transient holds each terminal's current, the sum of its meters',
whose terminals' currents sum to zero at every row, the lower NMOS's and
those into the net between the two NMOS in series, `mid`, which joins meters
alone; `mid`'s voltage, which the meters carry up to the testbench, bound
under its own name; and its type's figures, the delay's, within stated
tolerances of the check's, as a meter changes the circuit's matrix and its
transient solves on SPARSE."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")

# The look's own call and the check's, of the same delay.
OWN = '"metered/0/delay_a/0"'
CHECKED = '"driven/0/through_a/0"'

# How far a metered delay may be from the check's: a tenth of a
# picosecond, where the meters moved each by under 3 fs (2026-12-11).
DELAY_TOLERANCE_S = 1e-13

# How far from zero a sum of currents into a node may be, of the largest
# current into it: the solver's rounding, where it was within 1e-15 of it
# (2026-12-11).
KCL_RELATIVE = 1e-9


class MeteredTest(unittest.TestCase):
    def own_plot(self) -> dict[str, list[float]]:
        plots = {p["call"]: p for p in DUMPS.table("plots.arrow").records()}
        return DUMPS.plot(plots[OWN]["file"].strip('"'))

    def test_the_types_figures_are_the_checks_within_their_tolerances(self) -> None:
        figures = DUMPS.table("figures.arrow").records()
        of = {
            call: {
                f["field"]: (float(f["value"]), f["unit"])
                for f in figures
                if f["call"] == call
            }
            for call in (OWN, CHECKED)
        }
        self.assertEqual(sorted(of[OWN]), ['"falling"', '"rising"'])
        self.assertEqual(sorted(of[OWN]), sorted(of[CHECKED]))
        for field, (value, unit) in of[OWN].items():
            checked, checked_unit = of[CHECKED][field]
            self.assertEqual((unit, checked_unit), ('"s"', '"s"'), field)
            print(
                f"{field}: metered {value!r} s, checked {checked!r} s, {value - checked:+.3e} s"
            )
            self.assertAlmostEqual(value, checked, delta=DELAY_TOLERANCE_S, msg=field)

    def test_each_terminals_current_and_the_lifted_net(self) -> None:
        own = self.own_plot()
        self.assertEqual(
            list(own),
            [
                "time",
                "v(in)",
                "v(out)",
                "v(DUT/mid)",
                "i(DUT/MNA.d)",
                "i(DUT/MNA.g)",
                "i(DUT/MNA.s)",
                "i(DUT/MNA.b)",
                "i(DUT/MNB.s)",
            ],
        )
        self.assertEqual(DUMPS.kinds(self.plot_path())["i(DUT/MNA.d)"], "current")
        # The net between the NMOS in series, which the meters carry up,
        # swings with the input, as the look's save of it showed (step 9).
        self.assertGreater(max(own["v(DUT/mid)"]) - min(own["v(DUT/mid)"]), 0.1)
        # The lower NMOS conducts each time the input rises, its drain's
        # current into it while it pulls the output down.
        self.assertGreater(max(own["i(DUT/MNA.d)"]), 1e-5)
        mosfet = ["i(DUT/MNA.d)", "i(DUT/MNA.g)", "i(DUT/MNA.s)", "i(DUT/MNA.b)"]
        mid = ["i(DUT/MNA.d)", "i(DUT/MNB.s)"]
        for what, terms in (("MNA", mosfet), ("mid", mid)):
            worst = 0.0
            largest = 0.0
            for row in range(len(own["time"])):
                worst = max(worst, abs(sum(own[term][row] for term in terms)))
                largest = max(largest, *(abs(own[term][row]) for term in terms))
            print(
                f"{what}: its currents sum to within {worst:.3e} A of zero, of up to {largest:.3e} A"
            )
            self.assertLessEqual(worst, KCL_RELATIVE * largest, what)

    def plot_path(self) -> str:
        plots = {p["call"]: p for p in DUMPS.table("plots.arrow").records()}
        return plots[OWN]["file"].strip('"')


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
