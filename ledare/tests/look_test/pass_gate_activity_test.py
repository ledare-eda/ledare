# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables of a laid-out block's metered activity pool: reads
terminal currents (`i(term("DUT/..."))`) from `pass_gate`'s electromigration pool,
checking KCL balance across the three terminals on internal net `enb` and
bias-point terminal current capture."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")


def plots_of(query: str) -> list[dict[str, str]]:
    """The rows of `plots.arrow` of `query`."""
    return [
        p for p in DUMPS.table("plots.arrow").records() if p["query"] == f'"{query}"'
    ]


class PassGateActivityTest(unittest.TestCase):
    def test_the_currents_into_the_terminals_on_an_internal_net_cancel(self) -> None:
        plots = plots_of("switching")
        self.assertEqual(len(plots), 5)
        self.assertEqual({p["file"] for p in plots}, {'"plots/0.arrow"'})
        plot = DUMPS.plot("plots/0.arrow")
        self.assertEqual(
            list(plot),
            [
                "time",
                "v(en)",
                "v(y)",
                "v(DUT/enb)",
                "i(DUT/MP1.g)",
                "i(DUT/MP2.d)",
                "i(DUT/MN2.d)",
                "i(VDD)",
            ],
        )
        g, p, n = plot["i(DUT/MP1.g)"], plot["i(DUT/MP2.d)"], plot["i(DUT/MN2.d)"]
        largest = max(max(abs(v) for v in series) for series in (g, p, n))
        self.assertGreater(largest, 1e-5)
        for a, b, c in zip(g, p, n, strict=True):
            self.assertAlmostEqual(a + b + c, 0.0, delta=largest * 1e-9)
        self.assertLess(min(plot["i(VDD)"]), 0.0)

    def test_computed_current_balance_and_bias_point(self) -> None:
        (row,) = plots_of("balance")
        balance = DUMPS.plot(row["file"].strip('"'))
        self.assertEqual(list(balance), ["time", "v(DUT/enb)", "sum_enb"])
        self.assertLess(max(abs(v) for v in balance["sum_enb"]), 1e-12)
        (bias_row,) = plots_of("bias")
        self.assertEqual(bias_row["role"], '"capture"')
        capture = DUMPS.plot(bias_row["file"].strip('"'))
        self.assertEqual(list(capture), ["v(DUT/enb)", "i(DUT/MP2.d)"])
        self.assertEqual(len(capture["i(DUT/MP2.d)"]), 1)


if __name__ == "__main__":
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
