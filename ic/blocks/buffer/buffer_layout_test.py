"""The buffer's stages join at its middle node, where the first's output
pin overlaps the second's input pin at their top edges, over the range of
second stages that decisions/blocks.md ("Inverter") states: from the
narrowest that the inverter draws up to 5.5 times the first's widths on
gf180mcuD and 5.1 times on sky130A, where the second stage has a well tap
between its rows, as inverter_x3 has there. On gf180mcuD the pins don't
meet at 5.55 times, where the second's gates stand above the first's top
(4.95 and 5.05 when the gates' heads held one contact). The buffer joins
the stages by two cuts at each via where every wire has room for them,
and by one where any hasn't, as at sky130A's ends of the range and past 5
times on gf180mcuD. On sky130A
the rows' reach rule refuses the second stage at 5.15 times, at sky130A's
6 um, before its pins are compared. A second stage at the first's own
widths with the well tap is the first's module with another layout, which
one cell's hierarchy can't hold.
"""

from __future__ import annotations

import unittest

from ic.blocks.buffer import buffer_parameters
from ic.blocks.buffer.buffer_layout import buffer_layout
from ic.blocks.buffer.buffer_pb2 import BufferParameters
from ic.ledare.layout.layout import LayoutError
from ic.ledare.pdk import pdk as pdk_lib

# The narrowest second stage that the inverter draws, as a multiple of the
# first's widths (sky130A's least NMOS width; on gf180mcuD, the narrowest
# whose picture fits), and the widest whose input pin meets the first's
# output pin and, on sky130A, that its rows draw.
_RANGE = {"gf180mcuD": (0.6, 5.5), "sky130A": (0.5, 5.1)}

# The narrowest second stage beyond the range, on the grid of 0.05 that it
# is stated on, and why the buffer refuses it: on gf180mcuD its input pin
# doesn't meet the first's output pin; on sky130A the rows' reach rule
# (decisions/rows.md, "As a lowering spreads the rows, ...") holds its PMOS
# between its tap rows within 6 um, which no place of the rows meets.
_BEYOND = {
    "gf180mcuD": (5.55, "the pins of mid don't overlap vertically"),
    "sky130A": (5.15, "within sky130A's latch-up distance, 6 um"),
}


def _params(pdk: str, k: float) -> BufferParameters:
    """The buffer's parameters, with the second stage k times as wide as
    the first, on a 10 nm grid, and otherwise its own: with a well tap
    between its rows on sky130A."""
    p = buffer_parameters.parameters(pdk)
    p.second.wn.um = round(p.first.wn.um * k, 2)
    p.second.wp.um = round(p.first.wp.um * k, 2)
    return p


class JoinTest(unittest.TestCase):
    def test_the_stages_join_over_the_stated_range(self) -> None:
        # Drawing finishes the cell, which checks that the middle node
        # joins both stages.
        for pdk, ends in _RANGE.items():
            for k in ends:
                with self.subTest(pdk=pdk, k=k):
                    buffer_layout(_params(pdk, k), pdk_lib.load(pdk))

    def test_not_beyond_it(self) -> None:
        for pdk, (k, refused) in _BEYOND.items():
            with (
                self.subTest(pdk=pdk),
                self.assertRaisesRegex(LayoutError, refused),
            ):
                buffer_layout(_params(pdk, k), pdk_lib.load(pdk))

    def test_not_at_the_first_stages_widths_with_a_well_tap(self) -> None:
        # Cells are named after their schematic's module, and the well tap
        # doesn't change the circuit: a second stage at the first's widths
        # with one is the first's module drawn otherwise.
        with self.assertRaisesRegex(LayoutError, "two different cells are named"):
            buffer_layout(_params("sky130A", 1.0), pdk_lib.load("sky130A"))


if __name__ == "__main__":
    unittest.main()
