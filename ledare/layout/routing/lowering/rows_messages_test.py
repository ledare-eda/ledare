# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that the lowering's rows (`rows.Rows`) come back from their message
(rows/placed.proto) as they were, every field and every mapping's order,
on rows made by hand that hold what no case does (`rows_messages`; the rows
that every case on Stick places are the cases' messages_test's,
ledare/layout/stick/cases); that a message written by hand
(testdata/rows.txtpb) comes back to its bytes; and that its edits that no
rows give are refused (message_edits.py)."""

from __future__ import annotations

import unittest
from pathlib import Path
from types import MappingProxyType

from google.protobuf import text_format

from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.routing.lowering import message_edits
from ledare.layout.routing.lowering.rows import (
    Contact,
    Frame,
    Object,
    Row,
    Rows,
)
from ledare.layout.routing.lowering.rows_messages import (
    message_of,
    rows_of_message,
)
from ledare.layout.rows import placed_pb2
from ledare.layout.rows.placed import (
    Apart,
    AtLeast,
    Reach,
    Stepped,
    StepReach,
    auto,
)

WRITTEN = Path(__file__).parent / "testdata" / "rows.txtpb"
CELLS = Path(__file__).parent / "testdata" / "cells.txtpb"
MIM_CELLS = Path(__file__).parent / "testdata" / "mim_cells.txtpb"


class RowsMessagesTest(unittest.TestCase):
    def assert_round_trip(self, rows: Rows) -> None:
        message = message_of(rows)
        back = rows_of_message(placed_pb2.Rows.FromString(message.SerializeToString()))
        self.assertEqual(back, rows)
        for field in ("pins", "objects", "anchors", "owners", "edges"):
            ours, theirs = getattr(back, field), getattr(rows, field)
            self.assertEqual(list(ours.items()), list(theirs.items()), field)
            self.assertEqual(
                [getattr(k, "source", None) for k in ours],
                [getattr(k, "source", None) for k in theirs],
                field,
            )
        for name, o in rows.objects.items():
            self.assertEqual(list(back.objects[name].spaces), list(o.spaces), name)
        self.assertEqual(
            message_of(back).SerializeToString(), message.SerializeToString()
        )

    def test_what_no_fixture_holds(self) -> None:
        def shape(y: int, source: int = cell_pb2.Shape.UNKNOWN) -> Shape:
            return Shape("m1", Rect(0, y, 10, y + 10), "a", source)

        twice = shape(0, cell_pb2.Shape.GENERATED)
        contact = Contact("c", shape(20), Rect(0, 0, 5, 5), "sd", False, True)
        rail = Contact(
            "r", shape(40, cell_pb2.Shape.BLOCK), Rect(1, 2, 3, 4), "rail", None
        )
        reach = Reach("low", "up", 15000, "why")
        for align in (None, "top", "bottom", ("a", "b")):
            rows = Rows(
                rows=(
                    Row("up", -5, Rect(-1, -2, 3, 4), "f", rail, (contact,), 0),
                    Row("low", 0, Rect(0, 0, 1, 1), "g", None, (), 300),
                ),
                frames=(
                    Frame(
                        "f", ("up",), 7, Rect(0, 0, 1, 1), Rect(0, 0, 2, 2), (twice,)
                    ),
                ),
                pins=MappingProxyType({"z": shape(60), "a": twice}),
                objects=MappingProxyType(
                    {
                        "z": Object(Rect(0, 0, 1, 1), ("m2", "m1"), {"m3": 5, "m2": 0}),
                        "a": Object(Rect(0, 0, 1, 1), (), {}, "up", "metal", "n"),
                    }
                ),
                anchors=MappingProxyType({"z": "up", "a": "low"}),
                # Keyed by a shape that equals one of another source, which
                # its index names apart from it.
                owners=MappingProxyType(
                    {shape(40, cell_pb2.Shape.BLOCK): "up", twice: "low"}
                ),
                edges=MappingProxyType({shape(20): (("up", -3), ("low", 9))}),
                reaches=(reach,),
                stepped=(
                    Stepped(
                        "up",
                        (
                            StepReach(15000, reach, ()),
                            StepReach(20000, reach, (Apart("low", "up", 1000, "w"),)),
                        ),
                    ),
                ),
                least=(5, 0),
                beyond=(Apart("low", "up", 2000, "the plates' space"),),
                stated=(auto, AtLeast(500), 0, 700),
                frame_gaps=(AtLeast(3),),
                align=align,
                shapes=(
                    twice,
                    shape(20),
                    shape(40),
                    shape(40, cell_pb2.Shape.BLOCK),
                    twice,
                ),
            )
            with self.subTest(align=align):
                self.assert_round_trip(rows)

    def test_a_written_message_comes_back_to_its_bytes(self) -> None:
        # A message that no `message_of` wrote, as a program of the
        # lowering's reads one from a file: every field, each kind of gap,
        # a contact up, down and of no escape, an object of each role, and
        # shapes of each source.
        written = _written()
        back = message_of(rows_of_message(written))
        self.assertEqual(back, written)
        self.assertEqual(
            back.SerializeToString(deterministic=True),
            written.SerializeToString(deterministic=True),
        )

    def test_a_written_row_of_cells_comes_back_to_its_bytes(self) -> None:
        # A row of cells written by hand (testdata/cells.txtpb): its
        # cells' pins as contacts, a rail lying across and one upright
        # after a quarter turn, which the contact says (`upright`), its
        # cells' shapes on a routing metal, objects of one layer with spaces
        # of their own; but its bound's cells' boxes (`Object.cells`), which
        # the layout view draws and the lowering doesn't read.
        written = text_format.Parse(CELLS.read_text(), placed_pb2.Rows())
        back = message_of(rows_of_message(written))
        expected = placed_pb2.Rows()
        expected.CopyFrom(written)
        for o in expected.objects:
            del o.cells[:]
        self.assertEqual(back, expected)
        self.assertEqual([len(o.cells) for o in written.objects if o.cells], [2])
        self.assertEqual(
            [(c.name, c.upright) for c in rows_of_message(written).rows[0].contacts],
            [
                ("cells.X1.a", False),
                ("cells.X1.vss", False),
                ("cells.X2.a", False),
                ("cells.X2.vss", True),
            ],
        )

    def test_a_written_row_of_cells_keeps_the_cuts_that_its_pins_refuse(
        self,
    ) -> None:
        # A row of MIM cells written by hand (testdata/mim_cells.txtpb): its
        # pins' contacts refuse cuts, each with why (`no_cuts`), which come
        # back from the message as they were.
        written = text_format.Parse(MIM_CELLS.read_text(), placed_pb2.Rows())
        rows = rows_of_message(written)
        back = message_of(rows)
        self.assertEqual(back, written)
        self.assertEqual(
            [(c.name, [cut for cut, _ in c.no_cuts]) for c in rows.rows[0].contacts],
            [("caps.X1.t", ["via4"]), ("caps.X1.b", ["via3"])],
        )

    def test_what_no_rows_give_is_refused(self) -> None:
        for name, change, words in message_edits.rows_refused():
            with self.subTest(name):
                found = _written()
                change(found)
                with self.assertRaises(ValueError) as refused:
                    rows_of_message(found)
                self.assertIn(words, str(refused.exception))

    def test_a_keyed_shape_that_isnt_drawn(self) -> None:
        drawn = Shape("m1", Rect(0, 0, 1, 1), "a")
        rows = Rows(
            rows=(),
            frames=(),
            pins=MappingProxyType({}),
            objects=MappingProxyType({}),
            anchors=MappingProxyType({}),
            owners=MappingProxyType({Shape("m2", Rect(0, 0, 1, 1), "a"): "r"}),
            edges=MappingProxyType({}),
            reaches=(),
            stepped=(),
            least=(),
            stated=(),
            frame_gaps=(),
            align=None,
            shapes=(drawn,),
        )
        with self.assertRaisesRegex(ValueError, "none of the rows' shapes"):
            message_of(rows)


def _written() -> placed_pb2.Rows:
    """The lowering's rows as a program of its own would read them from a
    file, written by hand (testdata/rows.txtpb): two rows of two frames,
    each field of each message set, none at its default where `message_of`
    sets it."""
    return text_format.Parse(WRITTEN.read_text(), placed_pb2.Rows())


if __name__ == "__main__":
    unittest.main()
