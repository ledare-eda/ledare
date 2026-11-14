"""Tests that the lowering's rows (`rows.Rows`) come back from their message
(rows/placed.proto) as they were, every field and every mapping's order:
on the rows that every picture fixture places, on both PDKs, and on rows
made by hand that hold what no fixture does (`rows_messages`); that a
message written by hand comes back to its bytes, and one that no rows give
is refused; and that the
rows that the placement's result gives the lowering are those that the
lowering's caller reads of the placement (`lowered.rows_of`)."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from types import MappingProxyType

from google.protobuf import text_format

from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.lowered import rows_of
from ic.ledare.layout.routing.lowering.rows import (
    Contact,
    Frame,
    Object,
    Row,
    Rows,
)
from ic.ledare.layout.routing.lowering.rows_messages import (
    message_of,
    rows_of_message,
)
from ic.ledare.layout.routing.pictures import fixture_goldens, ring_cases
from ic.ledare.layout.rows import placed_pb2
from ic.ledare.layout.rows.placed import (
    Apart,
    AtLeast,
    Reach,
    Stepped,
    StepReach,
    auto,
)
from ic.ledare.layout.taps.tap_distance_testing import fixture_pdk
from ic.ledare.pdk import pdk as pdks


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
        written = text_format.Parse(WRITTEN, placed_pb2.Rows())
        back = message_of(rows_of_message(written))
        self.assertEqual(back, written)
        self.assertEqual(
            back.SerializeToString(deterministic=True),
            written.SerializeToString(deterministic=True),
        )

    def test_what_no_rows_give_is_refused(self) -> None:
        def changed(change: Callable[[placed_pb2.Rows], object]) -> placed_pb2.Rows:
            found = text_format.Parse(WRITTEN, placed_pb2.Rows())
            change(found)
            return found

        def twice(field: str) -> Callable[[placed_pb2.Rows], object]:
            return lambda m: getattr(m, field).append(getattr(m, field)[0])

        cases: list[tuple[str, Callable[[placed_pb2.Rows], object], str]] = [
            ("gap", lambda m: m.stated[0].Clear(), "neither nm nor at_least"),
            ("frame gap", lambda m: m.frame_gaps[0].Clear(), "neither nm nor"),
            (
                "empty align",
                lambda m: (m.align.Clear(), m.align.SetInParent()),
                "align is set, but is neither",
            ),
            (
                "unspecified side",
                lambda m: setattr(m.align, "side", placed_pb2.Align.SIDE_UNSPECIFIED),
                "align: side 0 is neither top nor bottom",
            ),
            (
                "unspecified kind",
                lambda m: setattr(
                    m.rows[0].contacts[0], "kind", placed_pb2.Contact.KIND_UNSPECIFIED
                ),
                "contact 'upper.a.sd.0': kind 0 is none of a contact's",
            ),
            (
                "unspecified rail's kind",
                lambda m: setattr(
                    m.rows[0].rail, "kind", placed_pb2.Contact.KIND_UNSPECIFIED
                ),
                "contact 'upper.rail': kind 0",
            ),
            (
                "unknown role",
                lambda m: setattr(m.objects[0], "role", 9),
                "object 'row.upper': role 9 is none of an object's",
            ),
            (
                "owner past the shapes",
                lambda m: setattr(m.owners[0], "shape", len(m.shapes)),
                "owners: shape 3 of 3 shapes is none of them",
            ),
            (
                "owner before them",
                lambda m: setattr(m.owners[0], "shape", -1),
                "owners: shape -1 of 3",
            ),
            (
                "edges past the shapes",
                lambda m: setattr(m.edges[0], "shape", 7),
                "edges: shape 7 of 3",
            ),
            ("pin twice", twice("pins"), "pins: 'upper.a.sd.0' comes twice"),
            ("object twice", twice("objects"), "objects: 'row.upper' comes twice"),
            ("anchor twice", twice("anchors"), "anchors: 'row.upper' comes twice"),
            ("owner twice", twice("owners"), "owners: Shape"),
            ("edges twice", twice("edges"), "edges: Shape"),
            (
                "space twice",
                lambda m: m.objects[0].spaces.append(m.objects[0].spaces[0]),
                "object 'row.upper''s spaces: 'm4' comes twice",
            ),
            (
                "unknown source",
                lambda m: setattr(m.shapes[0], "source", 99),
                "shapes[0].source: unknown value 99",
            ),
            (
                "unknown source of a frame's shape",
                lambda m: setattr(m.frames[1].shapes[0], "source", 99),
                "frames[1].shapes[0].source: unknown value 99",
            ),
            (
                "unknown source of a pin",
                lambda m: setattr(m.pins[0].shape, "source", -1),
                "pins[0].shape.source: unknown value -1",
            ),
            (
                "unknown source of a contact",
                lambda m: setattr(m.rows[0].contacts[1].shape, "source", 3),
                "rows[0].contacts[1].shape.source: unknown value 3",
            ),
            (
                "unknown source of a rail",
                lambda m: setattr(m.rows[0].rail.shape, "source", 3),
                "rows[0].rail.shape.source: unknown value 3",
            ),
            (
                "empty shape",
                lambda m: setattr(m.shapes[2].rect, "x1", -100),
                "shapes[2].rect: empty rectangle",
            ),
            (
                "unset envelope",
                lambda m: m.rows[1].ClearField("envelope"),
                "rows[1].envelope: empty rectangle",
            ),
            (
                "empty region",
                lambda m: setattr(m.rows[0].contacts[0].region, "y1", 200),
                "rows[0].contacts[0].region: empty rectangle",
            ),
            (
                "empty frame extent",
                lambda m: setattr(m.frames[0].extent, "x0", 700),
                "frames[0].extent: empty rectangle",
            ),
            (
                "empty object",
                lambda m: m.objects[4].ClearField("rect"),
                "objects[4].rect: empty rectangle",
            ),
        ]
        for name, change, words in cases:
            with self.subTest(name):
                with self.assertRaises(ValueError) as refused:
                    rows_of_message(changed(change))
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


# The lowering's rows as a program of its own would read them from a file,
# written by hand: two rows of two frames, each field of each message set,
# none at its default where `message_of` sets it.
WRITTEN = """
rows {
  name: "upper"
  offset: 120
  envelope { x0: -500 y0: 100 x1: 500 y1: 900 }
  frame: "left"
  rail {
    name: "upper.rail"
    shape { layer: "m1" net: "vdd" rect { x0: -500 y0: 800 x1: 500 y1: 900 } }
    region { x0: -500 y0: 800 x1: 500 y1: 900 }
    kind: RAIL
  }
  contacts {
    name: "upper.a.sd.0"
    shape { layer: "m1" net: "a" rect { x0: -100 y0: 300 x1: 100 y1: 600 } }
    region { x0: -150 y0: 200 x1: 150 y1: 700 }
    kind: SD
    up: true
    matched: true
  }
  contacts {
    name: "upper.g.gate.1"
    shape { layer: "m1" net: "g" rect { x0: 200 y0: 100 x1: 400 y1: 200 } }
    region { x0: 200 y0: 100 x1: 400 y1: 250 }
    kind: GATE
    up: false
  }
}
rows {
  name: "cc"
  offset: -40
  envelope { x0: -3000 y0: -2000 x1: 3000 y1: 50 }
  frame: "right"
  contacts {
    name: "cc.C1.a"
    shape { layer: "m5" net: "x" rect { x0: -1000 y0: -1500 x1: 1000 y1: -100 } }
    region { x0: -1000 y0: -1500 x1: 1000 y1: -100 }
    kind: TERMINAL
  }
  clearance: 1200
}
frames {
  name: "left"
  rows: "upper"
  offset: -4000
  envelope { x0: -500 y0: 100 x1: 500 y1: 900 }
  extent { x0: -700 y0: 50 x1: 700 y1: 950 }
  shapes { layer: "nwell" rect { x0: -700 y0: 50 x1: 700 y1: 950 } }
}
frames {
  name: "right"
  rows: "cc"
  offset: 2500
  envelope { x0: -3000 y0: -2000 x1: 3000 y1: 50 }
  extent { x0: -3000 y0: -2000 x1: 3000 y1: 50 }
  shapes { layer: "m4" net: "x" rect { x0: -3000 y0: -2000 x1: 3000 y1: 50 } }
}
pins {
  name: "upper.a.sd.0"
  shape { layer: "m1" net: "a" rect { x0: -100 y0: 300 x1: 100 y1: 600 } }
}
pins {
  name: "upper.rail"
  shape { layer: "m1" net: "vdd" rect { x0: -500 y0: 800 x1: 500 y1: 900 } }
}
objects {
  name: "row.upper"
  rect { x0: -500 y0: 100 x1: 500 y1: 900 }
  layers: "m1"
  layers: "diff"
  spaces { layer: "m4" nm: 1200 }
  spaces { layer: "m3" nm: 0 }
  row: "upper"
  role: BOUND
}
objects {
  name: "native.upper.rail"
  rect { x0: -500 y0: 800 x1: 500 y1: 900 }
  row: "upper"
  role: RAIL
  net: "vdd"
}
objects {
  name: "metal.upper.a"
  rect { x0: -100 y0: 300 x1: 100 y1: 600 }
  row: "upper"
  role: METAL
  net: "a"
}
objects {
  name: "native.upper.a.sd.0"
  rect { x0: -150 y0: 200 x1: 150 y1: 700 }
  row: "upper"
  role: SUPPORT
  net: "a"
}
objects {
  name: "keep"
  rect { x0: 0 y0: 0 x1: 10 y1: 10 }
}
anchors { name: "row.upper" row: "upper" }
anchors { name: "upper.a.sd.0" row: "upper" }
owners { shape: 2 row: "upper" }
owners { shape: 0 row: "cc" }
edges {
  shape: 1
  bottom { row: "cc" above: -60 }
  top { row: "upper" above: 830 }
}
reaches { lower: "cc" upper: "upper" most: 15000 reason: "held" }
stepped {
  row: "upper"
  steps {
    limit: 15000
    reach { lower: "cc" upper: "upper" most: 14000 reason: "at 15 um" }
  }
  steps {
    limit: 20000
    reach { lower: "cc" upper: "upper" most: 19000 reason: "at 20 um" }
    apart { lower: "cc" upper: "upper" least: 1000 reason: "from the well" }
  }
}
least: 340
least: 0
stated { at_least: 0 }
stated { nm: 500 }
stated { at_least: 250 }
frame_gaps { nm: 0 }
align { rows { rows: "upper" rows: "cc" } }
shapes {
  layer: "m4"
  net: "x"
  rect { x0: -3000 y0: -2000 x1: 3000 y1: 50 }
  source: GENERATED
}
shapes { layer: "nwell" rect { x0: -700 y0: 50 x1: 700 y1: 950 } }
shapes {
  layer: "m1"
  net: "a"
  rect { x0: -100 y0: 300 x1: 100 y1: 600 }
  source: BLOCK
  relaxed_strip: true
}
"""


if __name__ == "__main__":
    unittest.main()
