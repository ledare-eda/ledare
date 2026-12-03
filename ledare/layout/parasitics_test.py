# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The same extracted quantities support absolute and differential guards."""

from __future__ import annotations

import unittest

from ledare.circuit import external_spice
from ledare.circuit.external_spice import Spice
from ledare.layout import parasitics
from ledare.pdk import testing as pdk_testing


def _parsed(cards: str) -> Spice:
    """`cards`, an extracted netlist's, as gf180mcuD's grammar parses them."""
    text = f".subckt t a\n{cards}.ends\n"
    pdk = pdk_testing.load("gf180mcuD")
    return external_spice.parse("t", text, external_spice.vocabulary(pdk.descriptor))


class CapacitancesTest(unittest.TestCase):
    def test_net_identity_units_and_aggregation(self) -> None:
        measured = parasitics.capacitances(
            _parsed(
                """C1 a.n1 ibias.t0 1f
C2 ibias a 2e-15
C3 a.n1 ibias.t1 0.5f
C4 ibias.t0 ibias.n2 5f
C5 XX1.n2.t0 M1.d.n2 2p
C6 XX1.n2 vss 4f
Xmos a ibias vss vss nfet_03v3 w=1u l=1u
"""
            ),
            {"a", "ibias", "XX1.n2", "M1.d"},
        )
        self.assertAlmostEqual(measured[frozenset(("a", "ibias"))] / 1e-15, 3.5)
        self.assertAlmostEqual(measured[frozenset(("ibias",))] / 1e-15, 5)
        self.assertAlmostEqual(measured[frozenset(("XX1.n2", "M1.d"))] / 1e-12, 2)
        self.assertAlmostEqual(measured[frozenset(("XX1.n2", "vss"))] / 1e-15, 4)
        self.assertEqual(len(measured), 4)

    def test_absolute_dac_and_signed_balance_are_queries_of_the_same_data(self) -> None:
        measured = parasitics.capacitances(
            _parsed("C1 a ibias 2f\nC2 an ibias 3f\nC3 clk outn 4f\nC4 clk outp 5f\n"),
            {"a", "an", "ibias", "clk", "outn", "outp"},
        )
        absolute = sum(measured.get(frozenset((n, "ibias")), 0.0) for n in ("a", "an"))
        signed = (
            measured[frozenset(("clk", "outn"))] - measured[frozenset(("clk", "outp"))]
        )
        self.assertAlmostEqual(absolute / 1e-15, 5)
        self.assertAlmostEqual(signed / 1e-15, -1)


if __name__ == "__main__":
    unittest.main()
