"""The buffer's stages join at its middle node, where the first's output
pin overlaps the second's input pin, which spans its column, over the range
of second stages that decisions/blocks.md ("Inverter") states: from the
narrowest that the inverter draws up to 7.8 times the first's widths on
gf180mcuD and 4.4 times on sky130A, where the second stage has a well tap
between its rows, as inverter_x3 has there. Past them, at 7.85 and 4.45
times, the rows' reach rule refuses the second stage, at gf180mcuD's 20 um
and sky130A's 6 um: the pins meet whatever the stages' heights. The buffer
joins the stages by two cuts at each via where every wire has room for
them, and by one where any hasn't. A second stage at the first's own widths
with the well tap is the first's module with another layout, which one
cell's hierarchy can't hold.
"""

from __future__ import annotations

import unittest

from blocks.buffer import buffer_parameters
from blocks.buffer.buffer_layout import buffer_layout
from blocks.buffer.buffer_pb2 import BufferParameters
from blocks.inverter.inverter_layout import inverter_layout
from ledare.layout import child_cells
from ledare.layout.layout import LayoutError
from ledare.pdk import pdk as pdk_lib

# The narrowest second stage that the inverter draws, as a multiple of the
# first's widths (sky130A's least NMOS width; on gf180mcuD, the narrowest
# whose picture fits), and the widest that its rows draw.
_RANGE = {"gf180mcuD": (0.6, 7.8), "sky130A": (0.35, 4.4)}

# The narrowest second stage beyond the range, on the grid of 0.05 that it
# is stated on, and why the buffer refuses it: on both PDKs its rows' reach
# rule, a point of its diffusion beyond the latch-up distance of its taps.
_BEYOND = {
    "gf180mcuD": (7.85, "from the contacts of the nearest tap rows that reach it"),
    "sky130A": (4.45, "from the contacts of the nearest tap rows that reach it"),
}


def _params(pdk: str, k: float) -> BufferParameters:
    """The buffer's parameters, with the second stage k times as wide as
    the first, on a 10 nm grid, and otherwise its own: with a well tap
    between its rows on sky130A."""
    p = buffer_parameters.parameters(pdk)
    p.second.wn.um = round(p.first.wn.um * k, 2)
    p.second.wp.um = round(p.first.wp.um * k, 2)
    return p


def _draw(pdk: str, k: float) -> None:
    """Draws the buffer at `_params(pdk, k)`, as a test of its layout
    generator at sizes that no target declares: its stages' cells drawn
    first, in this process, by the inverter's layout, as a sweep draws
    them."""
    child_cells.draw(
        buffer_layout, _params(pdk, k), pdk_lib.load(pdk), [inverter_layout]
    )


class JoinTest(unittest.TestCase):
    def test_the_stages_join_over_the_stated_range(self) -> None:
        # Drawing finishes the cell, which checks that the middle node
        # joins both stages.
        for pdk, ends in _RANGE.items():
            for k in ends:
                with self.subTest(pdk=pdk, k=k):
                    _draw(pdk, k)

    def test_not_beyond_it(self) -> None:
        for pdk, (k, refused) in _BEYOND.items():
            with (
                self.subTest(pdk=pdk),
                self.assertRaisesRegex(LayoutError, refused),
            ):
                _draw(pdk, k)

    def test_not_at_the_first_stages_widths_with_a_well_tap(self) -> None:
        # Cells are named after their schematic's module, and the well tap
        # doesn't change the circuit: a second stage at the first's widths
        # with one is the first's module drawn otherwise.
        with self.assertRaisesRegex(LayoutError, "two different cells are named"):
            _draw("sky130A", 1.0)


if __name__ == "__main__":
    unittest.main()
