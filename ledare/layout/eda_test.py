"""Tests eda.py's reading of the diodes that Magic extracts: their area and
perimeter in the netlists' units, SKY130's factors divided out, and a
diode without factors taken as Magic writes it, in the parsed cards of an
extracted netlist. The text of an LVS netlist is the crate `lvs`'s
(signoff/lvs/lvs_tests.rs)."""

from __future__ import annotations

import unittest

from ledare.circuit import external_spice
from ledare.layout import eda
from ledare.pdk import pdk as pdk_lib

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")


class ExtractedInNetlistUnitsTest(unittest.TestCase):
    def _divided(self, pdk: pdk_lib.Pdk, card: str) -> list[str]:
        text = f".subckt cell vss g\n{card}\n.ends\n"
        spice = external_spice.parse(
            "cell", text, external_spice.vocabulary(pdk.descriptor), generated=True
        )
        return eda.extracted_in_netlist_units(spice, pdk).lines()[1:-1]

    def test_sky130s_factors_are_divided_out(self) -> None:
        self.assertEqual(
            self._divided(
                SKY130, "X0 vss g sky130_fd_pr__diode_pw2nd_05v5 perim=4e+06 area=1e+12"
            ),
            ["X0 vss g sky130_fd_pr__diode_pw2nd_05v5 perim=4.0 area=1.0"],
        )

    def test_gf180s_diodes_are_taken_as_written(self) -> None:
        card = "D0 vss g diode_nd2ps_03v3 pj=4u area=1p"
        self.assertEqual(self._divided(GF180, card), [card])


if __name__ == "__main__":
    unittest.main()
