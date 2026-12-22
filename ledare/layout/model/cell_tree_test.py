# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crate `cell_tree`, through the test-only module `_cell_tree_testing`,
against protobuf's parsing (`Library.FromString`), cell.py's `from_library`,
`Cell.walk`, `Cell.flat` and geometry, and names.py's `flat_name`: on every
cells file of testdata/, on seeded made libraries of every turn, mirror,
name and record, at the ends of 64 bits and with every refusal, on the wire
format's edges, and on seeded changes to the files' bytes. The tree's three
differences, each of what no writer of protobuf writes
(decisions/layout_library.md, the step-2 entry), are held to exactly the
messages that hold one: buffa refuses a field of a known number in another
wire type and a varint of ten bytes whose last holds bits past 64, which
protobuf reads, and reads a tag of more than five bytes, which protobuf
refuses. Native decoding retains its generic DecodeError diagnostic across
protobuf upgrades."""

from __future__ import annotations

import math
import random
import sys
import unittest
from pathlib import Path
from typing import Any, cast

from google.protobuf.descriptor import Descriptor, FieldDescriptor
from google.protobuf.message import DecodeError, Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, CellError, Nets, from_library
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.geometry import Transform
from ledare.layout.model import _cell_tree_testing
from ledare.layout.names import flat_name

Outcome = tuple[Any, ...]


def _geometry(geometry: cell_pb2.Geometry) -> bytes:
    """`geometry`, a cell's drawing and records as protobuf parsed them, as
    protobuf writes it deterministically, its unknown fields left out,
    which neither the tree nor cell.py reads: every field compared, where
    cell.py's `_records` wrote back only what it kept (not a G13 line's
    shape's source, among others)."""
    copy = cell_pb2.Geometry()
    copy.CopyFrom(geometry)
    copy.DiscardUnknownFields()
    return copy.SerializeToString(deterministic=True)


def _made(top: Cell) -> tuple[list[Cell], dict[int, int]]:
    """The cells made of a library whose top is `top`, in the order that
    the tree makes them, the order that `Cell.walk` first meets them, and
    each one's place among them by its identity."""
    places: dict[int, int] = {}
    held: list[Cell] = []
    for _, cell in top.walk():
        if id(cell) not in places:
            places[id(cell)] = len(held)
            held.append(cell)
    return held, places


def python(data: bytes, path: str, at: int = 0) -> Outcome:
    """What protobuf and cell.py make of `data`, the bytes of a `Library`,
    as the module gives the tree's: `("refused", kind, words)` or `("made",
    cells, walk, flat)`, each cell's geometry as protobuf parsed it
    (`_geometry`, of the message of the cell's name, the last), the walk
    and the flat shapes of the cell made at `at`, the top's 0, and each
    flat shape without its cell's place, which `Cell.flat` doesn't give."""
    try:
        library = cell_pb2.Library.FromString(data)
    except DecodeError as error:
        # Protobuf 35 adds backend-specific details after the generic
        # diagnostic. The native decoder keeps its existing words.
        return ("refused", "DecodeError", str(error).partition(": ")[0])
    try:
        top = from_library(library)
        # Each cell's message's geometry, of the last of its name, as
        # `from_library` made each cell of the last; one drawn elsewhere's
        # is empty.
        messages = {message.name: message.geometry for message in library.cells}
    except (CellError, ValueError, RecursionError) as error:
        return ("refused", type(error).__name__, str(error))
    held, places = _made(top)
    root = held[at]
    walk = [(found, places[id(cell)]) for found, cell in root.walk(path)]
    cells = []
    for cell in held:
        instances = [
            (
                instance.name,
                places[id(instance.cell)],
                (
                    instance.transform.x,
                    instance.transform.y,
                    instance.transform.rotation,
                    instance.transform.mirror,
                ),
            )
            for instance in cell.instances
        ]
        shapes = [
            (
                shape.layer,
                (shape.rect.x0, shape.rect.y0, shape.rect.x1, shape.rect.y1),
                shape.net,
                shape.source,
                shape.relaxed_strip,
                shape.scope,
            )
            for shape in cell.shapes
        ]
        pins = [
            (
                pin.net,
                pin.layer,
                (pin.rect.x0, pin.rect.y0, pin.rect.x1, pin.rect.y1),
                pin.scope,
            )
            for pin in cell.pins
        ]
        cells.append(
            (
                cell.name,
                instances,
                shapes,
                pins,
                cell.external,
                _geometry(messages[cell.name]),
            )
        )
    flat: list[tuple[Any, ...]] = []
    try:
        for found, shape in root.flat():
            rect = shape.rect
            flat.append(
                (
                    found,
                    shape.layer,
                    (rect.x0, rect.y0, rect.x1, rect.y1),
                    shape.net,
                    shape.source,
                    shape.relaxed_strip,
                    shape.scope,
                )
            )
    except OverflowError as error:
        flat.append(("overflow", str(error)))
    return ("made", cells, walk, flat)


def tree(data: bytes, path: str, at: int = 0) -> Outcome:
    """The tree's of `data`, as `python` gives protobuf's and cell.py's."""
    found = _cell_tree_testing.read(data, path, at)
    if found[0] != "made":
        return tuple(found)
    _, cells, walk, flat = found
    cells = [
        (
            name,
            instances,
            shapes,
            pins,
            external,
            _geometry(cell_pb2.Geometry.FromString(geometry)),
        )
        for name, instances, shapes, pins, external, geometry in cells
    ]
    flat = [item if item[0] == "overflow" else (item[0], *item[2:]) for item in flat]
    return ("made", cells, walk, flat)


def _files() -> list[Path]:
    """The files of testdata/, from the test's arguments."""
    found = runfiles.Create()
    assert found is not None
    paths = [found.Rlocation(rlocation) for rlocation in sys.argv[1:]]
    return [Path(path) for path in paths if path is not None]


# The cells files of testdata/, and the circuit of each that has one, by the
# cells file's name.
FILES: list[Path] = []
CIRCUITS: dict[str, Path] = {}


def _circuit(cells: Path) -> Path | None:
    """The circuit written beside the cells file `cells`, as a layout's
    action writes `<name>_circuit.binpb` beside `<name>_cells.binpb`."""
    return CIRCUITS.get(cells.name.removesuffix("_cells.binpb"))


class RealFilesTest(unittest.TestCase):
    """Every cells file of testdata/, which layouts' actions wrote."""

    def test_no_file_holds_a_field_that_cell_proto_doesnt_name(self) -> None:
        # As one that it reserves since, the layers that a block left open
        # (Geometry's 15), would be read past unseen.
        for file in FILES:
            with self.subTest(file=file.name):
                library = cell_pb2.Library.FromString(file.read_bytes())
                known = cell_pb2.Library()
                known.CopyFrom(library)
                known.DiscardUnknownFields()
                self.assertEqual(known.ByteSize(), library.ByteSize())

    def test_every_file_is_the_same_tree(self) -> None:
        self.assertGreaterEqual(len(FILES), 18)
        shapes = placed = 0
        for file in FILES:
            data = file.read_bytes()
            with self.subTest(file=file.name):
                found = tree(data, "")
                self.assertEqual(found[0], "made")
                self.assertEqual(found, python(data, ""))
                self.assertEqual(tree(data, "P/Q"), python(data, "P/Q"))
                shapes += len(found[3])
                # From each placed cell too, as a check walks a child.
                for at in range(1, len(found[1])):
                    self.assertEqual(tree(data, "", at), python(data, "", at))
                    placed += 1
        # The comparison compares: the files hold shapes, placed ones too.
        self.assertGreater(shapes, 5_000)
        self.assertGreater(placed, 15)

    def test_a_placed_blocks_nets_are_named_as_the_flat_netlist_names_them(
        self,
    ) -> None:
        named = 0
        for file in FILES:
            _, _, _, flat = _cell_tree_testing.read(file.read_bytes(), "")
            for item in flat:
                path, net = item[0], item[4]
                self.assertEqual(
                    _cell_tree_testing.flat_name(path, net), flat_name(path, net)
                )
                named += bool(path)
        self.assertGreater(named, 1_000)
        for path in ["", "X1", "X1/X3", "/", "a//b", "é/", "X1/"]:
            for name in ["", "m", "M1.d"]:
                self.assertEqual(
                    _cell_tree_testing.flat_name(path, name), flat_name(path, name)
                )


# Names that cells and instances take: "" and one of a "/", which a path
# holds as it is, and text past ASCII.
_NAMES = ["", "a", "b", "c", "X1", "a/b", "é", "\U0001f600"]


def _rect(rng: random.Random, edge: bool, empty: float) -> cell_pb2.Rect:
    """A rectangle, empty with the chance `empty`, near the ends of 64 bits
    where `edge`."""
    if rng.random() < empty:
        x = rng.randrange(-5, 5)
        return cell_pb2.Rect(x0=x, y0=0, x1=x, y1=rng.randrange(0, 5))
    if edge:
        low = rng.choice([-(2**63), 2**63 - 2**20, -(2**62), 2**62])
        x0 = low + rng.randrange(0, 2**10)
        y0 = rng.choice([-(2**63), 0, 2**63 - 2**12]) + rng.randrange(0, 2**10)
        return cell_pb2.Rect(
            x0=x0,
            y0=y0,
            x1=x0 + rng.randrange(1, 2**10),
            y1=y0 + rng.randrange(1, 2**10),
        )
    x0, y0 = rng.randrange(-100, 100), rng.randrange(-100, 100)
    return cell_pb2.Rect(
        x0=x0, y0=y0, x1=x0 + rng.randrange(1, 50), y1=y0 + rng.randrange(1, 50)
    )


def _fill(message: Message, rng: random.Random, depth: int, bad: float) -> None:
    """`message`'s fields set at random, each of its own kind, to `depth`
    levels: a rectangle empty with the chance `bad`, a rotation one of the
    four but with that chance, an enum's value one that the schema doesn't
    name with that chance."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    if descriptor.full_name == "ledare.Rect":
        message.CopyFrom(_rect(rng, rng.random() < 0.1, bad))
        return
    for field in descriptor.fields:
        if rng.random() < 0.4:
            continue
        count = rng.randrange(0, 3) if field.is_repeated else 1
        for _ in range(count):
            _set(message, field, rng, depth, bad)


def _set(
    message: Message, field: FieldDescriptor, rng: random.Random, depth: int, bad: float
) -> None:
    holder: Any = getattr(message, field.name)
    if field.type == FieldDescriptor.TYPE_MESSAGE:
        if depth == 0:
            return
        inner = holder.add() if field.is_repeated else holder
        _fill(inner, rng, depth - 1, bad)
        if not field.is_repeated:
            inner.SetInParent()
        return
    value: object
    if field.type == FieldDescriptor.TYPE_ENUM:
        values = [v.number for v in field.enum_type.values]
        value = rng.randrange(5, 9) if rng.random() < bad else rng.choice(values)
    elif field.type == FieldDescriptor.TYPE_BOOL:
        value = rng.random() < 0.5
    elif field.type == FieldDescriptor.TYPE_STRING:
        value = rng.choice(_NAMES)
    elif field.type == FieldDescriptor.TYPE_BYTES:
        value = rng.randbytes(rng.randrange(0, 4))
    elif field.name == "rotation":
        value = (
            rng.choice([0, 90, 180, 270])
            if rng.random() >= bad
            else rng.choice([45, -90, 360])
        )
    elif field.type in (FieldDescriptor.TYPE_DOUBLE, FieldDescriptor.TYPE_FLOAT):
        value = rng.choice([0.0, 1.5, -2.25])
    elif field.type in (
        FieldDescriptor.TYPE_UINT32,
        FieldDescriptor.TYPE_UINT64,
        FieldDescriptor.TYPE_FIXED32,
        FieldDescriptor.TYPE_FIXED64,
    ):
        value = rng.randrange(0, 1000)
    else:
        value = rng.randrange(-1000, 1000)
    if field.is_repeated:
        holder.append(value)
    else:
        setattr(message, field.name, value)


def _descriptor(name: str) -> Descriptor:
    """cell.proto's message `name`."""
    return cell_pb2.DESCRIPTOR.message_types_by_name[name]


_LIBRARY = _descriptor("Library")

# Geometry's records: every field after its drawing.
_RECORDS = [f for f in _descriptor("Geometry").fields if f.number > 3]


def _library(rng: random.Random, bad: float) -> cell_pb2.Library:
    """A library of a few cells, each placing others at random, of random
    shapes, pins and records, with a chance `bad` of each kind of refusal:
    a rectangle of no area, a turn of none of the four, an instance's name
    twice, a cell that isn't there, records that cell.py refuses, cells that
    place each other."""
    names = rng.sample(_NAMES, rng.randrange(1, 5))
    cells = []
    for name in names + ([rng.choice(names)] if rng.random() < 0.2 else []):
        cell = cell_pb2.Cell(name=name)
        kind = rng.random()
        if kind < 0.1:
            cell.external_gds.gds = rng.randbytes(4)
            cell.external_gds.cell = rng.choice(_NAMES)
            for _ in range(rng.randrange(0, 2)):
                cell.external_gds.pins.add(
                    net="p", layer="m1", rect=_rect(rng, False, bad)
                )
        elif kind < 0.95:
            geometry = cell.geometry
            edge = rng.random() < 0.3
            for _ in range(rng.randrange(0, 4)):
                geometry.shapes.add(
                    layer=rng.choice(["m1", "poly", ""]),
                    rect=_rect(rng, edge, bad / 4),
                    net=rng.choice(_NAMES),
                    source=rng.choice([0, 1, 2, 7]),
                    relaxed_strip=rng.random() < 0.2,
                    scope=rng.choice(["", "X1", "X1/X2"]),
                )
            for _ in range(rng.randrange(0, 2)):
                geometry.pins.add(
                    net=rng.choice(_NAMES), layer="m1", rect=_rect(rng, False, bad / 4)
                )
            # Cells placed by name, earlier ones mostly, so that cells
            # that place each other are rare.
            placeable = names[names.index(name) + 1 :] if name in names else names
            if rng.random() < bad / 2:
                placeable = names
            instance_names = rng.sample(_NAMES, 3)
            for _ in range(rng.randrange(0, 4) if placeable else 0):
                placed = rng.choice(placeable) if rng.random() >= bad / 4 else "nowhere"
                if rng.random() < 0.3:
                    x = rng.choice([2**62, -(2**62), 2**63 - 1, -(2**63)])
                else:
                    x = rng.randrange(-1000, 1000)
                geometry.placements.add(
                    name=rng.choice(instance_names),
                    cell=placed,
                    x=x,
                    y=rng.randrange(-1000, 1000),
                    rotation=rng.choice([0, 90, 180, 270])
                    if rng.random() >= bad / 4
                    else rng.choice([45, -90, 360]),
                    mirror=rng.random() < 0.5,
                )
            # The records drawn from a stream of their own, seeded by one
            # draw of `rng`, so that a field added to cell.proto changes
            # the records alone, not the shapes, names and placements of
            # every library after it, which each kind of outcome needs.
            records = random.Random(rng.getrandbits(64))
            for field in records.sample(_RECORDS, records.randrange(0, 6)):
                for _ in range(records.randrange(1, 3) if field.is_repeated else 1):
                    _set(geometry, field, records, 3, bad / 4)
            if geometry.dummies and records.random() >= bad:
                for dummy in geometry.dummies:
                    dummy.mosfet.SetInParent()
        cells.append(cell)
    rng.shuffle(cells)
    return cell_pb2.Library(
        cells=cells, top=rng.choice(names) if rng.random() >= bad / 4 else "nowhere"
    )


class MadeLibrariesTest(unittest.TestCase):
    """Seeded libraries of every turn, mirror, name and record."""

    def test_random_libraries_are_the_same_trees(self) -> None:
        outcomes: dict[str, int] = {}
        # Some 6,000 libraries, as one in about 170 ends its walk past 64
        # bits (18 of 3,000 when measured), so that more than 10 do.
        for k in range(6000):
            # A stream of each library's own, so that a change to what one
            # library draws leaves every other library as it was.
            rng = random.Random(f"1234/{k}")
            data = _library(rng, rng.choice([0.0, 0.05, 0.3])).SerializeToString()
            path = rng.choice(["", "T"])
            expected = python(data, path)
            self.assertEqual(tree(data, path), expected, data.hex())
            kind = expected[1] if expected[0] == "refused" else "made"
            if (
                expected[0] == "made"
                and expected[3]
                and expected[3][-1][0] == "overflow"
            ):
                kind = "overflow"
            outcomes[kind] = outcomes.get(kind, 0) + 1
        # Each kind of outcome is met, so that each is compared.
        for kind in ["made", "overflow", "CellError", "ValueError", "RecursionError"]:
            self.assertGreater(outcomes.get(kind, 0), 10, outcomes)

    def test_every_refusal_is_met_in_the_pythons_words(self) -> None:
        def cell(name: str, **fields: Any) -> cell_pb2.Cell:
            return cell_pb2.Cell(name=name, geometry=cell_pb2.Geometry(**fields))

        leaf = cell("leaf", shapes=[cell_pb2.Shape(layer="m1", rect=_unit())])
        place = cell_pb2.Placement
        cases = {
            "the top missing": cell_pb2.Library(cells=[leaf], top="top"),
            "a placed cell missing": cell_pb2.Library(
                cells=[cell("top", placements=[place(name="X1", cell="none")])],
                top="top",
            ),
            "an empty pin before an empty shape": cell_pb2.Library(
                cells=[
                    cell(
                        "top",
                        shapes=[
                            cell_pb2.Shape(rect=cell_pb2.Rect(x0=1, y0=1, x1=1, y1=2))
                        ],
                        pins=[cell_pb2.Pin(rect=cell_pb2.Rect(x0=2, y0=2, x1=3, y1=2))],
                    )
                ],
                top="top",
            ),
            "an unset rectangle": cell_pb2.Library(
                cells=[cell("top", shapes=[cell_pb2.Shape(layer="m1")])], top="top"
            ),
            "a name twice": cell_pb2.Library(
                cells=[
                    leaf,
                    cell(
                        "top",
                        placements=[
                            place(name="X1", cell="leaf"),
                            place(name="X1", cell="leaf", x=5),
                        ],
                    ),
                ],
                top="top",
            ),
            "a name twice before an unturned one": cell_pb2.Library(
                cells=[
                    leaf,
                    cell(
                        "top",
                        placements=[
                            place(name="X1", cell="leaf"),
                            place(name="X1", cell="leaf", rotation=45),
                        ],
                    ),
                ],
                top="top",
            ),
            "an unturned placement": cell_pb2.Library(
                cells=[
                    leaf,
                    cell(
                        "top", placements=[place(name="X1", cell="leaf", rotation=-90)]
                    ),
                ],
                top="top",
            ),
            "cells that place each other": cell_pb2.Library(
                cells=[
                    cell("top", placements=[place(name="X1", cell="mid")]),
                    cell("mid", placements=[place(name="X1", cell="top")]),
                ],
                top="top",
            ),
            "a cell that places itself": cell_pb2.Library(
                cells=[cell("top", placements=[place(name="X1", cell="top")])],
                top="top",
            ),
            "a dummy that isn't a MOSFET, before a bad plate": cell_pb2.Library(
                cells=[
                    cell(
                        "top",
                        dummies=[
                            circuit_pb2.Device(
                                name="R1", pdk_resistor=circuit_pb2.PdkResistor()
                            )
                        ],
                        turned=[cell_pb2.TurnedDevice(plates=[cell_pb2.Rect()])],
                    )
                ],
                top="top",
            ),
            "an edge of no side": cell_pb2.Library(
                cells=[cell("top", abutting=[1, 4, 0, 7])], top="top"
            ),
            "a child's records before its parent's name twice": cell_pb2.Library(
                cells=[
                    cell("leaf", abutting=[9]),
                    cell(
                        "top",
                        placements=[
                            place(name="X", cell="leaf"),
                            place(name="X", cell="leaf"),
                        ],
                    ),
                ],
                top="top",
            ),
            "a subcell's turn before its box": cell_pb2.Library(
                cells=[cell("top", subcells=[cell_pb2.SubcellScope(rotation=30)])],
                top="top",
            ),
            "a subcell's box": cell_pb2.Library(
                cells=[cell("top", subcells=[cell_pb2.SubcellScope(rotation=90)])],
                top="top",
            ),
            "a ring's left side": cell_pb2.Library(
                cells=[
                    cell(
                        "top",
                        guard_rings=[
                            cell_pb2.GuardRing(
                                top=_unit(), bottom=_unit(), right=cell_pb2.Rect()
                            )
                        ],
                    )
                ],
                top="top",
            ),
            "a strip of no area before a subcell's turn": cell_pb2.Library(
                cells=[
                    cell(
                        "top",
                        passives=[
                            cell_pb2.DeviceRect(device="R1", rect=_unit()),
                            cell_pb2.DeviceRect(device="R1", rect=cell_pb2.Rect()),
                        ],
                        subcells=[cell_pb2.SubcellScope(rotation=30)],
                    )
                ],
                top="top",
            ),
            "a channel of no area before a subcell's turn": cell_pb2.Library(
                cells=[
                    cell(
                        "top",
                        fingers=[
                            cell_pb2.DeviceRect(device="M1", rect=_unit()),
                            cell_pb2.DeviceRect(device="", rect=cell_pb2.Rect()),
                        ],
                        subcells=[cell_pb2.SubcellScope(rotation=30)],
                    )
                ],
                top="top",
            ),
        }
        for case, library in cases.items():
            with self.subTest(case=case):
                data = library.SerializeToString()
                expected = python(data, "")
                self.assertEqual(expected[0], "refused")
                self.assertEqual(tree(data, ""), expected)

    def test_a_shape_past_64_bits_at_a_level_between_is_refused_there(self) -> None:
        # The leaf's shape fits the top once both moves are made, but not
        # the middle cell, which the Python's move, level by level, passed.
        leaf = cell_pb2.Cell(
            name="leaf",
            geometry=cell_pb2.Geometry(
                shapes=[
                    cell_pb2.Shape(rect=cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1)),
                    cell_pb2.Shape(
                        rect=cell_pb2.Rect(x0=2**63 - 10, y0=0, x1=2**63 - 1, y1=1)
                    ),
                    cell_pb2.Shape(rect=cell_pb2.Rect(x0=5, y0=0, x1=6, y1=1)),
                ]
            ),
        )
        mid = cell_pb2.Cell(
            name="mid",
            geometry=cell_pb2.Geometry(
                placements=[cell_pb2.Placement(name="X1", cell="leaf", x=100)]
            ),
        )
        top = cell_pb2.Cell(
            name="top",
            geometry=cell_pb2.Geometry(
                placements=[cell_pb2.Placement(name="X2", cell="mid", x=-1000)]
            ),
        )
        data = cell_pb2.Library(cells=[leaf, mid, top], top="top").SerializeToString()
        expected = python(data, "")
        self.assertEqual(expected[3][-1][0], "overflow")
        self.assertEqual(len(expected[3]), 2)
        self.assertEqual(tree(data, ""), expected)


def _unit() -> cell_pb2.Rect:
    return cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1)


def _varint(value: int) -> bytes:
    value &= 2**64 - 1
    found = b""
    while value >= 0x80:
        found += bytes([value & 0x7F | 0x80])
        value >>= 7
    return found + bytes([value])


def _tag(number: int, wire: int) -> bytes:
    return _varint(number << 3 | wire)


def _delimited(number: int, data: bytes) -> bytes:
    return _tag(number, 2) + _varint(len(data)) + data


def _groups(depth: int) -> bytes:
    """Groups of no field's number, each in the one before, `depth` deep."""
    found = b""
    for _ in range(depth):
        found = _tag(1001, 3) + found + _tag(1001, 4)
    return found


def _leaf_cell(geometry: bytes = b"") -> bytes:
    """A cell "leaf" of one shape, then `geometry`'s fields."""
    shape = _delimited(3, cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1).SerializeToString())
    return _delimited(1, b"leaf") + _delimited(2, _delimited(1, shape) + geometry)


def _library_of(cell: bytes, rest: bytes = b"") -> bytes:
    return _delimited(1, cell) + _delimited(2, b"leaf") + rest


# The wire types of each kind of field, as protobuf's reading takes them.
_WIRE: dict[int, set[int]] = {
    FieldDescriptor.TYPE_DOUBLE: {1},
    FieldDescriptor.TYPE_FIXED64: {1},
    FieldDescriptor.TYPE_SFIXED64: {1},
    FieldDescriptor.TYPE_FLOAT: {5},
    FieldDescriptor.TYPE_FIXED32: {5},
    FieldDescriptor.TYPE_SFIXED32: {5},
    FieldDescriptor.TYPE_STRING: {2},
    FieldDescriptor.TYPE_BYTES: {2},
    FieldDescriptor.TYPE_MESSAGE: {2},
    FieldDescriptor.TYPE_GROUP: {3},
}


def python_nets(
    data: bytes, circuit: bytes, asked: list[tuple[str, str]], at: int = 0
) -> Any:
    """The names that cell.py's `Nets` of the cell made at `at` of `data`,
    the top's 0, and the circuit `circuit`, a `Package`'s bytes, gives the
    nets `asked`, each a path and a net; or `("refused", kind, words)` of
    the library, as `python` gives it."""
    found = python(data, "")
    if found[0] != "made":
        return found
    held, _ = _made(from_library(cell_pb2.Library.FromString(data)))
    nets = Nets(held[at], _package(circuit))
    return [nets.net(path, net) for path, net in asked]


def _package(circuit: bytes) -> circuit_pb2.Package:
    return circuit_pb2.Package.FromString(circuit)


def tree_nets(
    data: bytes, circuit: bytes, asked: list[tuple[str, str]], at: int = 0
) -> Any:
    found = _cell_tree_testing.nets(data, circuit, asked, at)
    return tuple(found) if isinstance(found, tuple) else list(found)


def python_placed(data: bytes, path: str, at: int = 0) -> Any:
    """Each cell of the cell made at `at` of `data`, the top's 0, at every
    level, as `Cell.walk` at `path` gives it, with its instances' transforms
    composed, each then the one
    that placed its cell, as passive_units.py's `_placements` composed
    them: its path, its cell's place (as `python` numbers them) and its
    transform; where a composition passes 64 bits, `("overflow", words)`
    last."""
    found = python(data, "")
    if found[0] != "made":
        return found
    held, places = _made(from_library(cell_pb2.Library.FromString(data)))
    top = held[at]
    placed: list[tuple[Any, ...]] = [(path, at, (0, 0, 0, False))]

    def visit(inside: Cell, at_path: str, transform: Transform) -> None:
        for instance in inside.instances:
            at = f"{at_path}/{instance.name}" if at_path else instance.name
            composed = instance.transform.then(transform)
            placed.append(
                (
                    at,
                    places[id(instance.cell)],
                    (composed.x, composed.y, composed.rotation, composed.mirror),
                )
            )
            visit(instance.cell, at, composed)

    try:
        visit(top, path, Transform())
    except OverflowError as error:
        placed.append(("overflow", str(error)))
    return placed


def tree_placed(data: bytes, path: str, at: int = 0) -> Any:
    found = _cell_tree_testing.placed(data, path, at)
    return tuple(found) if isinstance(found, tuple) else list(found)


def _asked(data: bytes) -> list[tuple[str, str]]:
    """Nets to ask of `data`'s tree: each shape's of `Cell.flat`, at its
    path; and at each path of `Cell.walk` and `Cell.flat`, and at paths of
    no cell, each net of the shapes and the pins, "" and one of none."""
    found = _cell_tree_testing.read(data, "")
    if found[0] != "made":
        return []
    _, cells, walk, flat = found
    placed = [item for item in flat if item[0] != "overflow"]
    nets = {item[4] for item in placed} | {pin[0] for cell in cells for pin in cell[3]}
    nets = sorted(nets | {"", "none", "a/b"})[:30]
    paths = {path for path, _ in walk} | {item[0] for item in placed}
    paths = sorted(paths | {"nowhere", "X1/nowhere", "/", "a/b/c"})
    return [(item[0], item[4]) for item in placed] + [
        (p, n) for p in paths for n in nets
    ]


def _circuit_of(rng: random.Random, library: cell_pb2.Library, bad: float) -> bytes:
    """A circuit of `library`'s cells: a module of each cell's name, most of
    them, of a netlist whose instances are named as the cell's instances,
    most of them, joining ports to nets of names that the shapes have, with
    the chance `bad` of a module twice, an instance twice, a port twice,
    or a module of no netlist."""
    names = sorted({cell.name for cell in library.cells} | {"stray"})
    placed: dict[str, list[str]] = {}
    for cell in library.cells:
        for placement in cell.geometry.placements:
            placed.setdefault(cell.name, []).append(placement.name)
    modules = []
    for name in names * (2 if rng.random() < bad else 1):
        if rng.random() < 0.15:
            continue
        module = circuit_pb2.Module(name=name)
        if rng.random() < 0.1:
            module.cards.SetInParent()
        else:
            module.netlist.SetInParent()
            for instance in placed.get(name, []) + rng.sample(_NAMES, 1):
                if rng.random() < 0.15:
                    continue
                for _ in range(2 if rng.random() < bad else 1):
                    joined = module.netlist.instances.add(name=instance)
                    for _ in range(rng.randrange(0, 4)):
                        joined.connections.add(
                            port=rng.choice(_NAMES), net=rng.choice(_NAMES)
                        )
        modules.append(module)
    rng.shuffle(modules)
    return circuit_pb2.Package(modules=modules, top=library.top).SerializeToString()


class NetsTest(unittest.TestCase):
    """The tree's nets (`cell_tree::Nets`) against cell.py's `Nets`, and its
    walk's placements (`Tree::placed`) against a caller's composition of
    `Cell.walk`'s transforms."""

    def test_every_file_names_its_nets_as_cell_py_names_them(self) -> None:
        self.assertGreaterEqual(len(CIRCUITS), 18)
        asked = children = 0
        for file in FILES:
            circuit = _circuit(file)
            if circuit is None:
                continue
            data = file.read_bytes()
            with self.subTest(file=file.name):
                questions = _asked(data)
                found = tree_nets(data, circuit.read_bytes(), questions)
                self.assertEqual(
                    found, python_nets(data, circuit.read_bytes(), questions)
                )
                asked += len(questions)
                # Ports named through their instances' nets, at least once.
                self.assertTrue(
                    any(
                        name != _by_path(path, net)
                        for (path, net), name in zip(questions, found)
                    )
                    or len(python(data, "")[2]) == 1,
                    file.name,
                )
                self.assertEqual(tree_placed(data, ""), python_placed(data, ""))
                self.assertEqual(tree_placed(data, "P"), python_placed(data, "P"))
                # From each placed cell, as matching's `Nets(child)` and
                # electromigration's `Nets(i.cell)` start, its ports named
                # by their own names.
                for at in range(1, len(python(data, "")[1])):
                    rooted = tree_nets(data, circuit.read_bytes(), questions, at)
                    self.assertEqual(
                        rooted, python_nets(data, circuit.read_bytes(), questions, at)
                    )
                    self.assertEqual(
                        tree_placed(data, "", at), python_placed(data, "", at)
                    )
                    children += 1
        self.assertGreater(asked, 5_000)
        self.assertGreater(children, 15)

    def test_random_libraries_name_their_nets_as_cell_py_names_them(self) -> None:
        met: dict[str, int] = {}
        # Some 40,000 libraries, as a composition past 64 bits that ends
        # the walk comes about once in 4,000 (5 of 20,000 when measured).
        for k in range(40_000):
            # A stream of each library's own, so that a change to what one
            # library draws, as a field added to cell.proto's records makes,
            # leaves every other library as it was.
            rng = random.Random(f"4323/{k}")
            bad = rng.choice([0.0, 0.05, 0.3])
            library = _library(rng, bad / 10)
            data = library.SerializeToString()
            circuit = _circuit_of(rng, library, bad)
            questions = _asked(data)
            made = python(data, "")
            # The top, or a cell placed in it, as a check may start from.
            at = rng.randrange(len(made[1])) if made[0] == "made" else 0
            expected = python_nets(data, circuit, questions, at)
            self.assertEqual(
                tree_nets(data, circuit, questions, at), expected, data.hex()
            )
            path = rng.choice(["", "T"])
            placed = python_placed(data, path, at)
            self.assertEqual(tree_placed(data, path, at), placed, data.hex())
            if placed and placed[-1][0] == "overflow":
                met["overflow"] = met.get("overflow", 0) + 1
            if made[0] == "made":
                self.assertEqual(tree(data, path, at), python(data, path, at))
                met["rooted"] = met.get("rooted", 0) + (at > 0)
            if isinstance(expected, list):
                ported = sum(
                    name != _by_path(path, net)
                    for (path, net), name in zip(questions, expected)
                )
                met["made"] = met.get("made", 0) + 1
                met["ported"] = met.get("ported", 0) + bool(ported)
        # Each kind is met, so that each is compared; a composition past 64
        # bits too, which `test_a_composition_past_64_bits_ends_the_walk`
        # makes.
        for kind in ["made", "ported", "rooted"]:
            self.assertGreater(met.get(kind, 0), 10, met)
        self.assertGreater(met.get("overflow", 0), 0, met)

    def test_a_composition_past_64_bits_ends_the_walk(self) -> None:
        # The leaf, at 2**62 in the middle cell, which stands at 2**62 in
        # the top: past 64 bits, refused there, the leaf placed after it not
        # given; the middle cell's own composition fits.
        def cell(name: str, placements: list[cell_pb2.Placement]) -> cell_pb2.Cell:
            return cell_pb2.Cell(
                name=name,
                geometry=cell_pb2.Geometry(
                    shapes=[cell_pb2.Shape(layer="m1", rect=_unit())],
                    placements=placements,
                ),
            )

        place = cell_pb2.Placement
        library = cell_pb2.Library(
            cells=[
                cell("leaf", []),
                cell(
                    "mid",
                    [
                        place(name="X1", cell="leaf", x=5, rotation=90),
                        place(name="X2", cell="leaf", x=2**62),
                        place(name="X3", cell="leaf"),
                    ],
                ),
                cell("top", [place(name="M", cell="mid", x=2**62, mirror=True)]),
            ],
            top="top",
        )
        data = library.SerializeToString()
        expected = python_placed(data, "")
        self.assertEqual(expected[-1][0], "overflow")
        self.assertEqual(len(expected), 4)
        self.assertEqual(tree_placed(data, ""), expected)

    def test_paths_that_two_cells_share_name_the_last_visited(self) -> None:
        # A leaf placed under "", whose path is the top's, "", so that the
        # top's own nets are named by the leaf's ports; an instance named
        # "a/b" beside "a", which places "b"; and a flat path, which leaves
        # out a name of "" that the walk's path keeps.
        def cell(name: str, placements: list[tuple[str, str]]) -> cell_pb2.Cell:
            return cell_pb2.Cell(
                name=name,
                geometry=cell_pb2.Geometry(
                    shapes=[cell_pb2.Shape(layer="m1", rect=_unit(), net="n")],
                    placements=[
                        cell_pb2.Placement(name=n, cell=c) for n, c in placements
                    ],
                ),
            )

        library = cell_pb2.Library(
            cells=[
                cell("leaf", []),
                cell("mid", [("b", "leaf"), ("", "leaf")]),
                cell(
                    "top", [("", "leaf"), ("a", "mid"), ("a/b", "leaf"), ("c", "mid")]
                ),
            ],
            top="top",
        )
        modules = []
        for name, instances in [
            ("top", ["", "a", "a/b", "c"]),
            ("mid", ["b", ""]),
            ("leaf", []),
        ]:
            module = circuit_pb2.Module(name=name)
            module.netlist.SetInParent()
            for instance in instances:
                module.netlist.instances.add(
                    name=instance,
                    connections=[
                        circuit_pb2.Connection(port="n", net=f"{name}.{instance}"),
                        circuit_pb2.Connection(port="m", net="n"),
                    ],
                )
            modules.append(module)
        circuit = circuit_pb2.Package(modules=modules, top="top").SerializeToString()
        data = library.SerializeToString()
        questions = [
            (path, net)
            for path in ["", "a", "a/b", "a/", "c", "c/b", "c/", "nowhere", "a//b"]
            for net in ["n", "m", "", "o"]
        ]
        expected = python_nets(data, circuit, questions)
        self.assertEqual(tree_nets(data, circuit, questions), expected)
        # The top's "n" is the leaf's port, joined to the top's "top.".
        self.assertEqual(expected[0], "top.")
        self.assertEqual(tree_placed(data, ""), python_placed(data, ""))
        # From the leaf and the middle cell, made in that order, whose own
        # ports are named by their own names: the middle cell's "b"'s "n" is
        # "mid.b".
        for at in [1, 2]:
            rooted = python_nets(data, circuit, questions, at)
            self.assertEqual(tree_nets(data, circuit, questions, at), rooted)
            self.assertEqual(tree_placed(data, "", at), python_placed(data, "", at))
        made = [cell[0] for cell in python(data, "")[1]]
        self.assertEqual(made, ["top", "leaf", "mid"])
        self.assertEqual(python_nets(data, circuit, [("b", "n")], 2), ["mid.b"])

    def test_every_turn_and_mirror_is_walked_flattened_and_placed_as_cell_py_did(
        self,
    ) -> None:
        # The hierarchy of cell_tree_tests.rs's `turns`, whose values that
        # test states: a middle cell placed under each of the eight turns
        # and mirrors, placing a leaf under "" and under "a/b".
        def cell(
            name: str,
            shapes: list[tuple[int, int, int, int]],
            placed: list[cell_pb2.Placement],
        ) -> cell_pb2.Cell:
            return cell_pb2.Cell(
                name=name,
                geometry=cell_pb2.Geometry(
                    shapes=[
                        cell_pb2.Shape(
                            layer="m1", rect=cell_pb2.Rect(x0=a, y0=b, x1=c, y1=d)
                        )
                        for a, b, c, d in shapes
                    ],
                    placements=placed,
                ),
            )

        place = cell_pb2.Placement
        library = cell_pb2.Library(
            cells=[
                cell("leaf", [(0, 0, 10, 20), (-3, -4, 5, 6)], []),
                cell(
                    "mid",
                    [(1, 2, 3, 4)],
                    [
                        place(name="", cell="leaf", x=5, y=7, rotation=90, mirror=True),
                        place(name="a/b", cell="leaf", x=-11, y=13, rotation=270),
                    ],
                ),
                cell(
                    "top",
                    [(0, 0, 1, 1)],
                    [
                        place(
                            name=f"X{i}",
                            cell="mid",
                            x=100 * i,
                            y=-50 * i,
                            rotation=90 * (i % 4),
                            mirror=i >= 4,
                        )
                        for i in range(8)
                    ],
                ),
            ],
            top="top",
        )
        data = library.SerializeToString()
        for at in [0, 1]:
            for path in ["", "P"]:
                self.assertEqual(tree(data, path, at), python(data, path, at))
                self.assertEqual(
                    tree_placed(data, path, at), python_placed(data, path, at)
                )
        self.assertEqual(len(python(data, "")[3]), 41)
        self.assertEqual(len(python_placed(data, "")), 25)


def _by_path(path: str, net: str) -> str:
    """A net's name by its path alone, as `Nets` names one that no port
    joins."""
    if not net:
        return ""
    return f"{path}/{net}" if path else net


def _found_by_module(
    given: list[tuple[bytes, str]], name: str, module: str, pdk: str
) -> tuple[str, ...]:
    """What finding instance `name`'s module, `module`, among the cells
    `given`, by their module alone, on the PDK named `pdk`, gives, as
    child_cells.py's `ChildCells.of_module` gave it until F-2 deleted it:
    ("found", its source, top and PDK), or ("refused", its words). An
    oracle apart from the crate: each child kept once, of a source and a
    library that protobuf's own equality tells apart; the first of each
    library of the module found; and the refusals' literal words."""
    kept: list[tuple[cell_pb2.Library, str]] = []
    for data, source in given:
        child = (cell_pb2.Library.FromString(data), source)
        if child not in kept:
            kept.append(child)
    found: list[tuple[cell_pb2.Library, str]] = []
    for library, source in kept:
        if library.top == module and library not in [f for f, _ in found]:
            found.append((library, source))
    if not found:
        return (
            "refused",
            f"{name}: no cells of its module, {module}, are given. A layout places a "
            "block as the cell that the block's own layout drew, given to it as "
            "data, found by its module's name in a row of cells: name the block's "
            "target in the parent's `children` (ledare_block), whose layout's cells "
            "the build then gives the parent's layout",
        )
    if len(found) > 1:
        return (
            "refused",
            f"{name}: the cells given of its module, {module}, differ, from "
            f"{' and from '.join(source for _, source in found)}, and a layout holds "
            f"one cell of a name: two different cells are named {module}",
        )
    ((library, source),) = found
    if library.pdk != pdk:
        return (
            "refused",
            f"{name} ({module}): the cells given of it, from {source}, are drawn on "
            f"{library.pdk}, not on {pdk}",
        )
    return ("found", source, library.top, library.pdk)


class ChildrenTest(unittest.TestCase):
    """`child_cells::Children` against child_cells.py's `ChildCells` of
    cells given by their module alone (`ChildCell.of_library`), and its
    module's cells found as `_found_by_module` finds them, on seeded
    children: of libraries that differ, are written alike, or are equal as
    protobuf compares them but written apart, with unknown fields in
    another order, and of a double that is a NaN, -0.0 or 0.0."""

    def test_children_are_found_by_their_module_as_child_cells_py_found_them(
        self,
    ) -> None:
        rng = random.Random(2468)
        met: dict[str, int] = {}
        for _ in range(500):
            given: list[tuple[bytes, str]] = []
            for _ in range(rng.randrange(0, 6)):
                top = rng.choice(["inv", "nand", "buf"])
                cell = cell_pb2.Cell(
                    name=top,
                    geometry=cell_pb2.Geometry(
                        shapes=[
                            cell_pb2.Shape(
                                layer="m1",
                                rect=cell_pb2.Rect(
                                    x0=0, y0=0, x1=rng.choice([1, 2]), y1=1
                                ),
                            )
                        ]
                    ),
                )
                if rng.random() < 0.3:
                    cell.geometry.dummies.add().ideal_resistor.ohms = rng.choice(
                        [math.nan, -0.0, 0.0]
                    )
                library = cell_pb2.Library(
                    cells=[cell],
                    top=top,
                    pdk=rng.choice(["sky130A", "sky130A", "gf180mcuD"]),
                )
                # Unknown fields of the library, varints, of 1005, 1001 and
                # 1007, unsorted or shuffled.
                unknown = [(1005, 1), (1001, 2), (1007, rng.choice([3, 4]))]
                if rng.random() < 0.5:
                    rng.shuffle(unknown)
                unknown = unknown[: rng.choice([0, 0, 2, 3])]
                data = library.SerializeToString() + b"".join(
                    _varint(number << 3) + _varint(value) for number, value in unknown
                )
                given.append((data, rng.choice(["//a:x", "//b:y"])))
            module = rng.choice(["inv", "nand", "buf", "none"])
            children = ChildCells(
                ChildCell.of_library(cell_pb2.Library.FromString(data), source)
                for data, source in given
            )
            expected = _found_by_module(given, "X1", module, "sky130A")
            found, kept = _cell_tree_testing.of_module(given, "X1", module, "sky130A")
            self.assertEqual((tuple(found), kept), (expected, len(children)), given)
            words = expected[1] if expected[0] == "refused" else ""
            kind = (
                "found"
                if expected[0] == "found"
                else "differ"
                if "differ" in words
                else "another PDK"
                if "drawn on" in words
                else "none"
            )
            met[kind] = met.get(kind, 0) + 1
            # Two children kept as one whose bytes differ.
            if len(children) < len(set(given)):
                met["equal apart"] = met.get("equal apart", 0) + 1
        # Each outcome is met: found, none, two different, another PDK, and
        # children equal whose bytes differ.
        self.assertGreaterEqual(len(met), 5, met)


# The fields of a cell's drawing, before every record (cell.proto).
_DRAWING = ("shapes", "placements", "pins")


def _records(geometry: cell_pb2.Geometry) -> bytes:
    """`geometry`'s records, as cell.py's `_records` writes them: its
    fields after its drawing, as protobuf writes them deterministically."""
    records = cell_pb2.Geometry()
    records.CopyFrom(geometry)
    for field in _DRAWING:
        records.ClearField(field)
    return records.SerializeToString(deterministic=True)


def _kinds(geometry: cell_pb2.Geometry) -> set[int]:
    """The numbers of `geometry`'s records that it sets."""
    return {
        field.number for field, _ in geometry.ListFields() if field.name not in _DRAWING
    }


class RecordsTest(unittest.TestCase):
    """`cell_records` against protobuf's deterministic writing, of every
    record kind, on every cells file and on seeded records; and a tree's
    cells written back as read, against cell.py's writing of the cells that
    `from_library` made of them."""

    def test_every_record_kind_is_written_as_protobuf_writes_it(self) -> None:
        descriptor = cell_pb2.Geometry.DESCRIPTOR
        assert descriptor is not None
        records = [
            field.number for field in descriptor.fields if field.name not in _DRAWING
        ]
        met: set[int] = set()
        for path in FILES:
            for cell in cell_pb2.Library.FromString(path.read_bytes()).cells:
                if not cell.HasField("geometry"):
                    continue
                with self.subTest(file=path.name, cell=cell.name):
                    found = _cell_tree_testing.records(
                        cell.geometry.SerializeToString()
                    )
                    self.assertEqual(found, _records(cell.geometry))
                met |= _kinds(cell.geometry)
        rng = random.Random(1717)
        for at in range(600):
            geometry = cell_pb2.Geometry()
            _fill(geometry, rng, 3, 0.1)
            # A double of each kind of bits, each a dummy's of its own: -0.0,
            # 0.0, a NaN, the infinities and 1e-300.
            for ohms in (-0.0, 0.0, math.nan, math.inf, -math.inf, 1e-300):
                geometry.dummies.add().ideal_resistor.ohms = ohms
            with self.subTest(seed=at):
                found = _cell_tree_testing.records(
                    geometry.SerializeToString(deterministic=True)
                )
                self.assertEqual(found, _records(geometry))
            met |= _kinds(geometry)
        self.assertEqual(sorted(met), sorted(records))

    def test_records_that_the_seeds_miss_are_written_as_protobuf_writes_them(
        self,
    ) -> None:
        # Enums of negative values that the schema doesn't name, where the
        # seeds' are 5 to 8.
        negative = cell_pb2.Geometry()
        negative.dummies.add().mosfet.polarity = cast(Any, -1)
        negative.g13_lines.add().line.source = cast(Any, -(2**31))
        # Each of a source's waveforms, deeper than the seeds reach.
        waveforms = cell_pb2.Geometry()
        pulse = waveforms.dummies.add().voltage_source.value.pulse
        pulse.period_s, pulse.rise_s = -0.0, 1e-12
        sine = waveforms.dummies.add().current_source.value.sine
        sine.offset, sine.damping_per_s = math.nan, -0.0
        pwl = waveforms.dummies.add().voltage_source.value.pwl
        pwl.points.add(time_s=-0.0, value=math.inf)
        pwl.points.add()
        pwl.points.add(time_s=5e-324)
        # A record holding a field that its schema doesn't, field 50, and
        # the geometry one of its own, field 99.
        unknown = cell_pb2.Geometry()
        unknown.least_rows.add(why="x").MergeFromString(b"\x90\x03\x01")
        unknown.MergeFromString(b"\x98\x06\x07")
        cases = {"negative": negative, "waveforms": waveforms, "unknown": unknown}
        for name, geometry in cases.items():
            with self.subTest(case=name):
                found = _cell_tree_testing.records(
                    geometry.SerializeToString(deterministic=True)
                )
                self.assertEqual(found, _records(geometry))
        self.assertIn(b"\x90\x03\x01", _records(unknown))
        self.assertIn(b"\x98\x06\x07", _records(unknown))

    def test_a_childs_cells_are_written_back_as_read(self) -> None:
        for path in FILES:
            with self.subTest(file=path.name):
                data = path.read_bytes()
                cells, written = _cell_tree_testing.written_back(data)
                held, _ = _made(from_library(cell_pb2.Library.FromString(data)))
                # Each as read, the bytes that cell.py writes of the cell
                # that `from_library` made of it.
                self.assertEqual(
                    cells,
                    [(cell.name, cell._proto_bytes()) for cell in held],  # noqa: SLF001
                )
                # Sorted by name, as cell.py writes a library: the file.
                self.assertEqual(written, data)


class UpbTest(unittest.TestCase):
    """What Python's protobuf compares of two libraries, which
    library_key.rs keys as it does (decisions/layout_library.md, step 2),
    pinned, so that an upgrade that changes it fails here first."""

    def test_upbs_sort_of_unknown_fields_and_doubles(self) -> None:
        # Protobuf 37.0 fixed upb's merge sort of unknown fields (earlier
        # versions copied 1001 over 1007 in `(1005, 1), (1001, 2), (1007, v)`).
        # Pin that both unsorted and sorted triples compare 1007.
        base = cell_pb2.Library(top="t").SerializeToString()

        def library(*fields: tuple[int, int]) -> cell_pb2.Library:
            return cell_pb2.Library.FromString(
                base
                + b"".join(
                    _varint(number << 3) + _varint(value) for number, value in fields
                )
            )

        self.assertNotEqual(
            library((1005, 1), (1001, 2), (1007, 3)),
            library((1005, 1), (1001, 2), (1007, 4)),
        )
        self.assertNotEqual(
            library((1001, 2), (1005, 1), (1007, 3)),
            library((1001, 2), (1005, 1), (1007, 4)),
        )

        # Distinct unknown groups remain unequal.
        def groups(*tags: tuple[int, bool]) -> cell_pb2.Library:
            data = base
            for number, holds in tags:
                data += _varint(number << 3 | 3)
                data += (_varint(1 << 3) + _varint(1)) if holds else b""
                data += _varint(number << 3 | 4)
            return cell_pb2.Library.FromString(data)

        self.assertNotEqual(
            groups(
                (1001, False), (1002, False), (1001, False), (1001, True), (1002, False)
            ),
            groups(
                (1001, False), (1001, False), (1002, False), (1004, True), (1001, True)
            ),
        )
        # Unknown fields of two numbers in either order are equal; a double
        # is compared by its bits.
        self.assertEqual(library((1000, 1), (1001, 2)), library((1001, 2), (1000, 1)))
        nan = cell_pb2.Library(top="t")
        nan.cells.add(name="x").geometry.dummies.add().ideal_resistor.ohms = math.nan
        self.assertEqual(nan, cell_pb2.Library.FromString(nan.SerializeToString()))
        zero = cell_pb2.Library()
        zero.CopyFrom(nan)
        zero.cells[0].geometry.dummies[0].ideal_resistor.ohms = -0.0
        other = cell_pb2.Library()
        other.CopyFrom(nan)
        other.cells[0].geometry.dummies[0].ideal_resistor.ohms = 0.0
        self.assertNotEqual(zero, other)


class _Wire:
    """A reading of a message's bytes, which protobuf or buffa parses, for
    where the two read it apart: a field of a number that its message's
    schema knows, in another wire type than the field's ("mistyped"), and
    a varint of ten bytes whose last holds bits past 64, which protobuf
    drops ("overlong varint"), each of which buffa refuses; and a tag of
    more than five bytes ("overlong tag"), which protobuf refuses and buffa
    reads. It writes the message again with each tag in its fewest bytes,
    and each length that holds one, which protobuf reads as buffa read the
    first."""

    def __init__(self, data: bytes) -> None:
        self.data = data
        self.at = 0
        self.found: set[str] = set()

    def varint(self, tag: bool = False) -> int:
        """The next varint, a tag's where `tag`, of its low 64 bits."""
        value = shift = 0
        for count in range(1, 11):
            byte = self.data[self.at]
            self.at += 1
            value |= (byte & 0x7F) << shift
            shift += 7
            if byte < 0x80:
                if count == 10 and byte >= 2:
                    self.found.add("overlong varint")
                if tag and count > 5:
                    self.found.add("overlong tag")
                return value & (2**64 - 1)
        raise AssertionError("neither reads a varint of eleven bytes")

    def read(self, descriptor: Descriptor | None, end: int, group: bool) -> bytes:
        """The fields up to `end`, of `descriptor`'s message (None for an
        unknown group's), or up to the group's end, which it ends with,
        written again."""
        written = bytearray()
        while self.at < end:
            key = self.varint(tag=True)
            number, wire = key >> 3, key & 7
            written += _varint(key)
            if wire == 4 and group:
                return bytes(written)
            field = descriptor.fields_by_number.get(number) if descriptor else None
            if field is not None and wire not in _wire(field):
                self.found.add("mistyped")
            start = self.at
            if wire == 0:
                self.varint()
                written += self.data[start : self.at]
            elif wire in (1, 5):
                self.at += 8 if wire == 1 else 4
                written += self.data[start : self.at]
            elif wire == 3:
                written += self.read(None, end, True)
            elif wire == 2:
                length = self.varint()
                inner = self.at + length
                if field is not None and field.type == FieldDescriptor.TYPE_MESSAGE:
                    payload = self.read(field.message_type, inner, False)
                else:
                    payload = self.data[self.at : inner]
                    if field is not None and _wire(field) == {0, 2}:
                        while self.at < inner:
                            self.varint()
                self.at = inner
                written += _varint(len(payload)) + payload
        return bytes(written)


def _wire(field: FieldDescriptor) -> set[int]:
    """The wire types that protobuf reads `field` of, as its own: a varint
    type's 0, and 2 where it repeats, packed."""
    allowed = _WIRE.get(field.type, {0})
    if field.is_repeated and field.type not in (
        FieldDescriptor.TYPE_STRING,
        FieldDescriptor.TYPE_BYTES,
        FieldDescriptor.TYPE_MESSAGE,
        FieldDescriptor.TYPE_GROUP,
    ):
        allowed = allowed | {2}
    return allowed


def _differences(data: bytes) -> tuple[set[str], bytes]:
    """Where protobuf and buffa read `data`, a `Library` that one of them
    parses, apart (`_Wire`), and it written again with its tags in their
    fewest bytes."""
    wire = _Wire(data)
    written = wire.read(_LIBRARY, len(data), False)
    return wire.found, written


def _strict(data: bytes) -> bool:
    """Whether `data`, a `Library` that protobuf parses, holds what buffa
    refuses."""
    return bool(_differences(data)[0] & {"mistyped", "overlong varint"})


class WireTest(unittest.TestCase):
    """The wire format's edges, which no writer of protobuf's writes."""

    def assertSame(self, data: bytes) -> Outcome:  # noqa: N802
        expected = python(data, "")
        self.assertEqual(tree(data, ""), expected)
        return expected

    def test_groups_are_read_to_protobufs_depth(self) -> None:
        # Unknown groups at the library's level, in a shape's rectangle,
        # four messages down, and in a row group, six down, as
        # cell_tree_tests.rs reads the deepest on a small stack: each
        # refused where protobuf's depth refuses it, and read just short of
        # it.
        found_at: dict[str, dict[int, str]] = {
            "library": {},
            "rect": {},
            "row group": {},
        }
        unit = cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1).SerializeToString()

        def kind(found: Outcome) -> str:
            return found[0] if found[0] == "made" else found[1]

        for depth in range(90, 104):
            with self.subTest(depth=depth):
                found = self.assertSame(_library_of(_leaf_cell(), _groups(depth)))
                found_at["library"][depth] = kind(found)
                rect = _delimited(3, unit + _groups(depth))
                found = self.assertSame(
                    _library_of(
                        _delimited(1, b"leaf") + _delimited(2, _delimited(1, rect))
                    )
                )
                found_at["rect"][depth] = kind(found)
                row_group = _delimited(1, b"M1") + _groups(depth)
                row = _delimited(1, unit) + _delimited(2, row_group)
                scope = _delimited(6, unit) + _delimited(7, row)
                found = self.assertSame(_library_of(_leaf_cell(_delimited(23, scope))))
                found_at["row group"][depth] = kind(found)
        # Each read short of protobuf's depth and refused past it.
        for found in found_at.values():
            self.assertEqual(set(found.values()), {"made", "DecodeError"}, found)
        self.assertEqual(
            (found_at["row group"][95], found_at["row group"][96]),
            ("made", "DecodeError"),
        )

    def test_a_str_that_isnt_utf8_is_refused(self) -> None:
        self.assertEqual(
            self.assertSame(_library_of(_delimited(1, b"\xff") + _delimited(2, b"")))[
                1
            ],
            "DecodeError",
        )

    def test_a_cell_drawn_elsewhere_then_here_is_drawn_here(self) -> None:
        external = _delimited(3, _delimited(2, b"gds"))
        drawn = _delimited(2, _delimited(1, _delimited(1, b"m1")))
        for body in [external + drawn, drawn + external, drawn + external + drawn]:
            self.assertSame(_library_of(_delimited(1, b"leaf") + body))

    def test_a_message_twice_is_merged(self) -> None:
        # A shape's rectangle given twice, its edges merged; a library's top
        # given twice, the last.
        first = _tag(1, 0) + _varint(3) + _tag(3, 0) + _varint(9)
        second = _tag(2, 0) + _varint(4) + _tag(4, 0) + _varint(8)
        shape = _delimited(3, first) + _delimited(3, second)
        cell = _delimited(1, b"leaf") + _delimited(2, _delimited(1, shape))
        found = self.assertSame(
            _delimited(1, cell) + _delimited(2, b"x") + _delimited(2, b"leaf")
        )
        self.assertEqual(found[1][0][2][0][1], (3, 4, 9, 8))

    def test_varints_are_read_as_protobuf_reads_them(self) -> None:
        # A rotation of 2**32 + 90, an int32's low 32 bits; one of -90 in
        # ten bytes; a mirror of 2; an abutting edge given packed and not.
        for rotation in [2**32 + 90, -90, 2**31 + 90]:
            placement = (
                _delimited(1, b"X1")
                + _delimited(2, b"leaf")
                + _tag(5, 0)
                + _varint(rotation)
                + _tag(6, 0)
                + _varint(2)
            )
            top = _delimited(1, b"top") + _delimited(2, _delimited(2, placement))
            self.assertSame(
                _delimited(1, _leaf_cell()) + _delimited(1, top) + _delimited(2, b"top")
            )
        packed = _delimited(21, _varint(1) + _varint(4)) + _tag(21, 0) + _varint(2)
        self.assertEqual(self.assertSame(_library_of(_leaf_cell(packed)))[0], "made")

    def test_unknown_fields_are_skipped_at_every_level(self) -> None:
        unknown = (
            _tag(900, 0)
            + _varint(5)
            + _tag(901, 1)
            + bytes(8)
            + _tag(902, 5)
            + bytes(4)
            + _delimited(903, b"xy")
            + _groups(3)
        )
        shape = _delimited(
            3, cell_pb2.Rect(x0=0, y0=0, x1=1, y1=1).SerializeToString() + unknown
        )
        cell = (
            _delimited(1, b"leaf")
            + _delimited(2, _delimited(1, shape + unknown) + unknown)
            + unknown
        )
        self.assertEqual(self.assertSame(_library_of(cell, unknown))[0], "made")

    def test_malformed_bytes_are_refused(self) -> None:
        for data in [
            _tag(1, 4),
            _tag(1001, 3),
            _tag(1, 2) + _varint(5) + b"ab",
            b"\x80" * 11,
            _tag(1, 6),
            _tag(0, 0) + _varint(1),
        ]:
            with self.subTest(data=data.hex()):
                self.assertEqual(self.assertSame(data)[1], "DecodeError")

    def test_buffas_two_refusals_and_one_reading_are_the_trees_only_differences(
        self,
    ) -> None:
        # A placement's x written as a fixed64, which protobuf keeps as an
        # unknown field, reading the placement at 0; and its y as a varint
        # of ten bytes whose last holds bits past 64, which protobuf drops,
        # reading 5. buffa refuses each; the classifier that the mutation
        # test uses finds each, and neither in what protobuf writes.
        mistyped = _tag(3, 1) + bytes(8)
        overlong = _tag(4, 0) + bytes([0x85] + [0x80] * 8 + [0x7E])
        for extra in [mistyped, overlong]:
            placement = _delimited(1, b"X1") + _delimited(2, b"leaf") + extra
            top = _delimited(1, b"top") + _delimited(2, _delimited(2, placement))
            data = (
                _delimited(1, _leaf_cell()) + _delimited(1, top) + _delimited(2, b"top")
            )
            with self.subTest(extra=extra.hex()):
                expected = python(data, "")
                self.assertEqual(expected[0], "made")
                self.assertEqual(
                    expected[1][0][1][0][2][:2], (0, 0 if extra is mistyped else 5)
                )
                self.assertEqual(tree(data, "")[1], "DecodeError")
                self.assertTrue(_strict(data))
        self.assertFalse(_strict(_library_of(_leaf_cell())))
        for file in FILES:
            self.assertEqual(_differences(file.read_bytes())[0], set(), file.name)

    def test_a_tag_of_more_than_five_bytes_is_read_where_protobuf_refuses_it(
        self,
    ) -> None:
        # buffa reads a tag of six to ten bytes whose value holds 32 bits,
        # where protobuf refuses one past five: the library's top's, a
        # cell's name's, an edge's, an unknown field's, and a group's end's.
        # The tree reads each as protobuf reads it written in its fewest
        # bytes; a tag of five bytes both read.
        def long(number: int, wire: int, size: int) -> bytes:
            key = number << 3 | wire
            found = b""
            for _ in range(size - 1):
                found += bytes([key & 0x7F | 0x80])
                key >>= 7
            return found + bytes([key])

        def delimited(key: bytes, data: bytes) -> bytes:
            return key + _varint(len(data)) + data

        leaf = _leaf_cell()
        edge = delimited(long(21, 2, 7), _varint(1))
        cases = {
            "the top's": _delimited(1, leaf) + delimited(long(2, 2, 6), b"leaf"),
            "a cell's name's": _delimited(
                1,
                delimited(long(1, 2, 10), b"leaf")
                + leaf[len(_delimited(1, b"leaf")) :],
            )
            + _delimited(2, b"leaf"),
            "an edge's": _library_of(_leaf_cell(edge)),
            "an unknown field's": _library_of(leaf, long(900, 0, 8) + _varint(1)),
            "a group's end's": _library_of(
                leaf, _tag(901, 3) + _tag(1, 0) + b"\x01" + long(901, 4, 6)
            ),
        }
        for case, data in cases.items():
            with self.subTest(case=case):
                differences, written = _differences(data)
                self.assertEqual(differences, {"overlong tag"})
                self.assertEqual(python(data, "")[1], "DecodeError")
                expected = python(written, "")
                self.assertEqual(expected[0], "made")
                self.assertEqual(tree(data, ""), expected)
        five = _delimited(1, leaf) + delimited(long(2, 2, 5), b"leaf")
        self.assertEqual(_differences(five)[0], set())
        self.assertEqual(self.assertSame(five)[0], "made")


class MutatedFilesTest(unittest.TestCase):
    """Seeded changes to the cells files' bytes: each the same outcome, or
    one of buffa's two refusals of what protobuf reads, or its reading of a
    tag that protobuf refuses (`_Wire`)."""

    def test_changed_bytes_are_read_as_protobuf_and_cell_py_read_them(self) -> None:
        rng = random.Random(5678)
        outcomes: dict[str, int] = {}
        for file in FILES:
            original = file.read_bytes()
            for _ in range(500 if len(original) < 20_000 else 20):
                data = bytearray(original)
                for _ in range(rng.randrange(1, 4)):
                    if not data:
                        break
                    at = rng.randrange(len(data))
                    change = rng.random()
                    if change < 0.6:
                        data[at] = rng.randrange(256)
                    elif change < 0.8:
                        data.insert(at, rng.randrange(256))
                    else:
                        del data[at]
                changed = bytes(data)
                expected = python(changed, "")
                found = tree(changed, "")
                if found != expected:
                    differences, written = _differences(changed)
                    if expected[:2] == ("refused", "DecodeError"):
                        # buffa read what protobuf refused: a tag of more
                        # than five bytes, which, written in its fewest,
                        # protobuf reads as the tree read it.
                        self.assertIn("overlong tag", differences, changed.hex())
                        self.assertEqual(found, python(written, ""), changed.hex())
                        kind = "lenient"
                    else:
                        # Protobuf parsed it, where buffa refused it.
                        self.assertEqual(
                            found[:2], ("refused", "DecodeError"), expected[:3]
                        )
                        self.assertTrue(
                            differences & {"mistyped", "overlong varint"}, changed.hex()
                        )
                        kind = "strict"
                else:
                    kind = expected[0] if expected[0] == "made" else expected[1]
                outcomes[kind] = outcomes.get(kind, 0) + 1
        # The changes reach each outcome, so that each is compared.
        for kind in ["made", "DecodeError", "ValueError"]:
            self.assertGreater(outcomes.get(kind, 0), 20, outcomes)


if __name__ == "__main__":
    for file in _files():
        if file.name.endswith("_circuit.binpb"):
            CIRCUITS[file.name.removesuffix("_circuit.binpb")] = file
        else:
            FILES.append(file)
    unittest.main(argv=sys.argv[:1])
