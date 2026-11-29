"""Tests golden.py: that the canonical form of what was drawn doesn't depend
on the order in which it was drawn, and that any change to it changes a
hash. How a golden file's entries are hashed, written, read, compared and
reported is golden/golden_tests.rs's, of the crate `golden`, which the
golden tests run; an entry's error is block_golden_test's."""

from __future__ import annotations

import random
import unittest
from collections.abc import Callable, Mapping, Sequence

from google.protobuf.descriptor import Descriptor, FieldDescriptor
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.cell import Cell, Pin
from ledare.layout.geometry import Rect
from ledare.layout.golden import golden

# A shape as (layer, rect, net), a pin as (net, layer, rect), and a
# placement of the child cell as (instance, x, y).
ShapeSpec = tuple[str, Rect, str]
PinSpec = tuple[str, str, Rect]
PlacementSpec = tuple[str, int, int]

# What the top cell draws: shapes and pins that differ from the first in one
# field each, each in another field, so that sorting has to look at every
# field.
SHAPES: list[ShapeSpec] = [
    ("m1", Rect(0, 0, 100, 50), "a"),
    ("m1", Rect(5, 0, 100, 50), "a"),
    ("m1", Rect(0, 5, 100, 50), "a"),
    ("m1", Rect(0, 0, 105, 50), "a"),
    ("m1", Rect(0, 0, 100, 55), "a"),
    ("m1", Rect(0, 0, 100, 50), "b"),
    ("m2", Rect(0, 0, 100, 50), "a"),
    ("nwell", Rect(-50, -50, 200, 200), ""),
]
PINS: list[PinSpec] = [
    ("a", "m1", Rect(0, 0, 20, 50)),
    ("a", "m1", Rect(5, 0, 20, 50)),
    ("a", "m1", Rect(0, 5, 20, 50)),
    ("a", "m1", Rect(0, 0, 25, 50)),
    ("a", "m1", Rect(0, 0, 20, 55)),
    ("a", "m2", Rect(0, 0, 20, 50)),
    ("b", "m1", Rect(0, 0, 20, 50)),
]
PLACEMENTS: list[PlacementSpec] = [("X1", 0, 1000), ("X2", 500, 0), ("X3", 500, 1000)]
DEVICES = {"M1": 2, "M2": 1, "R1": 4}


def _rect(rect: cell_pb2.Rect) -> tuple[int, int, int, int]:
    return (rect.x0, rect.y0, rect.x1, rect.y1)


def _child() -> Cell:
    child = Cell("child")
    child.add("m1", Rect(0, 0, 100, 50), "a")
    child.add("poly", Rect(40, -10, 60, 60), "g")
    child.pin("a", "m1", Rect(0, 0, 20, 50))
    child.freeze()
    return child


def _top(
    shapes: Sequence[ShapeSpec] = SHAPES,
    pins: Sequence[PinSpec] = PINS,
    placements: Sequence[PlacementSpec] = PLACEMENTS,
    child: Cell | None = None,
) -> Cell:
    """A top cell that draws `shapes`, `pins` and `placements` of `child`, in
    that order."""
    child = child or _child()
    top = Cell("top")
    for layer, rect, net in shapes:
        top.add(layer, rect, net)
    for name, x, y in placements:
        top.place(name, child).move(x, y)
    for net, layer, rect in pins:
        top.pin(net, layer, rect)
    top.freeze()
    return top


def _hashed(
    cell: Cell,
    devices: Mapping[str, int] = DEVICES,
    description: str = "plan",
) -> golden_pb2.Drawn:
    return golden.hashes(golden.cell_drawing(cell, devices, description))


def _shuffled(
    seed: int,
) -> tuple[list[ShapeSpec], list[PinSpec], list[PlacementSpec]]:
    """SHAPES, PINS and PLACEMENTS, each in a random order."""
    rng = random.Random(seed)
    shapes, pins, placements = list(SHAPES), list(PINS), list(PLACEMENTS)
    rng.shuffle(shapes)
    rng.shuffle(pins)
    rng.shuffle(placements)
    return shapes, pins, placements


class CanonicalFormTest(unittest.TestCase):
    def test_the_order_of_drawing_doesnt_matter(self) -> None:
        want = golden.cell_drawing(_top(), DEVICES, "plan")
        for seed in range(10):
            shapes, pins, placements = _shuffled(seed)
            cell = _top(shapes, pins, placements)
            devices = dict(reversed(DEVICES.items()))
            with self.subTest(seed=seed):
                self.assertEqual(golden.cell_drawing(cell, devices, "plan"), want)
                self.assertEqual(_hashed(cell, devices), _hashed(_top()))
        reversed_all = _top(SHAPES[::-1], PINS[::-1], PLACEMENTS[::-1])
        self.assertEqual(_hashed(reversed_all), _hashed(_top()))

    def test_the_canonical_form_is_sorted(self) -> None:
        drawing = golden.cell_drawing(_top(), DEVICES, "plan")
        self.assertEqual([c.name for c in drawing.cells], ["child", "top"])
        top = drawing.cells[1].geometry
        shapes = [(s.layer, s.net, *_rect(s.rect)) for s in top.shapes]
        self.assertEqual(shapes, sorted(shapes))
        self.assertEqual([p.name for p in top.placements], ["X1", "X2", "X3"])
        pins = [(p.net, p.layer, *_rect(p.rect)) for p in top.pins]
        self.assertEqual(pins, sorted(pins))
        self.assertEqual([d.device for d in drawing.devices], ["M1", "M2", "R1"])

    def test_dummies_are_sorted_and_hashed(self) -> None:
        """A cell's dummies are part of what was drawn, sorted by name, so
        that the order in which they were reported doesn't matter and a
        dummy reported otherwise changes the hash; a cell without them
        draws what it drew before cells reported them."""

        def reporting(*names: str) -> Cell:
            child = Cell("child")
            child.add("m1", Rect(0, 0, 100, 50), "a")
            for name in names:
                child.dummy(
                    circuit_pb2.Device(
                        name=name,
                        mosfet=circuit_pb2.Mosfet(d="a", g="g", s="a", b="g"),
                    )
                )
            child.freeze()
            return _top(child=child)

        drawing = golden.cell_drawing(reporting("dummy2", "dummy1"), DEVICES, "plan")
        child = drawing.cells[0].geometry
        self.assertEqual([d.name for d in child.dummies], ["dummy1", "dummy2"])
        self.assertEqual(
            _hashed(reporting("dummy2", "dummy1")),
            _hashed(reporting("dummy1", "dummy2")),
        )
        self.assertNotEqual(
            _hashed(reporting("dummy1")).sha256,
            _hashed(reporting("dummy1", "dummy2")).sha256,
        )
        plain = golden.cell_drawing(_top(), DEVICES, "plan")
        self.assertFalse(any(c.geometry.dummies for c in plain.cells))

    def test_the_pins_of_a_cell_drawn_elsewhere_are_sorted(self) -> None:
        def hashed(pins: Sequence[PinSpec]) -> golden_pb2.Drawn:
            child = Cell.from_gds(
                "child", b"GDS", [Pin(net, layer, rect) for net, layer, rect in pins]
            )
            return _hashed(_top(child=child))

        self.assertEqual(hashed(PINS[::-1]), hashed(PINS))
        self.assertEqual(hashed(PINS).pins, 2 * len(PINS))
        moved = [(PINS[0][0], PINS[0][1], Rect(5, 0, 25, 50)), *PINS[1:]]
        self.assertNotEqual(hashed(moved).sha256, hashed(PINS).sha256)

    def test_anything_drawn_otherwise_changes_the_drawings_hash(self) -> None:
        base = _hashed(_top())
        layer, rect, net = SHAPES[0]
        shape_moved = [(layer, Rect(0, 5, 100, 55), net), *SHAPES[1:]]
        other_net = [(layer, rect, "c"), *SHAPES[1:]]
        pin_moved = [(PINS[0][0], PINS[0][1], Rect(5, 0, 25, 50)), *PINS[1:]]
        placement_moved = [("X1", 0, 1005), *PLACEMENTS[1:]]
        changed = {
            "a shape one grid step up": _hashed(_top(shapes=shape_moved)),
            "a shape on another net": _hashed(_top(shapes=other_net)),
            "a pin one grid step right": _hashed(_top(pins=pin_moved)),
            "an instance one grid step up": _hashed(_top(placements=placement_moved)),
            "another count of fingers": _hashed(_top(), {**DEVICES, "M1": 4}),
        }
        for what, entry in changed.items():
            with self.subTest(what):
                self.assertNotEqual(entry.sha256, base.sha256)
                self.assertEqual(entry.description_sha256, base.description_sha256)


def _descriptor(message: type[Message]) -> Descriptor:
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return descriptor


# Geometry's fields, as its descriptor lists them: those added later too.
_GEOMETRY = _descriptor(cell_pb2.Geometry)


def _value(field: FieldDescriptor) -> object:
    """A value of scalar `field` other than its default."""
    if field.type == FieldDescriptor.TYPE_BOOL:
        return True
    if field.type == FieldDescriptor.TYPE_STRING:
        return "set"
    if field.type == FieldDescriptor.TYPE_BYTES:
        return b"set"
    if field.type in (FieldDescriptor.TYPE_FLOAT, FieldDescriptor.TYPE_DOUBLE):
        return 1.5
    return 1  # An integer, or an enum's first value but its default.


def _set(message: Message, field: FieldDescriptor) -> None:
    """Sets `field` of `message` to something other than its default: a
    repeated field to one element, an empty message if it is of messages."""
    if field.is_repeated:
        values = getattr(message, field.name)
        if field.message_type is not None:
            values.add()
        else:
            values.append(_value(field))
    elif field.message_type is not None:
        getattr(message, field.name).SetInParent()
    else:
        setattr(message, field.name, _value(field))


class WholeGeometryTest(unittest.TestCase):
    """The canonical form keeps every field of a cell's geometry but what
    drew its shapes, so that a change to any of them, also to one that
    the fill, the checks or the sign-off read rather than GDS, changes the
    drawing's hash and the other data's; a field added to Geometry later
    is kept too, with no change to golden.py."""

    def _hashed(
        self, edit: Callable[[cell_pb2.Geometry], object] = lambda g: None
    ) -> golden_pb2.Drawn:
        """The hashes of `_top()` and its child with `edit` made to the top
        cell's geometry before its canonical form is taken."""
        cells = [c.proto() for c in _top().cells().values()]
        top = next(c for c in cells if c.name == "top")
        edit(top.geometry)
        return golden.hashes(golden_pb2.Drawing(cells=golden.canonical_cells(cells)))

    def _assert_changes(
        self, before: golden_pb2.Drawn, after: golden_pb2.Drawn, changed: set[str]
    ) -> None:
        self.assertNotEqual(before.sha256, after.sha256)
        for part in ("pins", "shapes", "other"):
            with self.subTest(part=part):
                self.assertEqual(
                    getattr(before, f"{part}_sha256")
                    != getattr(after, f"{part}_sha256"),
                    part in changed,
                )

    def test_a_cell_drawn_top_to_bottom_changes_the_other_data(self) -> None:
        def drawn(top_to_bottom: bool) -> golden_pb2.Drawn:
            top = _top()
            top.top_to_bottom = top_to_bottom
            return golden.hashes(golden.cell_drawing(top, DEVICES, "plan"))

        self._assert_changes(drawn(False), drawn(True), {"other"})

    def test_the_records_that_the_checks_read_change_the_other_data(self) -> None:
        before = self._hashed()
        edits: dict[str, Callable[[cell_pb2.Geometry], object]] = {
            "a tap row": lambda g: g.tap_rows.add(
                tap=cell_pb2.Rect(x0=0, y0=0, x1=100, y1=50),
                contact_rows=1,
                rail_height_nm=50,
            ),
            "a G13 outcome": lambda g: g.g13_outcomes.add(
                line=cell_pb2.Shape(layer="m1", net="a"), reason="no room"
            ),
            "an open layer": lambda g: g.open_layers.add(layers=["m3"], why="over"),
            "an abutting edge": lambda g: g.abutting.append(circuit_pb2.Port.TOP),
        }
        for what, edit in edits.items():
            with self.subTest(what):
                self._assert_changes(before, self._hashed(edit), {"other"})

    def test_every_field_of_a_geometry_is_hashed(self) -> None:
        """Each field of Geometry, as its descriptor lists them, so also one
        added later: set, it changes the drawing's hash and the hashes of
        the parts that keep it, the other data's unless it is the shapes,
        the pins or the placements."""
        before = self._hashed()
        parts = {
            "shapes": {"shapes"},
            "pins": {"pins"},
            "placements": {"pins", "shapes"},
        }
        for field in _GEOMETRY.fields:
            with self.subTest(field.name):
                after = self._hashed(lambda g, f=field: _set(g, f))
                self._assert_changes(before, after, parts.get(field.name, {"other"}))

    def test_what_drew_a_shape_changes_nothing(self) -> None:
        def source(geometry: cell_pb2.Geometry) -> None:
            geometry.shapes[0].source = cell_pb2.Shape.BLOCK

        self.assertEqual(self._hashed(source), self._hashed())

    def test_a_relaxed_strip_changes_the_shapes(self) -> None:
        """GDS merges a net's metal on a layer where G13 added some, so a
        shape that G13 added draws differently from one drawn otherwise."""

        def relaxed(geometry: cell_pb2.Geometry) -> None:
            geometry.shapes[1].relaxed_strip = True

        self._assert_changes(self._hashed(), self._hashed(relaxed), {"shapes"})

    def test_the_fields_whose_order_means_nothing_are_sorted(self) -> None:
        def two(name: str, set_first: bool) -> golden_pb2.Drawn:
            """The hashes with two elements of field `name`, an empty one
            and one with its first field set, in either order."""

            def edit(geometry: cell_pb2.Geometry) -> None:
                values = getattr(geometry, name)
                first, second = values.add(), values.add()
                chosen = first if set_first else second
                _set(chosen, chosen.DESCRIPTOR.fields[0])

            return self._hashed(edit)

        for name in golden._SORTED:
            with self.subTest(name):
                field = _GEOMETRY.fields_by_name[name]
                self.assertTrue(field.is_repeated)
                self.assertEqual(two(name, True), two(name, False))
                self.assertNotEqual(two(name, True), self._hashed())

    def test_a_records_own_order_is_kept(self) -> None:
        """A transistor row's groups are left to right: the canonical form
        sorts the rows, not what is in them."""

        def row(*devices: str) -> Callable[[cell_pb2.Geometry], object]:
            return lambda g: g.transistor_rows.add(
                groups=[cell_pb2.RowGroup(device=d, fingers=2) for d in devices]
            )

        self.assertNotEqual(
            self._hashed(row("M1", "M2")).sha256, self._hashed(row("M2", "M1")).sha256
        )


if __name__ == "__main__":
    unittest.main()
