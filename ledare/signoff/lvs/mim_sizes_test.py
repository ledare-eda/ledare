"""Tests of mim_sizes.py, LVS's own comparison of the MIM capacitors'
widths and lengths, on netlists as Magic extracts a cell for LVS and as
the reference states it, on each PDK."""

from __future__ import annotations

import unittest

from ledare.pdk import pdk as pdk_lib
from ledare.signoff.lvs import mim_sizes

# A cell of a MIM capacitor 5 um wide and 8 um long of two top plates,
# turned a quarter, as Magic extracts it for LVS (8 by 5) and as the
# reference states it unswapped and swapped, by PDK.
_GF180 = {
    "extracted": """\
* NGSPICE file created from cap.ext - technology: gf180mcuD

.subckt cap a b
X0 a b cap_mim_2f0_m4m5_noshield c_width=8u c_length=5u
X1 a b cap_mim_2f0_m4m5_noshield c_width=8u c_length=5u
.ends
""",
    "unswapped": """\
.subckt cap a b
XC1 a b cap_mim_2f0fF c_width=5u c_length=8u m=2
.ends cap
""",
    "swapped": """\
.subckt cap a b
XC1 a b cap_mim_2f0fF c_width=8u c_length=5u m=2
.ends cap
""",
}
_SKY130 = {
    "extracted": """\
* NGSPICE file created from cap.ext - technology: sky130A

.subckt cap a b
X0 a b sky130_fd_pr__cap_mim_m3_1 l=5 w=8
X1 a b sky130_fd_pr__cap_mim_m3_1 l=5 w=8
.ends
""",
    "unswapped": """\
.subckt cap a b
XC1 a b sky130_fd_pr__cap_mim_m3_1 w=5 l=8 m=2 mf=2
.ends cap
""",
    "swapped": """\
.subckt cap a b
XC1 a b sky130_fd_pr__cap_mim_m3_1
+ w=8 l=5 m=2 mf=2
.ends cap
""",
}


class UnlikeTest(unittest.TestCase):
    def test_a_reference_that_swaps_a_turned_capacitor_matches(self) -> None:
        for pdk, netlists in (("gf180mcuD", _GF180), ("sky130A", _SKY130)):
            with self.subTest(pdk=pdk):
                descriptor = pdk_lib.load(pdk).descriptor
                self.assertEqual(
                    mim_sizes.unlike(
                        netlists["extracted"], netlists["swapped"], descriptor
                    ),
                    [],
                )

    def test_one_that_doesnt_is_unlike(self) -> None:
        cells = {"gf180mcuD": "cap_mim_2f0fF", "sky130A": "sky130_fd_pr__cap_mim_m3_1"}
        for pdk, netlists in (("gf180mcuD", _GF180), ("sky130A", _SKY130)):
            with self.subTest(pdk=pdk):
                descriptor = pdk_lib.load(pdk).descriptor
                self.assertEqual(
                    mim_sizes.unlike(
                        netlists["extracted"], netlists["unswapped"], descriptor
                    ),
                    [
                        f"cap: its MIM capacitors on a, b are 2 x {cells[pdk]} 8 by 5 um "
                        f"as extracted, but 2 x {cells[pdk]} 5 by 8 um in the schematic"
                    ],
                )

    def test_each_capacitor_counts(self) -> None:
        descriptor = pdk_lib.load("sky130A").descriptor
        one = """\
.subckt cap a b
XC1 a b sky130_fd_pr__cap_mim_m3_1 w=8 l=5 m=1
.ends cap
"""
        # One capacitor where Magic extracted two: unlike.
        self.assertEqual(
            len(mim_sizes.unlike(_SKY130["extracted"], one, descriptor)), 1
        )

    def test_capacitors_that_exchange_their_sizes_are_unlike(self) -> None:
        """Two capacitors on nets of their own, each extracted at the
        other's size: the subcircuit's sizes are the same, but each
        capacitor's isn't."""
        descriptor = pdk_lib.load("sky130A").descriptor
        cell = "sky130_fd_pr__cap_mim_m3_1"
        extracted = f"""\
.subckt cap a b c
X0 a b {cell} l=8 w=5
X1 a c {cell} l=5 w=8
.ends
"""
        reference = f"""\
.subckt cap a b c
XC1 a b {cell} w=8 l=5 m=1 mf=1
XC2 a c {cell} w=5 l=8 m=1 mf=1
.ends cap
"""
        self.assertEqual(
            mim_sizes.unlike(extracted, reference, descriptor),
            [
                f"cap: its MIM capacitors on a, b are 1 x {cell} 5 by 8 um as "
                f"extracted, but 1 x {cell} 8 by 5 um in the schematic",
                f"cap: its MIM capacitors on a, c are 1 x {cell} 8 by 5 um as "
                f"extracted, but 1 x {cell} 5 by 8 um in the schematic",
            ],
        )

    def test_a_capacitor_on_other_nets_is_unlike(self) -> None:
        # Magic's on a net that the schematic doesn't name accounts for no
        # capacitor of the schematic's.
        descriptor = pdk_lib.load("gf180mcuD").descriptor
        moved = _GF180["extracted"].replace("X1 a b", "X1 a n1")
        self.assertEqual(len(mim_sizes.unlike(moved, _GF180["swapped"], descriptor)), 2)

    def test_a_cell_that_magic_didnt_extract_cant_be_compared(self) -> None:
        descriptor = pdk_lib.load("gf180mcuD").descriptor
        other = (
            _GF180["swapped"]
            .replace(".subckt cap", ".subckt other")
            .replace(".ends cap", ".ends other")
        )
        self.assertEqual(
            mim_sizes.unlike(_GF180["extracted"], other, descriptor),
            [
                "other: its MIM capacitors, 2 x cap_mim_2f0fF 8 by 5 um on a, b in "
                "the schematic, can't be compared: Magic extracted no cell of its "
                "name"
            ],
        )
        # A cell of the layout's that the reference doesn't have, with no
        # capacitor of the schematic's to account for, is no difference.
        self.assertEqual(
            mim_sizes.unlike(
                _GF180["extracted"] + other.replace("other", "spare"),
                _GF180["swapped"],
                descriptor,
            ),
            [],
        )


if __name__ == "__main__":
    unittest.main()
