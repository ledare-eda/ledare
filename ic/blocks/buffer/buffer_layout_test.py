"""The buffer's stages join at its middle node, where the first's output
pin overlaps the second's input pin at their top edges, over the range of
second stages that decisions/blocks.md ("Inverter") states: from the
narrowest that the inverter draws up to 4.95 times the first's widths on
gf180mcuD and 5.0 times on sky130A, and not at 5.05 times, where the
second's gates stand above the first's top. On gf180mcuD the upper end
holds by the 20 nm that the inverter's PMOS stands further below its tap
(ic/blocks/inverter/inverter_layout.py)."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.buffer.buffer_layout import buffer_layout
from ic.blocks.buffer.buffer_pb2 import BufferParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import LayoutError
from ic.ledare.pdk import pdk as pdk_lib

# The narrowest second stage that the inverter draws, as a multiple of the
# first's widths (sky130A's least NMOS width; on gf180mcuD, the narrowest
# whose picture fits), and the widest whose input pin meets the first's
# output pin.
_RANGE = {"gf180mcuD": (0.6, 4.95), "sky130A": (0.5, 5.0)}


def _params(pdk: str, k: float) -> BufferParameters:
    """The buffer's parameters, with the second stage k times as wide as
    the first, on a 10 nm grid."""
    name = f"_main/ic/blocks/buffer/parameters/{pdk}.textproto"
    files = runfiles.Create()
    located = files.Rlocation(name) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{name} is not in the runfiles")
    p = parameters.parse(Path(located).read_text(), BufferParameters, name)
    p.second.CopyFrom(p.first)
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
        for pdk in _RANGE:
            with (
                self.subTest(pdk=pdk),
                self.assertRaisesRegex(
                    LayoutError, "the pins of mid don't overlap vertically"
                ),
            ):
                buffer_layout(_params(pdk, 5.05), pdk_lib.load(pdk))


if __name__ == "__main__":
    unittest.main()
