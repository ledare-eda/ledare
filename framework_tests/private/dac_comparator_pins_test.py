# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where dac_comparator's extraction, on each PDK, puts the pins of the
blocks that it places (decisions/signoff.md, "A placed block's pin is read at
points of its net's network, ..."): its two arrays, XP placed mirrored and XN
as drawn, and its comparator XC.

- each array's pin but vss reads the one node of the comparator's net that
  the schematic joins it to, `topp` and `b0p` of XP, `topn` and `b0n` of XN;
- XP's points are XN's mirrored: of each pin, the same heights, and each
  point as far left of the axis as XN's is right, less the pin's width, a
  shape's lower left corner standing at its lower right as drawn;
- vss, a supply's strap, reads the nodes of vss's network, weighted;
- the comparator's inputs read the networks of the arrays' tops, which no
  port names."""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import extraction_pb2

_PDKS = ("gf180mcuD", "sky130A")

# The arrays' pins that a net of the comparator's own joins, one node each.
_SINGLE = ("top", "b0", "b1", "b2", "b3", "b4", "bd")


def _extraction(pdk: str) -> extraction_pb2.Extraction:
    files = runfiles.Create()
    assert files is not None
    rlocation = os.environ[f"DAC_COMPARATOR_{pdk.upper()}_EXTRACTION"]
    path = files.Rlocation(rlocation)
    if path is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return extraction_pb2.Extraction.FromString(Path(path).read_bytes())


def _points(
    extraction: extraction_pb2.Extraction,
) -> dict[tuple[str, str], list[tuple[int, int, dict[str, float]]]]:
    return {
        (pin.instance, pin.pin): [
            (point.x_nm, point.y_nm, {n.node: n.weight for n in point.nodes})
            for point in pin.points
        ]
        for pin in extraction.pins
    }


class DacComparatorPinsTest(unittest.TestCase):
    def test_the_mirrored_array_s_pins_read_their_nets_where_the_drawn_one_s_do(
        self,
    ) -> None:
        for pdk in _PDKS:
            points = _points(_extraction(pdk))
            for pin in (*_SINGLE, "vss"):
                with self.subTest(pdk=pdk, pin=pin):
                    p, n = points[("XP", pin)], points[("XN", pin)]
                    self.assertEqual(
                        sorted(y for _, y, _ in p), sorted(y for _, y, _ in n)
                    )
                    self.assertEqual(len({x for x, _, _ in p}), 1)
                    self.assertEqual(len({x for x, _, _ in n}), 1)
                    # x_XP = -x_XN - width, the width more than none.
                    self.assertLess(p[0][0] + n[0][0], 0)
                    self.assertGreater(n[0][0], 0)
                    for side, found in (("p", p), ("n", n)):
                        for _, _, weights in found:
                            self.assertAlmostEqual(sum(weights.values()), 1.0, places=9)
                            if pin == "vss":
                                self.assertTrue(
                                    all(
                                        node == "vss" or node.startswith("vss.")
                                        for node in weights
                                    ),
                                    weights,
                                )
                            else:
                                self.assertEqual(weights, {pin + side: 1.0})

    def test_the_comparator_s_inputs_read_the_arrays_tops_networks(self) -> None:
        for pdk in _PDKS:
            points = _points(_extraction(pdk))
            for pin, net in (("inp", "topp"), ("inn", "topn")):
                with self.subTest(pdk=pdk, pin=pin):
                    found = points[("XC", pin)]
                    self.assertTrue(found)
                    for _, _, weights in found:
                        self.assertTrue(
                            all(node.startswith(net + ".") for node in weights), weights
                        )
                        self.assertTrue(all(w > 0 for w in weights.values()))
                        self.assertAlmostEqual(sum(weights.values()), 1.0, places=9)


if __name__ == "__main__":
    unittest.main()
