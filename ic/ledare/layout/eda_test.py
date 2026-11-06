"""Tests eda.py's reading of the diodes that Magic extracts: their area and
perimeter in the netlists' units, SKY130's factors divided out, and a
diode without factors taken as Magic writes it."""

from __future__ import annotations

import unittest

from ic.ledare.layout import eda
from ic.ledare.pdk import pdk as pdk_lib

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")


class InNetlistUnitsTest(unittest.TestCase):
    def test_sky130s_factors_are_divided_out(self) -> None:
        """Magic's 1e12 and 1e6; another device is as it was."""
        spice = (
            "X0 vss g sky130_fd_pr__diode_pw2nd_05v5 perim=4e+06 area=1e+12\n"
            "X1 a b c d sky130_fd_pr__nfet_01v8 w=1 l=0.15\n"
        )
        self.assertEqual(
            eda.in_netlist_units(spice, SKY130),
            "X0 vss g sky130_fd_pr__diode_pw2nd_05v5 perim=4.0 area=1.0\n"
            "X1 a b c d sky130_fd_pr__nfet_01v8 w=1 l=0.15\n",
        )

    def test_gf180s_diodes_are_taken_as_written(self) -> None:
        """GF180MCU's diodes have no factors, so a 1 by 1 um diode, which
        Magic writes as 4u and 1p, is left as it is."""
        spice = "D0 vss g diode_nd2ps_03v3 pj=4u area=1p\n"
        self.assertEqual(eda.in_netlist_units(spice, GF180), spice)


if __name__ == "__main__":
    unittest.main()
