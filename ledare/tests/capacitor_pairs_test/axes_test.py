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
Their bottom plates stand the plates' space, 1.2 um (MIMTM.1; capm.2a and
capm.2b), apart, no more: the bound between the two capacitors beyond the
tie is the lowering's, split evenly between their gaps to the tie, which
the frame's statement holds equal, where a gap as placed held each at the
whole bound's share of one (decisions/routing.md, "A passive row's bound
beyond its neighbour is the lowering's, ...").

And of `one_frame`, C1 over M1 over a tie over M2 over C2 in one frame
under one `mirror_y`: on gf180mcuD the capacitors' fill exclusions stand
DE.4's 20 um apart, no more, the bound's slack split evenly between C1's
and C2's own gaps to the transistors' rails, and the gaps between the
transistors' rows and their rails what the routing alone asks, as with no
bound: 0.9 um from each rail and 1.355 um from the tie, where the slack
once stood between the transistors.

    axes_test <the rlocations of <block>_<pdk>_lowered, for beside and
               one_frame, for each process>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.routing.lowering.lowering_pb2 import Drawn
from ledare.layout.rows.placed_pb2 import Rows

_PDKS = ("gf180mcuD", "sky130A")


# The layer of each PDK's MIM capacitor's bottom plate, and of the fill
# exclusion that gf180mcuD draws over it (`Pdk.layout.capacitors`,
# `fill_exclusion`).
_BOTTOM = {"gf180mcuD": "m4", "sky130A": "m3"}
_FILL_EXCLUSION = "ndmy"


def _rows(pdk: str, block: str = "beside") -> Rows:
    """The rows that `block`'s layout action drew on, on `pdk`."""
    files = runfiles.Create()
    assert files is not None
    found = {
        p.name: p for p in (Path(str(files.Rlocation(path))) for path in sys.argv[1:])
    }
    name = f"{block}_{pdk}_stick_lowered_rows.binpb"
    return Rows.FromString(found[name].read_bytes())


def _drawn(pdk: str, block: str) -> Drawn:
    """What `block`'s layout action's lowering drew, on `pdk`."""
    files = runfiles.Create()
    assert files is not None
    found = {
        p.name: p for p in (Path(str(files.Rlocation(path))) for path in sys.argv[1:])
    }
    return Drawn.FromString(found[f"{block}_{pdk}_stick_drawn.binpb"].read_bytes())


def _apart(rows: Rows, upper: str, lower: str, layer: str) -> int:
    """How far `upper`'s shapes on `layer` stand above `lower`'s, the
    lowest of the one's less the highest of the other's, nm."""
    rects: dict[str, list[tuple[int, int]]] = {upper: [], lower: []}
    for owner in rows.owners:
        shape = rows.shapes[owner.shape]
        if owner.row in rects and shape.layer == layer:
            rects[owner.row].append((shape.rect.y0, shape.rect.y1))
    assert rects[upper] and rects[lower], (upper, lower, layer)
    return min(y0 for y0, _ in rects[upper]) - max(y1 for _, y1 in rects[lower])


def _gaps(rows: Rows) -> dict[str, int]:
    """Each gap between two neighbouring rows of one frame, by the upper's
    and the lower's names, from the lower's envelope's top to the upper's
    bottom, nm."""
    return {
        f"{a.name}-{b.name}": a.envelope.y0 - b.envelope.y1
        for a, b in zip(rows.rows, rows.rows[1:])
        if a.frame == b.frame
    }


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

    def test_the_bottom_plates_stand_the_plates_space_apart(self) -> None:
        for pdk, side in (("gf180mcuD", 410), ("sky130A", 440)):
            with self.subTest(pdk=pdk):
                rows = _rows(pdk)
                self.assertEqual(_apart(rows, "c1", "c2", _BOTTOM[pdk]), 1200)
                gaps = _gaps(rows)
                self.assertEqual((gaps["c1-tie"], gaps["tie-c2"]), (side, side))

    def test_one_frames_capacitors_take_their_bounds_slack(self) -> None:
        rows = _rows("gf180mcuD", "one_frame")
        self.assertEqual(_apart(rows, "c1", "c2", _FILL_EXCLUSION), 20_000)
        gaps = _gaps(rows)
        self.assertEqual(gaps["c1-rail_u"], gaps["rail_l-c2"])
        self.assertGreater(gaps["c1-rail_u"], 0)
        self.assertEqual(
            [
                gaps[g]
                for g in (
                    "rail_u-upper",
                    "upper-ground",
                    "ground-lower",
                    "lower-rail_l",
                )
            ],
            [900, 1355, 1355, 900],
        )
        # The objective's level of the rows between the capacitors' bound,
        # as the drawing reports it: from rail_l's offset to rail_u's.
        offsets = {r.name: r.offset for r in rows.rows}
        self.assertEqual(
            list(_drawn("gf180mcuD", "one_frame").objective.rows_between),
            [offsets["rail_u"] - offsets["rail_l"]],
        )
        # A thin tie alone between beside's capacitors: no level.
        self.assertEqual(list(_drawn("gf180mcuD", "beside").objective.rows_between), [])


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
