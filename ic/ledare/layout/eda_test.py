"""Tests eda.py's reading of the diodes that Magic extracts: their area and
perimeter in the netlists' units, SKY130's factors divided out, and
ext2spice's perimeter without its scale corrected where it is too small
for the area, and only there."""

from __future__ import annotations

import unittest

from ic.ledare.layout import eda
from ic.ledare.pdk import pdk as pdk_lib

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")


class InNetlistUnitsTest(unittest.TestCase):
    def test_sky130s_factors_are_divided_out(self) -> None:
        """Magic's 1e12 and 1e6, scaled or not; another device is as it
        was."""
        spice = (
            "X0 vss g sky130_fd_pr__diode_pw2nd_05v5 perim=4e+06 area=1e+12\n"
            "X1 a b c d sky130_fd_pr__nfet_01v8 w=1 l=0.15\n"
        )
        for unscaled in (False, True):
            self.assertEqual(
                eda.in_netlist_units(spice, SKY130, unscaled),
                "X0 vss g sky130_fd_pr__diode_pw2nd_05v5 perim=4.0 area=1.0\n"
                "X1 a b c d sky130_fd_pr__nfet_01v8 w=1 l=0.15\n",
            )

    def test_gf180s_unscaled_perimeter_is_corrected(self) -> None:
        """Without the scale, Magic writes a 1 by 1 um diode's 4 um
        perimeter as 4p, which is read as 4 um; with it, as LVS extracts,
        it writes 4u, which is left as it is."""
        unscaled = "D0 vss g diode_nd2ps_03v3 pj=4p area=1p\n"
        self.assertEqual(
            eda.in_netlist_units(unscaled, GF180, unscaled=True),
            "D0 vss g diode_nd2ps_03v3 pj=4e-06 area=1e-12\n",
        )
        scaled = "D0 vss g diode_nd2ps_03v3 pj=4u area=1p\n"
        self.assertEqual(eda.in_netlist_units(scaled, GF180), scaled)

    def test_a_right_perimeter_is_not_corrected_again(self) -> None:
        """A Magic that writes the perimeter right without the scale, 4u
        for 4 um, is taken as it writes it, as a perimeter at or above half
        a square's of the area is no rectangle's that the bug would give:
        a 1 by 1 um diode and a 100 by 0.45 um one."""
        for line, perimeter in (
            ("D0 vss g diode_nd2ps_03v3 pj=4u area=1p\n", 4e-6),
            ("D0 vss g diode_nd2ps_03v3 pj=200.9u area=45p\n", 200.9e-6),
        ):
            found = eda.in_netlist_units(line, GF180, unscaled=True)
            self.assertIn(f"pj={perimeter!r}", found)


if __name__ == "__main__":
    unittest.main()
