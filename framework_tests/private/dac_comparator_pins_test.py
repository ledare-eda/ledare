# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where dac_comparator's extraction, on each PDK, puts the pins of the
blocks that it places (decisions/signoff.md, "A placed block's pin is read at
points of its net's network, ..."): its two arrays, XP placed mirrored and XN
as drawn, and its comparator XC.

- each array's pin reads nodes of the comparator's net that the schematic
  joins it to (`topp` and `b0p` of XP, `topn` and `b0n` of XN, and `vss`),
  weighted: top-level ports attach at each pin rectangle's centre
  (`extresist_port_center.patch`), while `extresist point` reads per-tile
  lower-left corners, so a tall passed-through column pin reads a weighted
  combination of its net's network rather than the port node alone;
- XP's points are XN's mirrored: of each pin, the same heights, matching
  weights, and each point as far left of the axis as XN's is right, less the
  pin's width, a shape's lower left corner standing at its lower right as
  drawn;
- the comparator's inputs read the networks of the arrays' tops, which no
  port names."""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import extraction_pb2

_PDKS = ("gf180mcuD", "sky130A")

# The arrays' passed-through signal pins (`topp`/`topn`, `b0p`/`b0n`, ...).
_SIGNAL = ("top", "b0", "b1", "b2", "b3", "b4", "bd")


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
            for pin in (*_SIGNAL, "vss"):
                with self.subTest(pdk=pdk, pin=pin):
                    p = sorted(points[("XP", pin)], key=lambda pt: pt[1])
                    n = sorted(points[("XN", pin)], key=lambda pt: pt[1])
                    self.assertEqual([y for _, y, _ in p], [y for _, y, _ in n])
                    self.assertEqual(len({x for x, _, _ in p}), 1)
                    self.assertEqual(len({x for x, _, _ in n}), 1)
                    # x_XP = -x_XN - width, the width more than none.
                    self.assertLess(p[0][0] + n[0][0], 0)
                    self.assertGreater(n[0][0], 0)
                    for (_, _, pw), (_, _, nw) in zip(p, n):
                        self.assertEqual(len(pw), len(nw))
                        for a, b in zip(sorted(pw.values()), sorted(nw.values())):
                            self.assertAlmostEqual(a, b, places=9)
                    for side, found in (("p", p), ("n", n)):
                        net = "vss" if pin == "vss" else pin + side
                        for _, _, weights in found:
                            if pin != "vss":
                                self.assertGreater(len(weights), 1, weights)
                            self.assertTrue(all(w > 0 for w in weights.values()))
                            self.assertAlmostEqual(sum(weights.values()), 1.0, places=9)
                            self.assertTrue(
                                all(
                                    node == net or node.startswith(net + ".")
                                    for node in weights
                                ),
                                weights,
                            )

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
