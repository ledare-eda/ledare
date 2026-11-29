# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The inspection (ledare/layout/routing/inspection.py) of what the drawing
program drew of the assisted pair, assisted_pair.stk, on each process: the
lowering's Drawn and the rows that it drew on, as its layout action wrote
them (``--drawn`` and ``--lowered-rows``), of the schematic's circuit that
it drew. Each net of the pair is its
mate's image across the pair's axis, with nothing left over, and the
inspection leaves what it reads as it was; and each route's area is the
union of the rows' shapes and the lowering's of its net, the rows adding to
some route's.

Usage: inspection_test.py <the rlocations of each process's
assisted_pair_<pdk>_lowered, its Drawn, its lowered rows and its circuit>
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit.circuit_pb2 import Package
from ledare.layout.geometry import Rect
from ledare.layout.routing import inspection_pb2
from ledare.layout.routing.inspection import Frame, difference, inspect
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.messages import drawn_of_message, message_of
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.rows.placed_pb2 import Rows
from ledare.schematic.schematic import Block

PDKS = ("gf180mcuD", "sky130A")


def _built(pdk: str) -> tuple[Block, Drawn, Rows]:
    """What the layout action of the pair on `pdk` drew: the schematic that
    it drew, its lowering's Drawn and the rows that it drew on."""
    files = runfiles.Create()
    assert files is not None
    found = {
        p.name: p for p in (Path(str(files.Rlocation(path))) for path in sys.argv[1:])
    }
    prefix = f"assisted_pair_{pdk}_"
    circuit = Package.FromString(found[prefix + "circuit.binpb"].read_bytes())
    drawn = found[prefix + "stick_drawn.binpb"].read_bytes()
    return (
        Block.of_package(circuit),
        drawn_of_message(lowering_pb2.Drawn.FromString(drawn)),
        Rows.FromString(found[prefix + "stick_lowered_rows.binpb"].read_bytes()),
    )


def _inspected(
    block: Block, drawn: Drawn, rows: Rows, net: str
) -> inspection_pb2.Inspection:
    """`net` and its mate compared across the pair's axis, x = 0, on m1, m2
    and via1 within 1 um."""
    return inspect(
        block,
        drawn,
        rows,
        net=net,
        frame=Frame("mirror_x", 0, 0),
        layers=("m1", "m2", "via1"),
        radius_nm=1000,
    )


def _read(drawn: Drawn, rows: Rows) -> tuple[bytes, bytes]:
    """What the inspection reads, as bytes: the drawing's message and the
    rows'; a snapshot that the values passed on can't change."""
    return (
        message_of(drawn).SerializeToString(deterministic=True),
        rows.SerializeToString(deterministic=True),
    )


class InspectionTest(unittest.TestCase):
    def test_each_net_is_its_mates_image_and_what_is_read_is_kept(self) -> None:
        for pdk in PDKS:
            block, drawn, rows = _built(pdk)
            before = _read(drawn, rows)
            for net in ("ina", "outa"):
                report = _inspected(block, drawn, rows, net)
                self.assertFalse(report.unmapped_nets, (pdk, net))
                self.assertFalse(
                    any(c.differences for c in report.comparisons), (pdk, net)
                )
                restored = text_format.Parse(
                    text_format.MessageToString(report), inspection_pb2.Inspection()
                )
                self.assertEqual(report, restored)
            self.assertEqual(_read(drawn, rows), before)

    def test_the_rows_shapes_are_in_each_routes_union(self) -> None:
        # Each route's area on a layer is the union's of the rows' shapes
        # of its net there, from their message, and of what the lowering
        # drew of it; and the rows' add to some route's, so that rows that
        # the inspection dropped would show.
        for pdk in PDKS:
            block, drawn, rows = _built(pdk)
            added = 0
            for net in ("ina", "outa"):
                for c in _inspected(block, drawn, rows, net).comparisons:
                    if c.role != c.ROUTE:
                        continue
                    own = [
                        Rect.of(s.rect)
                        for s in rows.shapes
                        if s.net == c.net and s.layer == c.layer
                    ]
                    drew = [
                        s.rect
                        for _, s in drawn.shapes
                        if s.net == c.net and s.layer == c.layer
                    ]
                    whole = sum(r.area for r in difference([*own, *drew]))
                    self.assertEqual(c.area_nm2, whole, (pdk, net, c.layer))
                    if whole > sum(r.area for r in difference(drew)):
                        added += 1
            self.assertGreater(added, 0, pdk)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
