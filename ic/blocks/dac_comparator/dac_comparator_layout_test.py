"""What the layout of the DAC and the comparator composed asks of its
placement, on each PDK, which the block's checks don't see: that the
comparator's inputs meet the arrays' top plates by abutment, and that the
arrays are mirror images about its axis (dac_comparator_layout.py). DRC,
LVS and the symmetry check are the block's own tests.

The parameters are :dac_comparator_<pdk>_parameters, which BUILD passes:
the capacitor array's own and the StrongARM's, which the build fills in
from their targets.
"""

from __future__ import annotations

import unittest

from ic.blocks.dac_comparator.dac_comparator_layout import dac_comparator_layout
from ic.blocks.dac_comparator.dac_comparator_pb2 import DacComparatorParameters
from ic.ledare import built
from ic.ledare.layout.cell import Cell
from ic.ledare.pdk import pdk as pdks

_PARAMETER_FILES = built.parameter_files()

_PDKS = ("gf180mcuD", "sky130A")


def _cell(pdk: str) -> Cell:
    p = _PARAMETER_FILES.read(pdk, DacComparatorParameters)
    return dac_comparator_layout(p, pdks.load(pdk))


class DacComparatorLayoutTest(unittest.TestCase):
    def test_the_inputs_meet_the_top_plates_by_abutment(self) -> None:
        # Each input's pin ends at the comparator's bottom edge, where the
        # array's top plate's column ends, under it.
        for pdk in _PDKS:
            placed = {i.name: i for i in _cell(pdk).instances}
            for array, port in (("XP", "inp"), ("XN", "inn")):
                with self.subTest(pdk=pdk, port=port):
                    pin = placed["XC"].pin(port)
                    top = placed[array].pin("top")
                    self.assertEqual(pin.layer, top.layer)
                    self.assertEqual(pin.rect.y0, top.rect.y1)
                    self.assertEqual(
                        pin.rect.x0 + pin.rect.x1, top.rect.x0 + top.rect.x1
                    )
                    self.assertEqual(top.rect.y1, placed[array].bbox.y1)
                    self.assertEqual(pin.rect.y0, placed["XC"].bbox.y0)

    def test_the_arrays_are_mirror_images_about_the_comparators_axis(self) -> None:
        # The symmetry test compares the nets' capacitances, which an array
        # moved a little along the seam leaves alike: what makes the halves
        # mirror images is checked here, from the placement.
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                placed = {i.name: i for i in _cell(pdk).instances}
                self.assertEqual(placed["XC"].transform.x, 0)
                left, right = placed["XP"], placed["XN"]
                self.assertIs(left.cell, right.cell)
                self.assertEqual(
                    (left.transform.rotation, left.transform.mirror), (180, True)
                )
                self.assertEqual(
                    (right.transform.rotation, right.transform.mirror), (0, False)
                )
                self.assertEqual(
                    (left.bbox.x0, left.bbox.x1, left.bbox.y0, left.bbox.y1),
                    (-right.bbox.x1, -right.bbox.x0, right.bbox.y0, right.bbox.y1),
                )


if __name__ == "__main__":
    unittest.main()
