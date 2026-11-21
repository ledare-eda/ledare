"""Tests that the lowering's rows (`rows.Rows`) come back from their message
(rows/placed.proto) as they were, every field and every mapping's order:
on the rows that every picture fixture places, on both PDKs, and on rows
made by hand that hold what no fixture does (`rows_messages`); that a
message written by hand (testdata/rows.txtpb) comes back to its bytes, and
that its edits that no rows give are refused (message_edits.py); and that
the rows that the placement's result gives the lowering are those that the
lowering's caller reads of the placement (`lowered.rows_of`)."""

from __future__ import annotations

import dataclasses
import unittest
from pathlib import Path
from types import MappingProxyType

from google.protobuf import text_format

from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing.lowered import rows_of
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
from ledare.layout.routing.pictures import fixture_goldens, ring_cases
from ledare.layout.rows import placed_pb2
from ledare.layout.rows.placed import (
    Apart,
    AtLeast,
    Reach,
    Stepped,
    StepReach,
    auto,
)
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.pdk import pdk as pdks

WRITTEN = Path(__file__).parent / "testdata" / "rows.txtpb"
CELLS = Path(__file__).parent / "testdata" / "cells.txtpb"
MIM_CELLS = Path(__file__).parent / "testdata" / "mim_cells.txtpb"


class RowsMessagesTest(unittest.TestCase):
    def assert_placed(self, native: NativeRows) -> None:
        """The rows that the placement gives the lowering (its result's
        `ledare.rows.Rows`) are the lowering's rows of its placement as the
        caller reads them (`lowered.rows_of`), and come back from their
        message as they were."""
        rows = rows_of(native)
        assert native.placed is not None
        self.assertEqual(
            native.placed.rows.SerializeToString(), message_of(rows).SerializeToString()
        )
        self.assert_round_trip(rows)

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

    def test_every_fixtures_rows(self) -> None:
        count = 0
        for pdk_name in fixture_goldens.PDKS:
            pdk = pdks.load(pdk_name)
            for family in fixture_goldens.FAMILIES:
                for fixture in fixture_goldens.fixtures(family):
                    drawn = (
                        fixture_pdk(pdk_name)
                        if fixture.at_fixture_tap_distance
                        else pdk
                    )
                    with self.subTest(pdk=pdk_name, fixture=fixture.name):
                        layout = Layout(fixture.block(drawn), drawn)
                        self.assert_placed(fixture.place(layout))
                        count += 1
            for name, case in ring_cases.CASES.items():
                if case.pdks and pdk_name not in case.pdks:
                    continue
                with self.subTest(pdk=pdk_name, fixture=f"rings {name}"):
                    layout = Layout(case.block(pdk), pdk)
                    self.assert_placed(case.place(layout))
                    count += 1
        self.assertGreater(count, 60)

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
        # after a quarter turn, which the contact says (`upright`), and
        # its cells' shapes on an open layer, objects of one layer with
        # spaces of their own.
        written = text_format.Parse(CELLS.read_text(), placed_pb2.Rows())
        back = message_of(rows_of_message(written))
        self.assertEqual(back, written)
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
        # back from the message as they were, and through the caller's copy
        # of the placement's contacts (`lowered.rows_of`).
        written = text_format.Parse(MIM_CELLS.read_text(), placed_pb2.Rows())
        rows = rows_of_message(written)
        back = message_of(rows)
        self.assertEqual(back, written)
        self.assertEqual(
            [(c.name, [cut for cut, _ in c.no_cuts]) for c in rows.rows[0].contacts],
            [("caps.X1.t", ["via4"]), ("caps.X1.b", ["via3"])],
        )
        # The lowering's caller copies them from the placement's contacts.
        pdk = pdks.load("sky130A")
        fixture = next(fixture_goldens.fixtures(fixture_goldens.FAMILIES[0]))
        drawn = fixture_pdk("sky130A") if fixture.at_fixture_tap_distance else pdk
        native = fixture.place(Layout(fixture.block(drawn), drawn))
        row = native.rows[0]
        refusing = dataclasses.replace(row.contacts[0], no_cuts=(("via2", "why"),))
        edited = dataclasses.replace(
            native,
            rows=(
                dataclasses.replace(row, contacts=(refusing, *row.contacts[1:])),
                *native.rows[1:],
            ),
        )
        copied = rows_of(edited)
        self.assertEqual(copied.rows[0].contacts[0].no_cuts, (("via2", "why"),))
        back = rows_of_message(message_of(copied)).rows[0].contacts[0]
        self.assertEqual(back.no_cuts, (("via2", "why"),))

    def test_the_snapshot_keeps_whether_a_rail_stands_upright(self) -> None:
        # The lowering's caller copies each contact of the placement's rows
        # into its own (`lowered.rows_of`): a row's contact made a cell's
        # rail pin standing upright keeps `upright` through the copy and
        # through its message, which no fixture's rows hold.
        pdk = pdks.load("sky130A")
        fixture = next(fixture_goldens.fixtures(fixture_goldens.FAMILIES[0]))
        drawn = fixture_pdk("sky130A") if fixture.at_fixture_tap_distance else pdk
        native = fixture.place(Layout(fixture.block(drawn), drawn))
        row = native.rows[0]
        rail = dataclasses.replace(row.contacts[0], kind="rail", up=None, upright=True)
        edited = dataclasses.replace(
            native,
            rows=(
                dataclasses.replace(row, contacts=(rail, *row.contacts[1:])),
                *native.rows[1:],
            ),
        )
        copied = rows_of(edited).rows[0].contacts[0]
        self.assertEqual(
            (copied.name, copied.kind, copied.upright), (rail.name, "rail", True)
        )
        back = rows_of_message(message_of(rows_of(edited))).rows[0].contacts[0]
        self.assertTrue(back.upright)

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
