# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows that the unit pairs' layout actions drew on (`pair_imaged_single`,
`pair_imaged` and `pair_half_turn`, whose script pairs the two rows by
`images`, and `pair_centroid`, whose script holds their gaps to the tie
equal by `alike` alone), on both PDKs: the two rows of units stand about
the tie with their bottom plates the plates' space, 1.2 um (MIMTM.1;
capm.2a and capm.2b), apart, no more, 0.41 um either side of the tie on
gf180mcuD and 0.44 um on sky130A. The bound between the two rows beyond the
tie is the lowering's, which splits it between the gaps that `alike` holds
equal, where a gap as placed held each at the whole bound's share of one
(decisions/routing.md, "A passive row's bound beyond its neighbour is the
lowering's, ...").

    tie_gaps_test <the rlocations of <fixture>_<pdk>_lowered>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.rows.placed_pb2 import Rows

_FIXTURES = ("pair_imaged_single", "pair_imaged", "pair_half_turn", "pair_centroid")

# The layer of each PDK's MIM capacitor's bottom plate
# (`Pdk.layout.capacitors`), and each gap to the tie.
_BOTTOM = {"gf180mcuD": "m4", "sky130A": "m3"}
_SIDE = {"gf180mcuD": 410, "sky130A": 440}


def _rows(fixture: str, pdk: str) -> Rows:
    """The rows that `fixture`'s layout action drew on, on `pdk`."""
    files = runfiles.Create()
    assert files is not None
    found = {
        p.name: p for p in (Path(str(files.Rlocation(path))) for path in sys.argv[1:])
    }
    name = f"{fixture}_{pdk}_layout_script_lowered_rows.binpb"
    return Rows.FromString(found[name].read_bytes())


class TieGapsTest(unittest.TestCase):
    def test_the_bottom_plates_stand_the_plates_space_apart(self) -> None:
        for fixture in _FIXTURES:
            for pdk, layer in _BOTTOM.items():
                with self.subTest(fixture=fixture, pdk=pdk):
                    rows = _rows(fixture, pdk)
                    rects: dict[str, list[tuple[int, int]]] = {"upper": [], "lower": []}
                    for owner in rows.owners:
                        shape = rows.shapes[owner.shape]
                        if owner.row in rects and shape.layer == layer:
                            rects[owner.row].append((shape.rect.y0, shape.rect.y1))
                    plates = min(y0 for y0, _ in rects["upper"]) - max(
                        y1 for _, y1 in rects["lower"]
                    )
                    self.assertEqual(plates, 1200)
                    by = {r.name: r.envelope for r in rows.rows}
                    gaps = (
                        by["upper"].y0 - by["tie"].y1,
                        by["tie"].y0 - by["lower"].y1,
                    )
                    self.assertEqual(gaps, (_SIDE[pdk], _SIDE[pdk]))


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
