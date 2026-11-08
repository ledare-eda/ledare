"""The buffer's stages join at its middle node, where the first's output
pin overlaps the second's input pin at their top edges, over the range of
second stages that decisions/blocks.md ("Inverter") states: from the
narrowest that the inverter draws up to 5.5 times the first's widths on
gf180mcuD and 4.3 times on sky130A, where the second stage has a well tap
between its rows, as inverter_x3 has there. The pins don't meet past
them, at 5.55 and 4.35 times, where the second's gates stand above the
first's top (on gf180mcuD 4.95 and 5.05 when the gates' heads held one
contact). The buffer joins the stages by two cuts at each via where every
wire has room for them, and by one where any hasn't, as past 5 times on
gf180mcuD. On sky130A, its first stage's NMOS 1.3 um wide, the rows'
reach rule refuses the second stage from 4.5 times, at sky130A's 6 um;
with it 0.84 um wide, the range went up to 5.1 times. A second stage at
the first's own widths with the well tap is the first's module with
another layout, which one cell's hierarchy can't hold.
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
_RANGE = {"gf180mcuD": (0.6, 5.5), "sky130A": (0.35, 4.3)}

# The narrowest second stage beyond the range, on the grid of 0.05 that it
# is stated on, and why the buffer refuses it: on both PDKs its input pin
# doesn't meet the first's output pin.
_BEYOND = {
    "gf180mcuD": (5.55, "the pins of mid don't overlap vertically"),
    "sky130A": (4.35, "the pins of mid don't overlap vertically"),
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
