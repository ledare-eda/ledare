# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows that `beside`'s layout action drew on, on each process that it
draws on: its two frames' axes, the middles of the transistors' tie,
`ground`, and of the capacitors', `tie`, which the strap between them
aligns, stand at one height, and each frame's rows stand mirrored about its
own: `rail_u`'s rail and `rail_l`'s, both their edges, and M1's row's
contacts and M2's, about `ground`'s; C1's and C2's top plates' terminals,
both their edges, about `tie`'s. So two frames that are no images of one
axis fail here, not in the extraction's symmetry test. And the two top
plates stand within 20 um, the lowest matching level's proximity, which
their one `exclude_fill` lets them: their terminals', over the plates, do.

    axes_test <the rlocations of beside_<pdk>_lowered, for each process>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.rows.placed_pb2 import Rows

_PDKS = ("gf180mcuD", "sky130A")


def _rows(pdk: str) -> Rows:
    """The rows that `beside`'s layout action drew on, on `pdk`."""
    files = runfiles.Create()
    assert files is not None
    found = {
        p.name: p for p in (Path(str(files.Rlocation(path))) for path in sys.argv[1:])
    }
    name = f"beside_{pdk}_stick_lowered_rows.binpb"
    return Rows.FromString(found[name].read_bytes())


class AxesTest(unittest.TestCase):
    def test_the_frames_axes_stand_at_one_height(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                rows = {row.name: row for row in _rows(pdk).rows}

                def rail(name: str) -> tuple[int, int]:
                    rect = rows[name].rail.shape.rect
                    return rect.y0, rect.y1

                def terminal(row: str, name: str) -> tuple[int, int]:
                    (rect,) = [
                        c.shape.rect for c in rows[row].contacts if c.name == name
                    ]
                    return rect.y0, rect.y1

                # Twice each axis's height, the sum of its rail's edges.
                ground, tie = sum(rail("ground")), sum(rail("tie"))
                self.assertEqual(ground, tie)
                upper, lower = rail("rail_u"), rail("rail_l")
                self.assertEqual(upper[0] + lower[1], ground)
                self.assertEqual(upper[1] + lower[0], ground)

                # M1's row's contacts, each reflected about the axis, are
                # M2's, by their heights.
                def heights(row: str) -> list[tuple[int, int]]:
                    return sorted(
                        (c.shape.rect.y0, c.shape.rect.y1) for c in rows[row].contacts
                    )

                m1, m2 = heights("upper"), heights("lower")
                self.assertTrue(m1)
                self.assertEqual(
                    sorted((ground - y1, ground - y0) for y0, y1 in m1), m2
                )
                c1, c2 = terminal("c1", "c1.C1.a"), terminal("c2", "c2.C2.a")
                self.assertEqual(c1[0] + c2[1], tie)
                self.assertEqual(c1[1] + c2[0], tie)
                # Each row where its frame draws it: above its axis, or below.
                self.assertGreater(2 * upper[0], ground)
                self.assertLess(2 * lower[1], ground)
                self.assertGreater(2 * c1[0], tie)
                self.assertLess(2 * c2[1], tie)
                # The top plates enclose their terminals, so stand nearer.
                self.assertLess(c1[0] - c2[1], 20_000)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
