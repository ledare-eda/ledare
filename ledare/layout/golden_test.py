"""Tests golden.py: that the canonical form of what was drawn doesn't depend
on the order in which it was drawn and that any change to it changes a
hash, what a failing test says about each kind of change, and how a test
runs, fails and writes its golden file."""

from __future__ import annotations

import contextlib
import hashlib
import io
import os
import random
import tempfile
import unittest
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from unittest import mock

from google.protobuf import text_format
from google.protobuf.descriptor import Descriptor, FieldDescriptor
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, golden, golden_pb2
from ledare.layout.cell import Cell, Pin, Shape
from ledare.layout.geometry import Rect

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
    completed: Sequence[str] = (),
) -> golden_pb2.Golden:
    return golden.golden(
        golden.drawn("x", golden.cell_drawing(cell, devices, description, completed))
    )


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
            _hashed(reporting("dummy1")).drawn.sha256,
            _hashed(reporting("dummy1", "dummy2")).drawn.sha256,
        )
        plain = golden.cell_drawing(_top(), DEVICES, "plan")
        self.assertFalse(any(c.geometry.dummies for c in plain.cells))

    def test_rows_drawn_on_their_own_dont_depend_on_the_order(self) -> None:
        def hashed(
            shapes: Sequence[ShapeSpec], pins: Sequence[PinSpec]
        ) -> golden_pb2.Golden:
            drawing = golden.shapes_drawing(
                [Shape(layer, rect, net) for layer, rect, net in shapes],
                [Pin(net, layer, rect) for net, layer, rect in pins],
                DEVICES,
                Rect(-50, -50, 200, 200),
                "plan",
            )
            self.assertEqual([c.name for c in drawing.cells], [""])
            return golden.golden(golden.drawn("x", drawing))

        want = hashed(SHAPES, PINS)
        self.assertEqual((want.drawn.shapes, want.drawn.pins), (len(SHAPES), len(PINS)))
        for seed in range(10):
            shapes, pins, _ = _shuffled(seed)
            self.assertEqual(hashed(shapes, pins), want)
        moved = [(SHAPES[0][0], Rect(5, 0, 105, 50), SHAPES[0][2]), *SHAPES[1:]]
        self.assertNotEqual(hashed(moved, PINS).drawn.sha256, want.drawn.sha256)
        pin_moved = [(PINS[0][0], PINS[0][1], Rect(5, 0, 25, 50)), *PINS[1:]]
        self.assertNotEqual(hashed(SHAPES, pin_moved).drawn.sha256, want.drawn.sha256)
        other_net = [("c", PINS[0][1], PINS[0][2]), *PINS[1:]]
        self.assertNotEqual(hashed(SHAPES, other_net).drawn.sha256, want.drawn.sha256)

    def test_the_dummies_that_rows_drawn_on_their_own_report(self) -> None:
        """Rows drawn on their own with the dummies that they report, named
        in turn as `Layout.finish` names them: a dummy of another size
        changes the hash, and rows without dummies draw what they drew
        before the dummies were hashed."""

        def hashed(*dummies: circuit_pb2.Mosfet) -> golden_pb2.Golden:
            drawing = golden.shapes_drawing(
                [Shape(layer, rect, net) for layer, rect, net in SHAPES],
                [Pin(net, layer, rect) for net, layer, rect in PINS],
                DEVICES,
                Rect(-50, -50, 200, 200),
                "plan",
                dummies,
            )
            geometry = drawing.cells[0].geometry
            self.assertEqual(
                [d.name for d in geometry.dummies],
                [f"dummy{k}" for k in range(1, len(dummies) + 1)],
            )
            return golden.golden(golden.drawn("x", drawing))

        def dummy(fingers: int) -> circuit_pb2.Mosfet:
            return circuit_pb2.Mosfet(d="a", g="b", s="a", b="b", fingers=fingers)

        plain = golden.shapes_drawing(
            [Shape(layer, rect, net) for layer, rect, net in SHAPES],
            [Pin(net, layer, rect) for net, layer, rect in PINS],
            DEVICES,
            Rect(-50, -50, 200, 200),
            "plan",
        )
        self.assertEqual(hashed(), golden.golden(golden.drawn("x", plain)))
        self.assertNotEqual(hashed(dummy(1)).drawn.sha256, hashed().drawn.sha256)
        self.assertNotEqual(
            hashed(dummy(1)).drawn.sha256, hashed(dummy(2)).drawn.sha256
        )

    def test_the_pins_of_a_cell_drawn_elsewhere_are_sorted(self) -> None:
        def hashed(pins: Sequence[PinSpec]) -> golden_pb2.Golden:
            child = Cell.from_gds(
                "child", b"GDS", [Pin(net, layer, rect) for net, layer, rect in pins]
            )
            return _hashed(_top(child=child))

        self.assertEqual(hashed(PINS[::-1]), hashed(PINS))
        self.assertEqual(hashed(PINS).drawn.pins, 2 * len(PINS))
        moved = [(PINS[0][0], PINS[0][1], Rect(5, 0, 25, 50)), *PINS[1:]]
        self.assertNotEqual(hashed(moved).drawn.sha256, hashed(PINS).drawn.sha256)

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
                self.assertNotEqual(entry.drawn.sha256, base.drawn.sha256)
                self.assertEqual(
                    entry.drawn.description_sha256, base.drawn.description_sha256
                )

    def test_the_description_is_hashed_apart(self) -> None:
        base = _hashed(_top())
        reworded = _hashed(_top(), description="the plan")
        self.assertEqual(reworded.drawn.sha256, base.drawn.sha256)
        self.assertNotEqual(
            reworded.drawn.description_sha256, base.drawn.description_sha256
        )
        self.assertEqual(_hashed(_top(), description="").drawn.description_sha256, "")
        self.assertEqual(
            golden.differences([base], [reworded]),
            ["x: only the description differs, not the drawing"],
        )

    def test_the_orders_that_draw_completed_are_hashed_apart(self) -> None:
        """They are counted and hashed apart from what was drawn, sorted, so
        that the order in which draw added them doesn't matter; an entry
        whose draw completed none has neither."""
        base = _hashed(_top())
        orders = ["a left of b (on m2)", "c below d"]
        completed = _hashed(_top(), completed=orders)
        self.assertEqual(completed.drawn.sha256, base.drawn.sha256)
        self.assertEqual(completed.drawn.completed, 2)
        self.assertNotEqual(completed.drawn.completed_sha256, "")
        self.assertEqual(
            _hashed(_top(), completed=orders[::-1]).drawn.completed_sha256,
            completed.drawn.completed_sha256,
        )
        self.assertFalse(base.drawn.HasField("completed"))
        self.assertEqual(base.drawn.completed_sha256, "")
        drawing = golden.cell_drawing(_top(), DEVICES, "plan", orders[::-1])
        self.assertEqual(list(drawing.completed), orders)
        self.assertIn('completed: "a left of b (on m2)"\n', golden.dumped(drawing))
        self.assertEqual(
            golden.differences([base], [completed]),
            ["x: only the orders that draw completed differ (0 -> 2), not the drawing"],
        )

    def test_facts(self) -> None:
        drawn = _hashed(_top()).drawn
        # The child is counted once, though placed three times.
        self.assertEqual(drawn.shapes, len(SHAPES) + 2)
        self.assertEqual(drawn.pins, len(PINS) + 1)
        self.assertEqual(drawn.cells, 2)
        top = _top()
        self.assertEqual(drawn.bbox.x1, top.bbox.x1 / 1000)
        self.assertEqual(drawn.bbox.y1, top.bbox.y1 / 1000)

    def test_an_entry_that_cant_be_drawn_keeps_its_error(self) -> None:
        entry = golden.golden(golden.failed("x", ValueError("no room")))
        self.assertEqual(entry.error, "ValueError: no room")
        self.assertFalse(entry.HasField("drawn"))

    def test_an_errors_source_line_isnt_kept(self) -> None:
        entry = golden.golden(
            golden.failed("x", ValueError("strongarm_layout.py:128: no room"))
        )
        self.assertEqual(entry.error, "ValueError: strongarm_layout.py: no room")
        for text, recorded in [
            ("ota_layout.py:24, item 3: no room", "ota_layout.py, item 3: no room"),
            ("a/b.py:12: x", "a/b.py: x"),
            ("no room", "no room"),
        ]:
            entry = golden.golden(golden.failed("x", ValueError(text)))
            self.assertEqual(entry.error, f"ValueError: {recorded}")

    def test_moving_a_schematic_files_lines_leaves_its_error_alike(self) -> None:
        # A drawn schematic's `require` whose `why` is two paragraphs, as its
        # front end renders it, and the same `require` lines below it in
        # another file: the golden's error keeps every line of the message
        # and neither the place nor the file's line and carets.
        before = _error(_DECLARE, "require_why_paragraphs.schi")
        after = _error(_DECLARE, "require_why_paragraphs_moved.schi")
        self.assertEqual(
            before,
            "ValueError: require_why_paragraphs.schi: this `require` fails, "
            "where p().copies = 3: A copy beyond three.\n\nThe fourth carries "
            "the tail, which golden_test reads in two places.",
        )
        self.assertEqual(after.replace("_moved", ""), before)
        # Several diagnostics, each of one line.
        self.assertEqual(
            _error(_DECLARE, "require_fails.schi").split("\n"),
            [
                "ValueError: require_fails.schi: this `require` fails, where "
                "p().width = 4000 and p().fingers = 3: the width splits into "
                "whole fingers",
                "require_fails.schi: this `require` fails, where p().copies = 0: "
                "copies, and doubled",
                "require_fails.schi: this `require` fails, where p().copies = 0: "
                "a copy at least",
            ],
        )

    def test_a_scripts_error_keeps_its_calls_without_their_places(self) -> None:
        # A script's `fail` of two paragraphs and its call, as its host
        # renders them, and the same at other lines and columns.
        before = _error(_SCRIPT, "fail_paragraphs.schi.star")
        after = _error(_SCRIPT, "fail_paragraphs_moved.schi.star")
        self.assertEqual(
            before,
            "ValueError: fail_paragraphs.schi.star: fail: the reference current is "
            "-0.99999 A, and no current is.\n\nA bias needs one.\n"
            "fail_paragraphs.schi.star: called here",
        )
        self.assertEqual(after.replace("_moved", ""), before)
        # A place that no line and carets follow keeps its file alone.
        entry = golden.golden(
            golden.failed("x", ValueError("blocks/x/x.schi:3:7: no room"))
        )
        self.assertEqual(entry.error, "ValueError: blocks/x/x.schi: no room")

    def test_a_scripts_row_source_keeps_its_file_alone(self) -> None:
        # A row's source in a procedural layout is its file and its word's
        # line, with no column, which a rows' error names after the host's
        # place: a comment added above the rows changes neither.
        def recorded(line: int, column: int) -> str:
            return golden.golden(
                golden.failed(
                    "x",
                    ValueError(
                        f"blocks/x/x.stk.star:{line}:{column}: x.stk.star:{line}:"
                        ' row("M1 | M2", sd="up", name="pair"): M1 has 3 fingers\n'
                        f'    row("pair", "M1 | M2", sd = "up"),\n'
                        f"    {'^' * 34}"
                    ),
                )
            ).error

        self.assertEqual(
            recorded(12, 5),
            "ValueError: blocks/x/x.stk.star: x.stk.star:"
            ' row("M1 | M2", sd="up", name="pair"): M1 has 3 fingers',
        )
        self.assertEqual(recorded(14, 5), recorded(12, 5))
        # Its number alone, after a file of neither kind, stays.
        entry = golden.golden(golden.failed("x", ValueError("a.stk:12: no")))
        self.assertEqual(entry.error, "ValueError: a.stk:12: no")


# The golden files of the schematic front ends' fixtures, by the environment
# variable that names each's rlocation: what the front ends render of each.
_DECLARE = "DECLARE_FIXTURES_GOLDEN"
_SCRIPT = "SCRIPT_FIXTURES_GOLDEN"


def _error(variable: str, fixture: str) -> str:
    """What a golden entry records of the errors that the golden file named
    by `variable` holds of `fixture`, rendered by its front end."""
    files = runfiles.Create()
    located = files.Rlocation(os.environ[variable]) if files is not None else None
    assert located is not None, f"{variable} is not in the runfiles"
    text = Path(located).read_text()
    header = f"\n== {fixture}\n"
    start = text.index(header) + len(header)
    end = text.find("\n== ", start)
    rendered = text[start : end if end >= 0 else len(text)].rstrip("\n")
    return golden.golden(golden.failed("x", ValueError(rendered))).error


class ComponentHashesTest(unittest.TestCase):
    def _drawing(self) -> golden_pb2.Drawing:
        return golden.cell_drawing(_top(), DEVICES, "plan", ["a below b"])

    def _hashed(self, drawing: golden_pb2.Drawing) -> golden_pb2.Golden:
        return golden.golden(golden.drawn("x", drawing))

    def _assert_components(
        self,
        before: golden_pb2.Drawing,
        after: golden_pb2.Drawing,
        changed: set[str],
    ) -> None:
        old, new = self._hashed(before), self._hashed(after)
        self.assertNotEqual(old.drawn.sha256, new.drawn.sha256)
        for part in ("pins", "shapes", "other"):
            with self.subTest(part=part):
                a = getattr(old.drawn, f"{part}_sha256")
                b = getattr(new.drawn, f"{part}_sha256")
                self.assertEqual(len(a), 64)
                self.assertEqual(a != b, part in changed)

    def test_the_complete_hash_is_preserved_byte_for_byte(self) -> None:
        drawing = self._drawing()
        before = golden_pb2.Drawing()
        before.CopyFrom(drawing)
        before.ClearField("description")
        before.ClearField("completed")
        self.assertEqual(
            self._hashed(drawing).drawn.sha256,
            hashlib.sha256(before.SerializeToString(deterministic=True)).hexdigest(),
        )
        self.assertEqual(drawing, self._drawing())  # Hashing mutates nothing.

    def test_each_pin_field_in_child_or_parent_changes_only_pins(self) -> None:
        before = self._drawing()
        for cell in range(2):
            for field, value in (("net", "other"), ("layer", "m3")):
                after = self._drawing()
                setattr(after.cells[cell].geometry.pins[0], field, value)
                self._assert_components(before, after, {"pins"})
            for field in ("x0", "y0", "x1", "y1"):
                after = self._drawing()
                rect = after.cells[cell].geometry.pins[0].rect
                setattr(rect, field, getattr(rect, field) + 5)
                self._assert_components(before, after, {"pins"})
        self.assertEqual(
            golden.differences([self._hashed(before)], [self._hashed(after)]),
            ["x: only pins differ"],
        )

    def test_shape_changes_are_separate_from_pins_and_other_data(self) -> None:
        before = self._drawing()
        for field, value in (("layer", "m3"), ("net", "other")):
            after = self._drawing()
            setattr(after.cells[0].geometry.shapes[0], field, value)
            self._assert_components(before, after, {"shapes"})
        for field in ("x0", "y0", "x1", "y1"):
            after = self._drawing()
            rect = after.cells[0].geometry.shapes[0].rect
            setattr(rect, field, getattr(rect, field) + 5)
            self._assert_components(before, after, {"shapes"})
        self.assertEqual(
            golden.differences([self._hashed(before)], [self._hashed(after)]),
            ["x: only shapes/geometry differ"],
        )

    def test_all_placement_transforms_affect_both_pins_and_shapes(self) -> None:
        before = self._drawing()
        for field, value in (
            ("x", 5),
            ("y", 5),
            ("rotation", 90),
            ("mirror", True),
            ("cell", "another_child"),
        ):
            with self.subTest(field=field):
                after = self._drawing()
                setattr(after.cells[1].geometry.placements[0], field, value)
                self._assert_components(before, after, {"pins", "shapes"})
                self.assertEqual(
                    golden.differences([self._hashed(before)], [self._hashed(after)]),
                    ["x: pins and shapes/geometry differ"],
                )

    def test_external_gds_and_declared_pins_are_both_covered(self) -> None:
        external = Cell.from_gds("child", b"GDS", [Pin(*PINS[0])])
        before = golden.cell_drawing(_top(child=external), DEVICES, "plan")
        for field, value in (("gds", b"other GDS"), ("cell", "other_cell")):
            after = golden_pb2.Drawing()
            after.CopyFrom(before)
            setattr(after.cells[0].external_gds, field, value)
            self._assert_components(before, after, {"shapes"})
        after.CopyFrom(before)
        after.cells[0].external_gds.pins[0].rect.x0 += 5
        self._assert_components(before, after, {"pins"})

    def test_device_counts_dummies_and_bbox_remain_covered_as_other_data(self) -> None:
        before = self._drawing()
        after = self._drawing()
        after.devices[0].count += 1
        self._assert_components(before, after, {"other"})
        self.assertEqual(
            golden.differences([self._hashed(before)], [self._hashed(after)]),
            ["x: only other drawing data differ"],
        )
        after = self._drawing()
        after.cells[0].geometry.dummies.add(name="dummy1", mosfet=circuit_pb2.Mosfet())
        self._assert_components(before, after, {"other"})
        after = self._drawing()
        after.bbox.x0 -= 5
        self._assert_components(before, after, {"other"})

    def test_description_and_completed_orders_do_not_affect_components(self) -> None:
        before = self._drawing()
        after = self._drawing()
        after.description = "reworded"
        after.completed.append("c left of d")
        a, b = self._hashed(before).drawn, self._hashed(after).drawn
        self.assertEqual(a.sha256, b.sha256)
        for part in ("pins", "shapes", "other"):
            self.assertEqual(getattr(a, f"{part}_sha256"), getattr(b, f"{part}_sha256"))
        self.assertNotEqual(a.description_sha256, b.description_sha256)
        self.assertNotEqual(a.completed_sha256, b.completed_sha256)

    def test_old_goldens_need_explicit_migration_without_claiming_drawing_changes(
        self,
    ) -> None:
        new = self._hashed(self._drawing())
        old = golden_pb2.Golden()
        old.CopyFrom(new)
        for field in ("pins_sha256", "shapes_sha256", "other_sha256"):
            old.drawn.ClearField(field)
        self.assertEqual(old.drawn.sha256, new.drawn.sha256)
        self.assertEqual(
            golden.differences([old], [new]),
            ["x: component hashes missing or added: update the golden file"],
        )
        new.drawn.sha256 = "changed too"
        self.assertEqual(
            golden.differences([old], [new]),
            [
                "x: the drawing differs; component hashes missing or added: "
                "update the golden file"
            ],
        )

    def test_the_whole_hash_still_fails_if_component_hashes_are_identical(self) -> None:
        old = self._hashed(self._drawing())
        new = self._hashed(self._drawing())
        new.drawn.sha256 = "changed"
        self.assertEqual(
            golden.differences([old], [new]),
            ["x: the drawing differs, its facts don't"],
        )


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
        drawing = golden_pb2.Drawing(cells=golden.canonical_cells(cells))
        return golden.golden(golden.drawn("x", drawing)).drawn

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
            return golden.golden(
                golden.drawn("x", golden.cell_drawing(top, DEVICES, "plan"))
            ).drawn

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


def _drawn(
    name: str,
    sha256: str = "aa",
    shapes: int = 3,
    x1: float = 1.0,
    description: str = "dd",
    completed: tuple[int, str] = (2, "cc"),
) -> golden_pb2.Golden:
    return golden_pb2.Golden(
        name=name,
        drawn=golden_pb2.Drawn(
            sha256=sha256,
            shapes=shapes,
            pins=1,
            cells=1,
            bbox=golden_pb2.BoxUm(x0=0, y0=0, x1=x1, y1=2),
            description_sha256=description,
            completed=completed[0],
            completed_sha256=completed[1],
        ),
    )


def _failed(name: str, error: str) -> golden_pb2.Golden:
    return golden_pb2.Golden(name=name, error=error)


class DifferencesTest(unittest.TestCase):
    def test_the_same_entries_dont_differ(self) -> None:
        entries = [_drawn("a"), _failed("b", "ValueError: no")]
        self.assertEqual(golden.differences(entries, list(entries)), [])

    def test_new_and_removed_entries(self) -> None:
        self.assertEqual(
            golden.differences(
                [_drawn("a"), _drawn("b")], [_drawn("a"), _failed("c", "E: no")]
            ),
            ["c: new, fails: E: no", "b: no longer drawn"],
        )
        self.assertEqual(
            golden.differences([], [_drawn("a")]),
            ["a: new, 3 shapes, (0, 0) to (1, 2) um"],
        )

    def test_entries_in_another_order(self) -> None:
        self.assertEqual(
            golden.differences([_drawn("a"), _drawn("b")], [_drawn("b"), _drawn("a")]),
            ["the entries are in another order"],
        )

    def test_only_new_and_changed_entries_are_counted(self) -> None:
        old = [_drawn("a"), _drawn("b"), _drawn("c")]
        self.assertEqual(golden.changed(old, [_drawn("a"), _drawn("b")]), 0)
        self.assertEqual(golden.changed(old, old[::-1]), 0)
        self.assertEqual(golden.changed(old, [_drawn("a", "bb"), _drawn("d")]), 2)

    def test_the_tally_counts_entries_no_longer_drawn_apart(self) -> None:
        old = [_drawn("a"), _drawn("b"), _drawn("c")]
        self.assertEqual(golden.tally(old, old), "0 of 3 entries new or changed")
        self.assertEqual(
            golden.tally(old, [_drawn("a"), _drawn("b")]),
            "0 of 2 entries new or changed, 1 no longer drawn",
        )
        self.assertEqual(
            golden.tally(old, [_drawn("a", "bb"), _drawn("d")]),
            "2 of 2 entries new or changed, 2 no longer drawn",
        )

    def test_names_repeated_in_the_golden_file(self) -> None:
        self.assertEqual(
            golden.differences([_drawn("a"), _drawn("a")], [_drawn("a")]),
            ["a: more than once in the golden file"],
        )

    def test_the_tally_names_only_drawings_that_started_failing(self) -> None:
        old = [
            _drawn("a"),
            _failed("b", "E: old"),
            _drawn("c"),
            _drawn("removed"),
            _failed("fixed", "E: old"),
        ]
        new = [
            _failed("a", "E: new"),
            _failed("b", "E: changed"),
            _failed("c", "E: new"),
            _failed("added", "E: new"),
            _drawn("fixed"),
        ]
        self.assertEqual(
            golden.tally(old, new),
            "5 of 5 entries new or changed, 2 stopped drawing (a, c), "
            "1 no longer drawn",
        )

    def test_changed_facts(self) -> None:
        self.assertEqual(
            golden.differences([_drawn("a")], [_drawn("a", "bb", shapes=4, x1=1.5)]),
            ["a: shapes 3 -> 4; bbox (0, 0) to (1, 2) um -> (0, 0) to (1.5, 2) um"],
        )

    def test_a_drawing_that_differs_with_the_same_facts(self) -> None:
        self.assertEqual(
            golden.differences([_drawn("a")], [_drawn("a", "bb")]),
            ["a: the drawing differs, its facts don't"],
        )
        self.assertEqual(
            golden.differences([_drawn("a")], [_drawn("a", "bb", description="ee")]),
            ["a: the drawing differs, its facts don't; the description differs too"],
        )
        self.assertEqual(
            golden.differences([_drawn("a")], [_drawn("a", description="ee")]),
            ["a: only the description differs, not the drawing"],
        )

    def test_orders_that_draw_completed_otherwise(self) -> None:
        """Their number, where it changed, beside what else did."""
        for new, said in (
            (
                _drawn("a", completed=(3, "ee")),
                "only the orders that draw completed differ (2 -> 3), not the drawing",
            ),
            (
                _drawn("a", completed=(2, "ee")),
                "only the orders that draw completed differ, not the drawing",
            ),
            (
                _drawn("a", "bb", completed=(3, "ee")),
                "the drawing differs, its facts don't; the orders that draw "
                "completed differ too (2 -> 3)",
            ),
            (
                _drawn("a", description="ee", completed=(3, "ee")),
                "only the description and the orders that draw completed "
                "differ (2 -> 3), not the drawing",
            ),
        ):
            with self.subTest(said):
                self.assertEqual(
                    golden.differences([_drawn("a")], [new]), [f"a: {said}"]
                )

    def test_drawn_and_failing(self) -> None:
        self.assertEqual(
            golden.differences([_drawn("a")], [_failed("a", "E: no\nmore")]),
            [
                "a: drawn before (3 shapes, (0, 0) to (1, 2) um), "
                "now fails: E: no\\nmore"
            ],
        )
        self.assertEqual(
            golden.differences([_failed("a", "E: no")], [_drawn("a")]),
            ["a: failed before (E: no), now drawn: 3 shapes, (0, 0) to (1, 2) um"],
        )

    def test_an_error_of_finish_shows_what_is_wrong(self) -> None:
        # Layout.finish puts only the cell's name on the first line.
        error = (
            "LayoutError: ota_1:\n  x and y are shorted: m3 (0, 1)-(2, 3) "
            "touches m3 (2, 1)-(4, 3)\n\nRows:\n" + "a plan\n" * 40
        )
        shown = (
            "LayoutError: ota_1:\\n  x and y are shorted: m3 (0, 1)-(2, 3) "
            "touches m3 (2, 1)-(4, 3)\\n\\nRows:\\n" + "a plan\\n" * 40
        )[:157] + "..."
        self.assertEqual(
            golden.differences([_drawn("a")], [_failed("a", error)]),
            [f"a: drawn before (3 shapes, (0, 0) to (1, 2) um), now fails: {shown}"],
        )
        self.assertEqual(
            golden.differences([], [_failed("a", error)]), [f"a: new, fails: {shown}"]
        )
        (found,) = golden.differences([_failed("a", error)], [_drawn("a")])
        self.assertIn(f"failed before ({shown})", found)
        other = error.replace("x and y", "x and z")
        (found,) = golden.differences([_failed("a", error)], [_failed("a", other)])
        self.assertEqual(
            found,
            f"a: another error: {shown.replace('x and y', 'x and z')} (was: {shown})",
        )

    def test_another_error(self) -> None:
        self.assertEqual(
            golden.differences([_failed("a", "E: no")], [_failed("a", "E: yes")]),
            ["a: another error: E: yes (was: E: no)"],
        )

    def test_another_error_past_what_is_shown(self) -> None:
        start = "E: " + "x" * 200
        (found,) = golden.differences(
            [_failed("a", start + " of transistors")],
            [_failed("a", start + " of the transistors")],
        )
        self.assertEqual(
            found,
            "a: another error, alike in its first 208 characters: "
            f"...{'x' * 35} of the transistors (was: ...{'x' * 35} of transistors)",
        )

    def test_another_error_after_its_first_line(self) -> None:
        (found,) = golden.differences(
            [_failed("a", "E: no\nfirst\nsecond")],
            [_failed("a", "E: no\nfirst\nthird")],
        )
        self.assertEqual(
            found,
            "a: another error: E: no\\nfirst\\nthird (was: E: no\\nfirst\\nsecond)",
        )

    def test_another_error_past_what_is_shown_after_line_breaks(self) -> None:
        start = "E: no\n" + "x" * 200
        (found,) = golden.differences(
            [_failed("a", start + "\nsecond")], [_failed("a", start + "\nthird")]
        )
        self.assertEqual(
            found,
            "a: another error, alike in its first 207 characters: "
            f"...{'x' * 39}\\nthird (was: ...{'x' * 39}\\nsecond)",
        )

    def test_long_first_lines_are_shortened(self) -> None:
        old, new = "E: " + "x" * 300, "F: " + "x" * 300
        (found,) = golden.differences([_failed("a", old)], [_failed("a", new)])
        self.assertEqual(
            found, f"a: another error: {new[:157]}... (was: {old[:157]}...)"
        )


SOURCE = "blocks/x/x_layout_golden.txtpb"
TARGET = "//blocks/x:x_layout_golden"


def _entries(width: int = 100) -> list[golden.Entry]:
    cell = _top(shapes=[("m1", Rect(0, 0, width, 50), "a")], pins=[], placements=[])
    return [
        golden.drawn("gf180mcuD", golden.cell_drawing(cell, {"M1": 1}, "plan")),
        golden.failed("gf180mcuD M1 fingers+1", ValueError("odd")),
        golden.drawn("sky130A", golden.cell_drawing(cell, {}, "")),
    ]


class ShardTest(unittest.TestCase):
    def test_reads_bazel_coordinates_and_acknowledges_sharding(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            status = Path(directory) / "shard_status"
            with mock.patch.dict(
                os.environ,
                {
                    "TEST_TOTAL_SHARDS": "3",
                    "TEST_SHARD_INDEX": "1",
                    "TEST_SHARD_STATUS_FILE": str(status),
                },
            ):
                shard = golden.Shard.from_env()
            self.assertTrue(status.is_file())
            self.assertEqual(list(shard.select(range(8))), [1, 4, 7])

    def test_without_bazel_coordinates_selects_every_entry(self) -> None:
        with mock.patch.dict(os.environ, clear=True):
            self.assertEqual(golden.Shard.from_env(), golden.Shard())
        self.assertEqual(list(golden.Shard().select(range(4))), [0, 1, 2, 3])

    def test_rejects_invalid_coordinates(self) -> None:
        for count, index in ((0, 0), (2, -1), (2, 2)):
            with self.subTest(count=count, index=index):
                with self.assertRaisesRegex(ValueError, "invalid test shard"):
                    golden.Shard(count, index)


class TextTest(unittest.TestCase):
    def test_entries_follow_the_header_after_a_blank_line(self) -> None:
        content = golden.text([golden.golden(e) for e in _entries()], TARGET)
        header, rest = content.split("\n\n", 1)
        self.assertTrue(all(line.startswith("#") for line in header.splitlines()))
        self.assertTrue(rest.startswith("entries {"))
        self.assertTrue(content.endswith("}\n"))
        self.assertEqual(golden.parse(content), [golden.golden(e) for e in _entries()])

    def test_without_entries_ends_in_one_newline(self) -> None:
        content = golden.text([], TARGET)
        self.assertTrue(content.endswith(".md.\n"))
        self.assertNotIn("\n\n", content)
        self.assertEqual(golden.parse(content), [])


class RunTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        environment = self.enterContext(mock.patch.dict(os.environ))
        for variable in (
            "BUILD_WORKSPACE_DIRECTORY",
            "BUILD_WORKING_DIRECTORY",
            "TEST_UNDECLARED_OUTPUTS_DIR",
        ):
            environment.pop(variable, None)

    def _golden_file(self, entries: Sequence[golden.Entry]) -> str:
        path = self.directory / "golden.txtpb"
        path.write_text(golden.text([golden.golden(e) for e in entries], TARGET))
        return f"--golden={path}"

    def _conflicted(self) -> str:
        """A golden file with the conflict markers of a merge in it."""
        path = self.directory / "conflicted.txtpb"
        ours = golden.text([golden.golden(e) for e in _entries()], TARGET)
        theirs = golden.text([golden.golden(e) for e in _entries(105)], TARGET)
        path.write_text(f"<<<<<<< ours\n{ours}=======\n{theirs}>>>>>>> theirs\n")
        return f"--golden={path}"

    def _run(
        self,
        entries: Sequence[golden.Entry],
        *argv: str,
        shard: golden.Shard = golden.Shard(),
    ) -> tuple[int, str]:
        args = golden.parser().parse_args(
            [f"--source={SOURCE}", f"--target={TARGET}", *argv]
        )
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = golden.run(args, entries, shard=shard)
        return status, out.getvalue()

    def test_the_same_entries_pass(self) -> None:
        status, out = self._run(_entries(), self._golden_file(_entries()))
        self.assertEqual(status, 0)
        self.assertEqual(out, f"3 entries, as in {SOURCE}\n")

    def test_shards_compare_only_their_entries_and_allow_empty_shards(self) -> None:
        entries = _entries()
        golden_file = self._golden_file(entries)
        for index in range(4):
            shard = golden.Shard(4, index)
            selected = list(shard.select(entries))
            status, _ = self._run(selected, golden_file, shard=shard)
            with self.subTest(index=index):
                self.assertEqual(status, 0)

    def test_shards_preserve_entry_changes_and_inventory_checks(self) -> None:
        before = _entries()
        golden_file = self._golden_file(before)
        variants = (
            _entries(105),
            before + [golden.failed("new", ValueError("new"))],
            before[:2],
            before[::-1],
            [before[0], before[0], before[2]],
        )
        for after in variants:
            statuses = []
            for index in range(2):
                shard = golden.Shard(2, index)
                status, _ = self._run(
                    list(shard.select(after)), golden_file, shard=shard
                )
                statuses.append(status)
            with self.subTest(names=[entry.name for entry in after]):
                self.assertIn(1, statuses)

    def test_shards_do_not_hide_duplicates_in_the_golden_file(self) -> None:
        entries = _entries()
        golden_file = self._golden_file([entries[0], entries[1], entries[0]])
        status, out = self._run(
            [entries[0], entries[2]], golden_file, shard=golden.Shard(2, 0)
        )
        self.assertEqual(status, 1)
        self.assertIn("more than once in the golden file", out)

    def test_shards_label_partial_outputs_and_use_the_shards_path(self) -> None:
        outputs = self.directory / "outputs"
        outputs.mkdir()
        os.environ["TEST_UNDECLARED_OUTPUTS_DIR"] = str(outputs)
        selected = _entries(105)[::2]
        status, out = self._run(
            selected, self._golden_file(_entries()), shard=golden.Shard(2, 0)
        )
        self.assertEqual(status, 1)
        file = "x_layout_golden.shard_1_of_2.txtpb"
        self.assertIn("This shard's partial golden file", out)
        self.assertIn(
            f"bazel-testlogs/blocks/x/x_layout_golden/shard_1_of_2/test.outputs/{file}",
            out,
        )
        # `bazel run` refuses a sharded test unless it runs unsharded.
        unsharded = f"bazel run --test_sharding_strategy=disabled {TARGET}"
        self.assertIn(f"{unsharded} -- --dump=<directory>", out)
        self.assertIn(f"{unsharded} -- --update", out)
        self.assertEqual(
            golden.parse((outputs / file).read_text()),
            [golden.golden(entry) for entry in selected],
        )

    def test_sharded_update_cannot_overwrite_the_complete_golden_file(self) -> None:
        os.environ["BUILD_WORKSPACE_DIRECTORY"] = str(self.directory)
        source = self.directory / SOURCE
        source.parent.mkdir(parents=True)
        source.write_text("complete golden file")
        status, out = self._run(_entries()[::2], "--update", shard=golden.Shard(2, 0))
        self.assertEqual(status, 2)
        self.assertIn("--update needs every entry", out)
        self.assertEqual(source.read_text(), "complete golden file")

    def test_without_a_golden_file_it_fails_and_says_how_to_write_one(self) -> None:
        status, out = self._run(_entries())
        self.assertEqual(status, 1)
        self.assertIn(f"{SOURCE} doesn't exist yet: create it with", out)
        self.assertIn(f"bazel run {TARGET} -- --update", out)

    def test_a_change_fails_names_the_entry_and_writes_the_new_file(self) -> None:
        outputs = self.directory / "outputs"
        outputs.mkdir()
        os.environ["TEST_UNDECLARED_OUTPUTS_DIR"] = str(outputs)
        status, out = self._run(_entries(105), self._golden_file(_entries()))
        self.assertEqual(status, 1)
        self.assertIn(
            f"{SOURCE} differs from what was drawn (2 of 3 entries new or changed):",
            out,
        )
        self.assertIn("  gf180mcuD: bbox", out)
        self.assertIn("  sky130A: bbox", out)
        self.assertIn(
            "bazel-testlogs/blocks/x/x_layout_golden/test.outputs/"
            "x_layout_golden.txtpb",
            out,
        )
        written = golden.parse((outputs / "x_layout_golden.txtpb").read_text())
        self.assertEqual(written, [golden.golden(e) for e in _entries(105)])

    def test_entries_no_longer_drawn_or_in_another_order_fail(self) -> None:
        golden_file = self._golden_file(_entries())
        status, out = self._run(_entries()[:2], golden_file)
        self.assertEqual(status, 1)
        self.assertIn(
            f"{SOURCE} differs from what was drawn "
            "(0 of 2 entries new or changed, 1 no longer drawn):\n"
            "  sky130A: no longer drawn\n",
            out,
        )
        status, out = self._run(_entries()[::-1], golden_file)
        self.assertEqual(status, 1)
        self.assertIn(
            f"{SOURCE} differs from what was drawn (0 of 3 entries new or changed):\n"
            "  the entries are in another order\n",
            out,
        )

    def test_update_writes_the_golden_file_into_the_source_tree(self) -> None:
        os.environ["BUILD_WORKSPACE_DIRECTORY"] = str(self.directory)
        status, out = self._run(_entries(), "--update")
        self.assertEqual((status, out), (0, f"Wrote {SOURCE}: 3 entries\n"))
        content = (self.directory / SOURCE).read_text()
        self.assertEqual(golden.parse(content), [golden.golden(e) for e in _entries()])
        self.assertEqual(content.count("\nentries {"), 3)
        self.assertIn(f"#   {TARGET}\n", content)
        status, out = self._run(
            _entries(105), self._golden_file(_entries()), "--update"
        )
        self.assertEqual(status, 0)
        self.assertIn(f"Wrote {SOURCE}: 2 of 3 entries new or changed\n", out)

    def test_update_appends_the_path_it_wrote_to_the_written_file(self) -> None:
        os.environ["BUILD_WORKSPACE_DIRECTORY"] = str(self.directory)
        written = self.directory / "written"
        written.write_text("other.txtpb\n")
        status, _ = self._run(_entries(), "--update", f"--written={written}")
        self.assertEqual(status, 0)
        self.assertEqual(written.read_text(), f"other.txtpb\n{SOURCE}\n")

    def test_update_writes_a_golden_file_it_cant_parse_anew(self) -> None:
        os.environ["BUILD_WORKSPACE_DIRECTORY"] = str(self.directory)
        (self.directory / SOURCE).parent.mkdir(parents=True)
        status, out = self._run(_entries(), self._conflicted(), "--update")
        self.assertEqual(status, 0)
        self.assertIn(f"{SOURCE} can't be parsed: ", out)
        self.assertIn(f"\nWrote {SOURCE} anew: 3 entries\n", out)
        content = (self.directory / SOURCE).read_text()
        self.assertEqual(golden.parse(content), [golden.golden(e) for e in _entries()])

    def test_a_golden_file_it_cant_parse_fails_and_says_how_to_write_it(self) -> None:
        outputs = self.directory / "outputs"
        outputs.mkdir()
        os.environ["TEST_UNDECLARED_OUTPUTS_DIR"] = str(outputs)
        status, out = self._run(_entries(), self._conflicted())
        self.assertEqual(status, 1)
        self.assertIn(f"{SOURCE} can't be parsed: ", out)
        self.assertIn("\nIf a merge left conflicts in it, write it anew with\n", out)
        self.assertIn(f"bazel run {TARGET} -- --update", out)
        written = golden.parse((outputs / "x_layout_golden.txtpb").read_text())
        self.assertEqual(written, [golden.golden(e) for e in _entries()])

    def test_update_needs_bazel_run(self) -> None:
        status, out = self._run(_entries(), "--update")
        self.assertEqual(status, 2)
        self.assertIn("bazel run", out)

    def test_entries_must_have_unique_names(self) -> None:
        entries = _entries()
        with self.assertRaisesRegex(ValueError, "more than once: sky130A"):
            self._run([*entries, entries[2]])

    def test_dump_writes_each_drawn_entrys_drawing(self) -> None:
        os.environ["BUILD_WORKING_DIRECTORY"] = str(self.directory)
        status, out = self._run(_entries(), "--dump=drawings")
        self.assertEqual(status, 1)
        self.assertIn("Wrote the Drawings of 2 entries to", out)
        files = sorted(p.name for p in (self.directory / "drawings").iterdir())
        self.assertEqual(files, ["gf180mcuD.txtpb", "sky130A.txtpb"])
        content = (self.directory / "drawings" / "gf180mcuD.txtpb").read_text()
        drawing = _entries()[0].drawing
        assert drawing is not None
        self.assertEqual(text_format.Parse(content, golden_pb2.Drawing()), drawing)

    def test_a_dumped_drawing_has_a_line_per_shape(self) -> None:
        drawing = golden.cell_drawing(_top(), DEVICES, "plan")
        lines = [line.strip() for line in golden.dumped(drawing).splitlines()]
        self.assertIn('layer: "m1" net: "a" rect { x0: 5 x1: 100 y1: 50 }', lines)
        self.assertIn('net: "a" layer: "m1" rect { y0: 5 x1: 20 y1: 50 }', lines)
        self.assertIn('name: "X2" cell: "child" x: 500', lines)
        self.assertIn('device: "M1" count: 2', lines)
        self.assertEqual(
            text_format.Parse(golden.dumped(drawing), golden_pb2.Drawing()), drawing
        )

    def test_dump_wont_write_two_entries_to_one_file(self) -> None:
        os.environ["BUILD_WORKING_DIRECTORY"] = str(self.directory)
        drawing = golden.cell_drawing(_top(), {}, "")
        entries = [golden.drawn("a b", drawing), golden.drawn("a_b", drawing)]
        with self.assertRaisesRegex(ValueError, "'a b' and 'a_b' would both be"):
            self._run(entries, "--dump=drawings")
        self.assertFalse((self.directory / "drawings").exists())

    def test_main_exits_with_the_status(self) -> None:
        argv = [f"--source={SOURCE}", f"--target={TARGET}"]
        with contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(SystemExit) as raised:
                golden.main(_entries(), argv)
        self.assertEqual(raised.exception.code, 1)


if __name__ == "__main__":
    unittest.main()
