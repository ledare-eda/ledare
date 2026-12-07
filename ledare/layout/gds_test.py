# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests writing cells to GDS, by reading the files back with gdstk, and
by what gdstk wrote of them, gds.py's writer before the crate `cell_gds`
kept here as the oracle (`_gdstk_library`): of the cells below and of seeded
random cells, the same bytes where no net has a relaxed strip, and where one
has, the same labels and references and on each layer the same region, the
crate's unions being polygons of their own form (`outlines`); and of cells
drawn elsewhere, seeded files of every unit among them, what each cell holds
(`assert_same_content`), as gdstk held it. The comparisons with gdstk's
files run on x86-64 alone, whose gdstk wrote the files that the crate writes
on every machine: an Apple-silicon Mac's gdstk rounds 76 of them otherwise,
where the crate's 498 are the same bytes there (2026-11-27). On every
machine, the crate's files of each case are held to a digest of them
(`WRITTEN`), which the comparisons hold on x86-64."""

from __future__ import annotations

import hashlib
import math
import platform
import random
import struct
import tempfile
import threading
import unittest
from collections import Counter
from collections.abc import Collection, Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any, cast

import gdstk

from ledare.layout import _core, cell_pb2, gds, names
from ledare.layout.cell import Cell, Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing

# A GDS rectangle: layer, datatype and corners in nm.
_Box = tuple[int, int, int, int, int, int]


def _nm(value: float) -> int:
    """`value`, in nm, which must be a whole number of them (up to the
    rounding of gdstk's transformations, when it flattens a cell)."""
    if abs(value - round(value)) > 1e-6:
        raise AssertionError(f"{value} is not a whole number of nm")
    return round(value)


def _box(polygon: gdstk.Polygon) -> _Box:
    """A polygon read in nm, which must be a rectangle."""
    (x0, y0), (x1, y1) = polygon.bounding_box()
    if polygon.size != 4 or abs(polygon.area() - (x1 - x0) * (y1 - y0)) > 1e-6:
        raise AssertionError(f"{polygon.points} is not a rectangle")
    return polygon.layer, polygon.datatype, _nm(x0), _nm(y0), _nm(x1), _nm(y1)


def _cells(library: gdstk.Library) -> dict[str, gdstk.Cell]:
    return {c.name: c for c in library.cells if isinstance(c, gdstk.Cell)}


def _property(element: gdstk.Label | gdstk.Reference, attribute: int) -> str:
    """A GDS property of `element`, without the NULs that pad GDS strings to
    an even length; "" if it has none."""
    return str(element.get_gds_property(attribute) or "").rstrip("\0")


def _is_net_label(label: gdstk.Label) -> bool:
    return _property(label, names.NET_LABEL_PROPERTY) == names.NET_LABEL


def _pin_labels(cell: gdstk.Cell) -> list[gdstk.Label]:
    return [label for label in cell.labels if not _is_net_label(label)]


def _child() -> Cell:
    cell = Cell("child")
    cell.add("m1", Rect(0, 0, 1000, 200), "a")
    cell.add("m1", Rect(700, 400, 900, 600), "mid")
    cell.add("m1", Rect(0, 400, 600, 600), "mid")
    cell.add("poly", Rect(100, -300, 250, 500), "g")
    # On the net of its taps, as `Layout.finish` gives an n-well its net.
    cell.add("nwell", Rect(-505, -500, 1500, 705), "w")
    cell.pin("a", "m1", Rect(0, 0, 145, 200))
    cell.freeze()
    return cell


def _top(child: Cell) -> Cell:
    top = Cell("top")
    # Far from the origin, where micrometers as floats would lose
    # nanometers.
    top.add("m2", Rect(-123_456_785, 5, 987_654_320, 305), "x")
    top.pin("x", "m2", Rect(0, 5, 300, 305))
    top.add("m2", Rect(0, 1000, 1000, 1200), "y")
    top.place("X1", child).orient(mirror=True).move(1000, 2000)
    top.place("X2", child).orient(90).move(-500, 300)
    top.place("X3", child).orient(270, mirror=True).move(-7005, -3)
    top.freeze()
    return top


# gds.py's units, which the oracle's own `gds`, a layer's, hides.
_UNIT, _PRECISION = gds.UNIT, gds.PRECISION


def _gdstk_um(nm: int) -> float:
    return nm / 1000


def _gdstk_library(top: Cell, tech: Tech) -> gdstk.Library:
    """`top` and the cells it places, as a gdstk library, as gds.py made it
    before the crate `cell_gds`: the oracle that the crate's bytes are held
    to."""
    result = gdstk.Library(unit=_UNIT, precision=_PRECISION)
    made: dict[str, gdstk.Cell] = {}
    cells = top.cells()
    # A subcell's cell is a cut of its placer's block, which its placer
    # flattens; no GDS holds it, alone or placed (stick_format.md,
    # "Subcells").
    subcells = sorted(name for name, cell in cells.items() if cell.subcell)
    if subcells:
        raise ValueError(
            f"{top.name}: the subcell's cell {', '.join(subcells)}, a cut of its "
            "block, which no GDS holds: its placer flattens it"
        )
    # External cells first, with the cells they contain.
    for name in sorted(cells):
        cell = cells[name]
        if cell.external is None:
            continue
        gds, cell_name = cell.external
        if cell_name != name:
            raise ValueError(f"external cell {cell_name} must be named {name}")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "external.gds"
            path.write_bytes(gds)
            external = gdstk.read_gds(str(path), unit=_UNIT)
        found = {c.name: c for c in external.cells if isinstance(c, gdstk.Cell)}
        if name not in found:
            raise ValueError(f"the GDS of external cell {name} has no cell {name}")
        for dependency in [found[name], *found[name].dependencies(True)]:
            if not isinstance(dependency, gdstk.Cell):
                raise ValueError(f"external cell {name} refers to a missing cell")
            # A subcell named like one of Ledare's cells would be written in
            # its place.
            if dependency.name in made or (
                dependency.name != name and dependency.name in cells
            ):
                raise ValueError(f"two cells are named {dependency.name}")
            made[dependency.name] = dependency
            result.add(dependency)

    def make(cell: Cell) -> gdstk.Cell:
        known = made.get(cell.name)
        if known is not None:
            return known
        out = gdstk.Cell(cell.name)
        made[cell.name] = out
        by_net: dict[tuple[str, str], list[Shape]] = {}
        merged_keys = {
            (shape.layer, shape.net)
            for shape in cell.shapes
            if shape.relaxed_strip and shape.layer in (*tech.metals, "poly")
        }
        for shape in cell.shapes:
            key = (shape.layer, shape.net)
            if key in merged_keys:
                by_net.setdefault(key, []).append(shape)
        emitted: set[tuple[str, str]] = set()
        for shape in cell.shapes:
            gds = tech.layer(shape.layer).gds
            key = (shape.layer, shape.net)
            if key in merged_keys:
                if key in emitted:
                    continue
                emitted.add(key)
                rectangles = [
                    gdstk.rectangle(
                        (_gdstk_um(part.rect.x0), _gdstk_um(part.rect.y0)),
                        (_gdstk_um(part.rect.x1), _gdstk_um(part.rect.y1)),
                    )
                    for part in by_net[key]
                ]
                out.add(
                    *gdstk.boolean(
                        rectangles,
                        [],
                        "or",
                        precision=0.001,
                        layer=gds.layer,
                        datatype=gds.datatype,
                    )
                )
                continue
            r = shape.rect
            out.add(
                gdstk.rectangle(
                    (_gdstk_um(r.x0), _gdstk_um(r.y0)),
                    (_gdstk_um(r.x1), _gdstk_um(r.y1)),
                    layer=gds.layer,
                    datatype=gds.datatype,
                )
            )
        for pin in cell.pins:
            layer = tech.layer(pin.layer)
            if not layer.HasField("pin") or not layer.HasField("label"):
                raise ValueError(f"{tech.name} has no pin layers for {pin.layer}")
            r = pin.rect
            out.add(
                gdstk.rectangle(
                    (_gdstk_um(r.x0), _gdstk_um(r.y0)),
                    (_gdstk_um(r.x1), _gdstk_um(r.y1)),
                    layer=layer.pin.layer,
                    datatype=layer.pin.datatype,
                )
            )
            out.add(
                gdstk.Label(
                    pin.net,
                    (_gdstk_um(r.cx), _gdstk_um(r.cy)),
                    layer=layer.label.layer,
                    texttype=layer.label.datatype,
                )
            )
        for net, (shape, x, y) in sorted(_gdstk_labelled(cell, tech).items()):
            gds = tech.layer(shape.layer).gds
            label = gdstk.Label(
                net,
                (_gdstk_um(x), _gdstk_um(y)),
                layer=gds.layer,
                texttype=gds.datatype,
            )
            label.set_gds_property(names.NET_LABEL_PROPERTY, names.NET_LABEL)
            out.add(label)
        for instance in cell.instances:
            t = instance.transform
            reference = gdstk.Reference(
                make(instance.cell),
                (_gdstk_um(t.x), _gdstk_um(t.y)),
                rotation=t.rotation * 3.141592653589793 / 180,
                x_reflection=t.mirror,
            )
            reference.set_gds_property(names.INSTANCE_NAME_PROPERTY, instance.name)
            out.add(reference)
        if cell.external is None:
            result.add(out)
        return out

    make(top)
    return result


def _gdstk_labelled(cell: Cell, tech: Tech) -> dict[str, tuple[Shape, int, int]]:
    """The shape of each of `cell`'s nets that its label goes on, and where:
    of a net with metal, the lowest-left of its shapes on the lowest metal
    it has one on, at its centre snapped down; of a net without metal, the
    first of its diffusion's shapes, lowest-left first, that has a grid
    point strictly inside it shrunk to the grid, at that rectangle's centre
    snapped down, and neither inside nor on the cell's poly, a ValueError
    where none has; as the crate labels them since step 3 of
    proposals/done/uncontacted_stacks.md. Nets with pins have none: their pins'
    labels name them, and Magic joins pieces with the same label, so a
    second label would hide a break between them from LVS."""
    pins = {pin.net for pin in cell.pins}
    chosen: dict[str, Shape] = {}
    diffusion: dict[str, list[Shape]] = {}
    poly = [shape.rect for shape in cell.shapes if shape.layer == "poly"]

    def key(shape: Shape) -> tuple[int, int, int, int, int]:
        r = shape.rect
        return (tech.metals.index(shape.layer), r.y0, r.x0, r.y1, r.x1)

    for shape in cell.shapes:
        if not shape.net or shape.net in pins:
            continue
        if shape.layer == "diff":
            diffusion.setdefault(shape.net, []).append(shape)
        if shape.layer not in tech.metals:
            continue
        known = chosen.get(shape.net)
        if known is None or key(shape) < key(known):
            chosen[shape.net] = shape
    found = {
        net: (shape, tech.snap_down(shape.rect.cx), tech.snap_down(shape.rect.cy))
        for net, shape in chosen.items()
    }

    def place(shape: Shape) -> tuple[int, int] | None:
        r = shape.rect
        x0, y0 = tech.snap_up(r.x0), tech.snap_up(r.y0)
        x1, y1 = tech.snap_down(r.x1), tech.snap_down(r.y1)
        x, y = tech.snap_down((x0 + x1) // 2), tech.snap_down((y0 + y1) // 2)
        if not (x0 < x < x1 and y0 < y < y1):
            return None
        if any(p.x0 <= x <= p.x1 and p.y0 <= y <= p.y1 for p in poly):
            return None
        return x, y

    for net, shapes in diffusion.items():
        if net in chosen:
            continue
        ordered = sorted(
            shapes, key=lambda s: (s.rect.y0, s.rect.x0, s.rect.y1, s.rect.x1)
        )
        places = [(shape, at) for shape in ordered if (at := place(shape)) is not None]
        if not places:
            raise ValueError(f"{cell.name}: net {net} has no room for its label")
        shape, (x, y) = places[0]
        found[net] = (shape, x, y)
    return found


def _gdstk_bytes(top: Cell, tech: Tech) -> bytes:
    """The file that gds.py wrote of `top` through gdstk."""
    path = Path(tempfile.mkdtemp()) / "gdstk.gds"
    _gdstk_library(top, tech).write_gds(str(path), timestamp=gds.TIMESTAMP)
    return path.read_bytes()


def _bytes(top: Cell, tech: Tech) -> bytes:
    path = Path(tempfile.mkdtemp()) / "cell_gds.gds"
    gds.write(top, tech, path)
    return path.read_bytes()


class WriteTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tech = Tech(pdk_testing.load("sky130A"))
        self.child = _child()
        self.top = _top(self.child)
        self.path = Path(tempfile.mkdtemp()) / "top.gds"
        gds.write(self.top, self.tech, self.path)
        # Read in nm.
        self.library = gdstk.read_gds(str(self.path), unit=1e-9)
        self.cells = _cells(self.library)

    def _expected(
        self, shapes: Collection[Shape], pins: Collection[Pin]
    ) -> Counter[_Box]:
        boxes: Counter[_Box] = Counter()
        for shape in shapes:
            layer = self.tech.layer(shape.layer).gds
            r = shape.rect
            boxes[(layer.layer, layer.datatype, r.x0, r.y0, r.x1, r.y1)] += 1
        for pin in pins:
            layer = self.tech.layer(pin.layer).pin
            r = pin.rect
            boxes[(layer.layer, layer.datatype, r.x0, r.y0, r.x1, r.y1)] += 1
        return boxes

    def test_units(self) -> None:
        self.assertEqual(gdstk.gds_units(str(self.path)), (1e-6, 1e-9))

    def test_the_file_has_a_fixed_time(self) -> None:
        """Not the time of writing, so that the same cell gives the same
        file and Bazel can cache what is made from it."""
        data = self.path.read_bytes()
        # The HEADER record (6 bytes), then BGNLIB: its length, its type and
        # the library's modification and access times, as 2-byte numbers
        # (years since 1900).
        self.assertEqual(data[8:10], b"\x01\x02")
        times = struct.unpack(">12h", data[10:34])
        self.assertEqual(times, (100, 1, 1, 0, 0, 0) * 2)

    def test_one_top_cell(self) -> None:
        self.assertEqual([cell.name for cell in self.library.top_level()], ["top"])
        self.assertEqual(sorted(self.cells), ["child", "top"])

    def test_shapes_and_pins_on_the_pdks_layers(self) -> None:
        for cell in (self.child, self.top):
            with self.subTest(cell.name):
                polygons = self.cells[cell.name].polygons
                self.assertEqual(
                    Counter(_box(p) for p in polygons),
                    self._expected(cell.shapes, cell.pins),
                )
        # By hand: SKY130's met1 is 68/20, its pins 68/16.
        boxes = {_box(p) for p in self.cells["child"].polygons}
        self.assertIn((68, 20, 0, 0, 1000, 200), boxes)
        self.assertIn((68, 16, 0, 0, 145, 200), boxes)

    def test_labels_at_the_pins_centres(self) -> None:
        for cell in (self.child, self.top):
            with self.subTest(cell.name):
                labels = [
                    (label.text, label.layer, label.texttype, *label.origin)
                    for label in _pin_labels(self.cells[cell.name])
                ]
                expected = [
                    (
                        pin.net,
                        self.tech.layer(pin.layer).label.layer,
                        self.tech.layer(pin.layer).label.datatype,
                        pin.rect.cx,
                        pin.rect.cy,
                    )
                    for pin in cell.pins
                ]
                self.assertEqual(labels, expected)
        # SKY130's met1 labels are on 68/5; the pin's centre rounds down.
        self.assertEqual(
            [
                (lb.layer, lb.texttype, *lb.origin)
                for lb in _pin_labels(self.cells["child"])
            ],
            [(68, 5, 72, 100)],
        )

    def test_a_label_for_each_net(self) -> None:
        """On the net's lowest-left shape on its lowest metal, marked as a
        net's, not a pin's; nets only on other layers (poly, a well's) have
        none, so a well's net reaches no label, and nor do the nets of pins,
        which their pins' labels name: two labels on pieces of a net that
        aren't connected would join them in LVS."""
        labels = {
            name: sorted(
                (label.text, label.layer, label.texttype, *label.origin)
                for label in cell.labels
                if _is_net_label(label)
            )
            for name, cell in self.cells.items()
        }
        self.assertEqual(
            labels,
            {
                # SKY130's met1 is 68/20, met2 69/20.
                "child": [("mid", 68, 20, 300, 500)],
                "top": [("y", 69, 20, 500, 1100)],
            },
        )

    def test_a_net_without_metal_is_labelled_on_its_diffusion(self) -> None:
        """A region of diffusion drawn without a contact, x, has no metal:
        its label is on its diffusion, on the PDK's drawing layer of it
        (gf180mcuD's COMP 22/0, sky130A's diff 65/20), at the lowest-left
        shape's centre snapped down, inside the region, marked as a net's;
        y, on diffusion and metal, is labelled on its metal as before; the
        oracle's labels are the same."""
        for pdk, by_hand in (("gf180mcuD", (22, 0)), ("sky130A", (65, 20))):
            with self.subTest(pdk=pdk):
                tech = Tech(pdk_testing.load(pdk))
                diff = tech.layer("diff").gds
                self.assertEqual((diff.layer, diff.datatype), by_hand)
                cell = Cell("stack")
                cell.add("diff", Rect(390, 0, 650, 360), "x")
                cell.add("diff", Rect(280, 0, 390, 360), "x")
                cell.add("diff", Rect(-1000, 0, -500, 360), "y")
                cell.add("m1", Rect(800, 400, 1000, 600), "y")
                cell.freeze()
                labels = {
                    label.text: (label.layer, label.texttype, *label.origin)
                    for label in _cells(
                        gdstk.read_gds(str(self._written(cell, tech)), unit=1e-9)
                    )["stack"].labels
                    if _is_net_label(label)
                }
                m1 = tech.layer("m1").gds
                self.assertEqual(
                    labels,
                    {
                        "x": (*by_hand, 335, 180),
                        "y": (m1.layer, m1.datatype, 900, 500),
                    },
                )
                # Inside the region, off its edges.
                _, _, x, y = labels["x"]
                self.assertTrue(280 < x < 390 and 0 < y < 360, (x, y))
                oracle = {
                    label.text: (label.layer, label.texttype, *label.origin)
                    for label in _read(_gdstk_bytes(cell, tech))["stack"].labels
                    if _is_net_label(label)
                }
                self.assertEqual(labels, oracle)

    def test_a_tiled_region_is_labelled_strictly_inside_its_diffusion(
        self,
    ) -> None:
        """A label at a grid point strictly inside the first rectangle of a
        net's diffusion, lowest-left first, shrunk to the grid, and off the
        cell's poly, as the oracle's: x tiled as three rectangles of one
        union, the lowest-left a grid step square, whose centre snapped down
        is the union's corner; the same with that square grown a nanometre
        off the grid, where its centre is inside it as drawn but on its corner once
        shrunk to the grid; and x retiled so that the first rectangle with
        room spans the left gate's channel, its centre under the gate's
        poly. And a net whose diffusion is strips a grid step wide, none of
        which has room, has no file."""
        tiled = (
            Rect(-105, 780, -100, 785),
            Rect(-100, 780, 105, 1200),
            Rect(-105, 785, -100, 1200),
        )
        off_grid = (Rect(-106, 779, -100, 785), *tiled[1:])
        channel = (
            Rect(-105, 780, -100, 1200),
            Rect(-105, 790, 105, 1200),
            Rect(-100, 780, 105, 785),
            Rect(-100, 785, 105, 790),
            Rect(-225, 785, -95, 795),
        )
        cases = (("tiled", tiled, 990), ("off_grid", off_grid, 990))
        for pdk in ("gf180mcuD", "sky130A"):
            tech = Tech(pdk_testing.load(pdk))
            diff = tech.layer("diff").gds
            for name, rects, y in (*cases, ("channel", channel, 995)):
                with self.subTest(pdk=pdk, case=name):
                    cell = Cell(name)
                    if name == "channel":
                        cell.add("poly", Rect(-255, 500, -105, 1500), "a")
                        cell.add("diff", Rect(-255, 780, -105, 1200), "")
                    for rect in rects:
                        cell.add("diff", rect, "x")
                    cell.freeze()
                    labels = [
                        (label.text, label.layer, label.texttype, *label.origin)
                        for label in _cells(
                            gdstk.read_gds(str(self._written(cell, tech)), unit=1e-9)
                        )[name].labels
                    ]
                    self.assertEqual(labels, [("x", diff.layer, diff.datatype, 0, y)])
                    oracle = [
                        (label.text, label.layer, label.texttype, *label.origin)
                        for label in _read(_gdstk_bytes(cell, tech))[name].labels
                    ]
                    self.assertEqual(labels, oracle)
            with self.subTest(pdk=pdk, case="strips"):
                strips = Cell("strips")
                strips.add("diff", Rect(0, 0, 5, 360), "x")
                strips.add("diff", Rect(5, 0, 10, 360), "x")
                strips.freeze()
                with self.assertRaisesRegex(
                    ValueError, "strips: net x has no metal, so its label goes on"
                ):
                    self._written(strips, tech)

    def _written(self, cell: Cell, tech: Tech) -> Path:
        path = Path(tempfile.mkdtemp()) / f"{cell.name}.gds"
        gds.write(cell, tech, path)
        return path

    def test_references_carry_instance_names(self) -> None:
        self.assertCountEqual(
            [
                _property(reference, names.INSTANCE_NAME_PROPERTY)
                for reference in self.cells["top"].references
            ],
            ["X1", "X2", "X3"],
        )

    def test_references(self) -> None:
        references = {
            (
                reference.cell.name,
                *map(_nm, reference.origin),
                round(math.degrees(reference.rotation)) % 360,
                reference.x_reflection,
                reference.magnification,
            )
            for reference in self.cells["top"].references
        }
        self.assertEqual(
            references,
            {
                ("child", 1000, 2000, 0, True, 1.0),
                ("child", -500, 300, 90, False, 1.0),
                ("child", -7005, -3, 270, True, 1.0),
            },
        )

    def test_flattened_shapes_are_where_the_cell_says(self) -> None:
        """GDS references transform as Ledare's placements do."""
        polygons = self.cells["top"].get_polygons()
        pins = list(self.top.pins)
        for instance in self.top.instances:
            pins += instance.pins()
        expected = self._expected([shape for _, shape in self.top.flat()], pins)
        self.assertEqual(Counter(_box(p) for p in polygons), expected)

    def test_pins_need_pin_layers(self) -> None:
        cell = Cell("c")
        cell.add("poly", Rect(0, 0, 150, 150), "g")
        cell.pin("g", "poly", Rect(0, 0, 150, 150))
        cell.freeze()
        with self.assertRaisesRegex(ValueError, "sky130A has no pin layers for poly"):
            gds.library(cell, self.tech)


def _external_gds(name: str, sub: str) -> bytes:
    """A GDS file with cell `name`, which places cell `sub`."""
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    inner = library.new_cell(sub)
    inner.add(gdstk.rectangle((0, 0), (1, 2), layer=68, datatype=20))
    outer = library.new_cell(name)
    outer.add(gdstk.Reference(inner, (3, 0)))
    outer.add(gdstk.rectangle((0, 0), (0.5, 0.5), layer=69, datatype=20))
    path = Path(tempfile.mkdtemp()) / "external.gds"
    library.write_gds(str(path))
    return path.read_bytes()


# GDS records, written by hand, for files of what gdstk didn't write: other
# units, every kind of element, and what no file should hold.


def _record(kind: int, data_type: int, payload: bytes = b"") -> bytes:
    return struct.pack(">HBB", 4 + len(payload), kind, data_type) + payload


def _real(value: float) -> bytes:
    """The GDS real of `value`, exactly: a sign, a base-16 exponent and a
    56-bit fraction, which holds a float's 53 bits."""
    if value == 0:
        return bytes(8)
    sign, value, exponent = (0x80 if value < 0 else 0), abs(value), 64
    while value >= 1:
        value, exponent = value / 16, exponent + 1
    while value < 1 / 16:
        value, exponent = value * 16, exponent - 1
    return bytes([sign | exponent]) + int(value * (1 << 56)).to_bytes(7, "big")


def _real_value(real: bytes) -> float:
    fraction = int.from_bytes(real[1:], "big")
    value = float(fraction) * 2.0 ** (4 * ((real[0] & 0x7F) - 64) - 56)
    return -value if real[0] & 0x80 else value


def _string(kind: int, text: bytes) -> bytes:
    return _record(kind, 6, text + b"\0" * (len(text) % 2))


def _xy(*points: tuple[int, int]) -> bytes:
    return _record(0x10, 3, b"".join(struct.pack(">ii", x, y) for x, y in points))


def _gds_file(metres: bytes, structures: list[tuple[str, list[bytes]]]) -> bytes:
    """A file of `structures`, each its name and its elements' records,
    whose database unit is the real `metres`."""
    dates = struct.pack(">12h", *([99, 1, 1, 0, 0, 0] * 2))
    body = b"".join(
        _record(0x05, 2, dates)
        + _string(0x06, name.encode())
        + b"".join(elements)
        + _record(0x07, 0)
        for name, elements in structures
    )
    header = _record(0x00, 2, struct.pack(">h", 600)) + _record(0x01, 2, dates)
    units = _record(0x03, 5, _real(1e-3) + metres)
    return header + _string(0x02, b"lib") + units + body + _record(0x04, 0)


def _boundary(layer: int, *points: tuple[int, int], properties: bytes = b"") -> bytes:
    return (
        _record(0x08, 0)
        + _record(0x0D, 2, struct.pack(">h", layer))
        + _record(0x0E, 2, struct.pack(">h", 0))
        + _xy(*points, points[0])
        + properties
        + _record(0x11, 0)
    )


def _sref(name: str, x: int, y: int) -> bytes:
    return (
        _record(0x0A, 0) + _string(0x12, name.encode()) + _xy((x, y)) + _record(0x11, 0)
    )


def _strans(rng: random.Random) -> bytes:
    """A transform at random: its flags, absolute bits among them, a
    magnification, one of a fraction of 56 bits too, and an angle."""
    flags = rng.choice([0, 0x8000]) | rng.choice([0, 0, 0x0004, 0x0002, 0x0006])
    out = _record(0x1A, 1, struct.pack(">H", flags))
    if rng.random() < 0.5:
        fraction = rng.randrange(1 << 52, 1 << 56).to_bytes(7, "big")
        out += _record(
            0x1B, 5, rng.choice([_real(2.5), _real(0.5), b"\x41" + fraction])
        )
    if rng.random() < 0.7:
        angle = rng.choice(
            [0.0, 90.0, 180.0, 270.0, 30.0, 45.0, rng.uniform(-360, 360)]
        )
        out += _record(0x1C, 5, _real(angle))
    return out


def _seeded_external(rng: random.Random, metres: bytes) -> bytes:
    """A file of cell `ext`, which places `sub_a`, which places `sub_b`, and
    of `unplaced`, at the database unit `metres`: polygons closed and not, of
    up to 199 vertices, boxes, nodes, paths of every type, labels and
    references of every transform, arrays along their axes and not, of
    pitches of no whole unit too, properties, ELFLAGS, PLEX and STRCLASS,
    and coordinates halfway between two nm."""
    factor = _real_value(metres) / 1e-6 * 1000
    reach = min(2**30, int(2**27 / factor))

    def coordinate() -> int:
        value = rng.randrange(-reach, reach)
        # Halfway, where the unit is a decimal fraction of a nm.
        return value - value % 5 if rng.random() < 0.5 else value

    def point() -> tuple[int, int]:
        return coordinate(), coordinate()

    def element(kind: int, records: bytes) -> bytes:
        flags = _record(0x26, 1, b"\0\1") if rng.random() < 0.2 else b""
        plex = _record(0x2F, 3, struct.pack(">i", 7)) if rng.random() < 0.2 else b""
        # Attributes given twice among them, of which gdstk held the last.
        properties = b"".join(
            _record(
                0x2B,
                2,
                struct.pack(">h", rng.choice([1, 2, 61, rng.randrange(1, 128)])),
            )
            + _string(0x2C, rng.choice([b"a", b"ab", b"net", b"X12"]))
            for _ in range(rng.randrange(0, 4))
        )
        return _record(kind, 0) + flags + plex + records + properties + _record(0x11, 0)

    def layered(datatype_kind: int) -> bytes:
        layer = _record(0x0D, 2, struct.pack(">h", rng.randrange(1, 4)))
        return layer + _record(datatype_kind, 2, struct.pack(">h", rng.randrange(0, 3)))

    def drawn() -> list[bytes]:
        out: list[bytes] = []
        for _ in range(rng.randrange(1, 8)):
            count = rng.choice([3, 4, 7, rng.randrange(3, 200)])
            x, y = point()
            step = max(1, reach // 4000)
            vertices = [
                (
                    x + int(step * 50 * math.cos(2 * math.pi * k / count)) + k % 3,
                    y + int(step * 50 * math.sin(2 * math.pi * k / count)),
                )
                for k in range(count)
            ]
            closing = [vertices[0]] if rng.random() < 0.7 else []
            out.append(element(0x08, layered(0x0E) + _xy(*vertices, *closing)))
        for _ in range(rng.randrange(0, 3)):
            (x, y), w, h = point(), rng.randrange(1, 900), rng.randrange(1, 900)
            corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)]
            out.append(element(0x2D, layered(0x2E) + _xy(*corners)))
        for _ in range(rng.randrange(0, 2)):
            out.append(element(0x15, layered(0x2A) + _xy(point())))
        for _ in range(rng.randrange(0, 4)):
            records = layered(0x0E)
            # Type 3 and -1 among them, which gdstk read as 4's ends.
            kind = rng.choice([None, 0, 1, 2, 3, 4, -1])
            if kind is not None:
                records += _record(0x21, 2, struct.pack(">h", kind))
            # A WIDTH always, as gdstk gave a path without one the width of
            # the path before it (`test_a_path_without_width_is_of_none`).
            width = rng.randrange(0, 2000) * rng.choice([1, 1, -1])
            records += _record(0x0F, 3, struct.pack(">i", width))
            for extension in (0x30, 0x31):
                if rng.random() < 0.5:
                    records += _record(
                        extension, 3, struct.pack(">i", rng.randrange(-900, 900))
                    )
            x, y = point()
            spine = [(x, y)]
            for _ in range(rng.randrange(1, 5)):
                # Steps of a unit or two among them, which gdstk's tolerance
                # may drop.
                step = rng.choice([rng.randrange(-900, 900), 1, -1, 2])
                x, y = (x + step, y) if rng.random() < 0.5 else (x, y + step)
                spine.append((x, y))
            out.append(element(0x09, records + _xy(*spine)))
        for _ in range(rng.randrange(0, 4)):
            records = layered(0x16)
            if rng.random() < 0.8:
                anchor = rng.choice([0, 1, 2, 4, 5, 6, 8, 9, 10])
                records += _record(
                    0x17, 1, struct.pack(">H", anchor | rng.choice([0, 0x10, 0x30]))
                )
            if rng.random() < 0.3:
                records += _record(0x21, 2, struct.pack(">h", 1))
                records += _record(0x0F, 3, struct.pack(">i", 50))
            if rng.random() < 0.6:
                records += _strans(rng)
            text = rng.choice([b"a", b"vdd", b"net_with_a_longer_name"])
            out.append(element(0x0C, records + _xy(point()) + _string(0x19, text)))
        return out

    def placing(name: str) -> list[bytes]:
        out: list[bytes] = []
        for _ in range(rng.randrange(1, 4)):
            transform = _strans(rng) if rng.random() < 0.6 else b""
            records = _string(0x12, name.encode()) + transform
            out.append(element(0x0A, records + _xy(point())))
        for _ in range(rng.randrange(1, 5)):
            # Its vectors along the axes, which a quarter turn keeps, or along
            # a diagonal, under a turn of 45°, or skewed.
            angle = rng.choice([None, 0.0, 90.0, 180.0, 270.0, 45.0, 30.0])
            flags = rng.choice([0, 0x8000])
            transform = (
                b""
                if angle is None
                else (
                    _record(0x1A, 1, struct.pack(">H", flags))
                    + _record(0x1C, 5, _real(angle))
                )
            )
            columns, rows = rng.randrange(1, 5), rng.randrange(1, 5)
            a, b = rng.randrange(-900, 900), rng.randrange(-900, 900)
            shape = rng.choice(["axes", "axes", "diagonal", "skewed"])
            if shape == "axes":
                v1, v2 = ((a, 0), (0, b)) if rng.random() < 0.7 else ((0, a), (b, 0))
            elif shape == "diagonal":
                v1, v2 = (a, a), (-b, b)
            else:
                v1, v2 = (a, rng.randrange(-90, 90)), (rng.randrange(-90, 90), b)
            x, y = point()
            # A pitch of no whole unit, where the end isn't the count's.
            extra = rng.choice([0, 0, 1, -2])
            ends = (
                (x + columns * v1[0] + extra, y + columns * v1[1]),
                (x + rows * v2[0], y + rows * v2[1] + extra),
            )
            colrow = _record(0x13, 2, struct.pack(">hh", columns, rows))
            records = _string(0x12, name.encode()) + transform + colrow
            out.append(element(0x0B, records + _xy((x, y), *ends)))
        return out

    classed = _record(0x34, 1, b"\0\1")
    file = _gds_file(
        metres,
        [
            ("sub_b", drawn()),
            ("unplaced", drawn()),
            ("sub_a", [*drawn(), *placing("sub_b")]),
            ("ext", [*drawn(), *placing("sub_a"), *placing("sub_b")]),
        ],
    )
    # STRCLASS after `sub_a`'s name, which gdstk didn't keep.
    named = _string(0x06, b"sub_a")
    return file.replace(named, named + classed, 1)


class RelaxedStripTest(unittest.TestCase):
    """Where G13 added metal to a net on a layer, its shapes there are one
    polygon each where they touch, so that a polygon deck sees the wider
    line as one conductor; other nets' and layers' shapes stay
    rectangles."""

    @staticmethod
    def relaxed() -> Cell:
        cell = Cell("relaxed")
        cell.add("m3", Rect(0, 0, 280, 2000), "a")
        cell.add("m3", Rect(280, 0, 310, 2000), "a", relaxed_strip=True)
        cell.add("m3", Rect(-15, 500, 0, 1500), "a", relaxed_strip=True)
        cell.add("m3", Rect(1000, 0, 1280, 2000), "a")
        cell.add("m3", Rect(2000, 0, 2280, 2000), "b")
        cell.add("m2", Rect(0, 0, 280, 2000), "a")
        cell.add("poly", Rect(0, 0, 180, 1000), "g")
        cell.add("poly", Rect(-40, 800, 220, 1100), "g", relaxed_strip=True)
        cell.freeze()
        return cell

    def test_a_nets_strips_and_lines_are_written_as_their_union(self) -> None:
        tech = Tech(pdk_testing.load("gf180mcuD"))
        cell = self.relaxed()
        path = Path(tempfile.mkdtemp()) / "relaxed.gds"
        gds.write(cell, tech, path)
        written = _cells(gdstk.read_gds(str(path), unit=1e-9))["relaxed"]
        m3 = tech.layer("m3").gds
        poly = tech.layer("poly").gds
        a = sorted(
            (round(p.area()), p.size)
            for p in written.polygons
            if (p.layer, p.datatype) == (m3.layer, m3.datatype)
            and p.bounding_box()[0][0] < 1500
        )
        # The union's outline: 8 corners, around the line and both strips.
        self.assertEqual(a, [(280 * 2000, 4), (280 * 2000 + 30 * 2000 + 15 * 1000, 8)])
        self.assertIn(
            (m3.layer, m3.datatype, 2000, 0, 2280, 2000),
            {_box(p) for p in written.polygons if p.size == 4},
        )
        self.assertEqual(
            sorted(
                p.size
                for p in written.polygons
                if (p.layer, p.datatype) == (poly.layer, poly.datatype)
            ),
            [8],
        )
        m2 = tech.layer("m2").gds
        self.assertIn(
            (m2.layer, m2.datatype, 0, 0, 280, 2000),
            {_box(p) for p in written.polygons if p.size == 4},
        )


class ExternalTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tech = Tech(pdk_testing.load("sky130A"))

    @staticmethod
    def top(*cells: Cell) -> Cell:
        top = Cell("top")
        for index, cell in enumerate(cells):
            top.place(f"X{index}", cell).move(10_000 * index, 0)
        top.freeze()
        return top

    def test_external_cells_come_with_their_subcells(self) -> None:
        pin = Pin("p", "m1", Rect(0, 0, 500, 500))
        external = Cell.from_gds("ext", _external_gds("ext", "ext_sub"), [pin])
        library = gds.library(self.top(external, _child()), self.tech)
        cells = _cells(library)
        self.assertEqual(sorted(cells), ["child", "ext", "ext_sub", "top"])
        self.assertEqual([cell.name for cell in library.top_level()], ["top"])
        self.assertEqual(
            [reference.cell.name for reference in cells["ext"].references], ["ext_sub"]
        )
        self.assertEqual(
            [(p.layer, p.datatype) for p in cells["ext_sub"].polygons], [(68, 20)]
        )
        # The external cell is as drawn: its pins are only for placing it.
        self.assertEqual(
            [(p.layer, p.datatype) for p in cells["ext"].polygons], [(69, 20)]
        )
        self.assertEqual(cells["ext"].labels, [])

    def test_the_gds_must_have_the_cell(self) -> None:
        external = Cell.from_gds("ext", _external_gds("other", "sub"), [])
        with self.assertRaisesRegex(ValueError, "external cell ext has no cell ext"):
            gds.library(self.top(external), self.tech)

    def test_the_cell_must_be_named_after_the_module(self) -> None:
        external = Cell.from_gds("ext", _external_gds("ext", "sub"), [])
        external.external = (_external_gds("other", "sub"), "other")
        with self.assertRaisesRegex(
            ValueError, "external cell other must be named ext"
        ):
            gds.library(self.top(external), self.tech)

    def test_subcells_of_one_name_are_an_error(self) -> None:
        first = Cell.from_gds("first", _external_gds("first", "via"), [])
        second = Cell.from_gds("second", _external_gds("second", "via"), [])
        with self.assertRaisesRegex(ValueError, "two cells are named via"):
            gds.library(self.top(first, second), self.tech)

    def test_a_subcell_cant_have_the_name_of_a_cell(self) -> None:
        external = Cell.from_gds("ext", _external_gds("ext", "child"), [])
        with self.assertRaisesRegex(ValueError, "two cells are named child"):
            gds.library(self.top(external, _child()), self.tech)

    def refused(self, data: bytes, error: type[Exception], words: str) -> None:
        """A cell drawn elsewhere of the GDS `data` refused in `words`, its
        start, by `write`."""
        top = self.top(Cell.from_gds("ext", data, []))
        with self.assertRaises(error) as raised:
            gds.write(top, self.tech, Path(tempfile.mkdtemp()) / "refused.gds")
        self.assertTrue(str(raised.exception).startswith(words), str(raised.exception))

    # Where gdstk kept what no file should hold, a refusal of the crate's.

    def test_a_reference_to_a_missing_cell_is_refused(self) -> None:
        # gdstk wrote it, a reference to no cell of the file.
        data = _gds_file(_real(1e-9), [("ext", [_sref("gone", 0, 0)])])
        self.refused(data, ValueError, "external cell ext refers to a missing cell")

    def test_a_cell_that_places_itself_is_refused(self) -> None:
        # gdstk crashed on it.
        data = _gds_file(
            _real(1e-9), [("ext", [_sref("sub", 0, 0)]), ("sub", [_sref("ext", 1, 1)])]
        )
        self.refused(
            data,
            ValueError,
            "the GDS of external cell ext has a cell that places itself: ext",
        )

    def test_a_nul_inside_a_propertys_value_is_refused(self) -> None:
        # gdstk kept the bytes; no GDS string holds a NUL but in its padding.
        valued = _record(0x2B, 2, struct.pack(">h", 2)) + _string(0x2C, b"A\0B")
        data = _gds_file(
            _real(1e-9),
            [("ext", [_boundary(1, (0, 0), (1, 0), (1, 1), properties=valued)])],
        )
        self.refused(
            data,
            ValueError,
            "the GDS of external cell ext: not a GDS file: PROPVALUE of property 2 of a "
            "BOUNDARY in structure `ext` has a NUL inside its text, which no GDS string "
            "holds: a NUL pads a string after its text alone, at byte ",
        )

    def test_a_coordinate_scaled_past_32_bits_is_refused(self) -> None:
        # gdstk wrote its low 32 bits: here 10 nm units of 2**31 - 1.
        data = _gds_file(
            _real(1e-8), [("ext", [_boundary(1, (0, 0), (2**31 - 1, 0), (0, 1))])]
        )
        self.refused(
            data,
            OverflowError,
            "external cell ext: a polygon on GDS layer 1/0 at 21474836470 nm, past the 32 "
            "bits that a GDS coordinate holds",
        )

    def test_a_polygon_of_more_than_199_vertices_is_refused_where_they_are_cut(
        self,
    ) -> None:
        # gdstk cut it into pieces; `library`, which gdstk gave whole, has it
        # whole.
        ring = [(k, k * k % 97) for k in range(300)]
        data = _gds_file(
            _real(1e-9), [("sub", [_boundary(1, *ring)]), ("ext", [_sref("sub", 0, 0)])]
        )
        self.refused(
            data,
            ValueError,
            "external cell ext's cell sub: its polygon on GDS layer 1/0 has 300 vertices, "
            "more than the 199 that a polygon of the file has, and a cell drawn "
            "elsewhere's polygons aren't cut into pieces",
        )
        top = self.top(Cell.from_gds("ext", data, []))
        (polygon,) = _cells(gds.library(top, self.tech))["sub"].polygons
        self.assertEqual(polygon.size, 300)
        (theirs,) = _cells(_gdstk_library(top, self.tech))["sub"].polygons
        self.assertEqual(theirs.size, 300)

    def test_an_array_of_no_column_is_refused(self) -> None:
        # gdstk divided by its count.
        array = (
            _record(0x0B, 0)
            + _string(0x12, b"sub")
            + _record(0x13, 2, struct.pack(">hh", 0, 2))
            + _xy((0, 0), (0, 0), (0, 40))
            + _record(0x11, 0)
        )
        data = _gds_file(_real(1e-9), [("sub", []), ("ext", [array])])
        self.refused(
            data,
            ValueError,
            "external cell ext: an array of 0 columns and 2 rows of sub, where an array "
            "has one of each at least",
        )

    def test_a_unit_that_isnt_a_length_is_refused(self) -> None:
        data = _gds_file(_real(0.0), [("ext", [])])
        self.refused(
            data,
            ValueError,
            "the GDS of external cell ext: its database unit, 0 m, isn't a length",
        )

    def test_the_first_collision_met_depth_first_is_named(self) -> None:
        # gdstk's order was its hash map's, which named `top` here.
        data = _gds_file(
            _real(1e-9),
            [
                ("ext", [_sref("child", 0, 0), _sref("top", 0, 0)]),
                ("child", []),
                ("top", []),
            ],
        )
        top = self.top(Cell.from_gds("ext", data, []), _child())
        with self.assertRaisesRegex(ValueError, "^two cells are named child$"):
            gds.write(top, self.tech, Path(tempfile.mkdtemp()) / "collides.gds")

    def test_a_polygon_of_fewer_than_3_vertices_is_refused(self) -> None:
        # gdstk dropped it.
        data = _gds_file(_real(1e-9), [("ext", [_boundary(1, (0, 0), (5, 0))])])
        self.refused(
            data,
            ValueError,
            "external cell ext: its polygon on GDS layer 1/0 has 2 vertices, fewer than "
            "the 3 that a polygon has",
        )

    def test_a_paths_width_of_the_least_int32_is_refused(self) -> None:
        # gdstk negated it, which 32 bits don't hold.
        records = (
            _record(0x0D, 2, struct.pack(">h", 1))
            + _record(0x0E, 2, struct.pack(">h", 0))
            + _record(0x0F, 3, struct.pack(">i", -(2**31)))
        )
        path = _record(0x09, 0) + records + _xy((0, 0), (100, 100)) + _record(0x11, 0)
        self.refused(
            _gds_file(_real(1e-10), [("ext", [path])]),
            ValueError,
            "external cell ext: a path on GDS layer 1/0 of width -2147483648, whose "
            "magnitude no width of 32 bits holds",
        )

    def test_an_array_past_the_files_budget_is_refused(self) -> None:
        # gdstk wrote its billion placements.
        array = (
            _record(0x0B, 0)
            + _string(0x12, b"sub")
            + _record(0x13, 2, struct.pack(">hh", 32767, 32767))
            + _xy((0, 0), (32767, 32767), (-32767, 32767))
            + _record(0x11, 0)
        )
        self.refused(
            _gds_file(_real(1e-9), [("sub", []), ("ext", [array])]),
            ValueError,
            "external cell ext: an array of 32767 columns and 32767 rows of sub, whose "
            "vectors lie along neither axis of the cell that it places, would be written "
            "as 1073676289 references of 30062936092 bytes, more than the 67108864 left",
        )

    def test_a_path_without_width_is_of_none(self) -> None:
        """A path without WIDTH is of width 0, as the format reads it,
        where gdstk gave it the width of the path that it read before it,
        as an absolute width."""

        def path(width: bytes, y: int) -> bytes:
            layer = _record(0x0D, 2, struct.pack(">h", 1)) + _record(0x0E, 2, b"\0\0")
            return (
                _record(0x09, 0)
                + layer
                + width
                + _xy((0, y), (100, y))
                + _record(0x11, 0)
            )

        wide = path(_record(0x0F, 3, struct.pack(">i", 45)), 0)
        data = _gds_file(_real(1e-9), [("ext", [wide, path(b"", 10)])])
        top = self.top(Cell.from_gds("ext", data, []))

        def widths(written: bytes) -> list[float]:
            # A GDS's paths are read as FlexPaths.
            paths = [cast(gdstk.FlexPath, p) for p in _read(written)["ext"].paths]
            return [path.widths()[0][0] for path in paths]

        self.assertEqual(widths(_bytes(top, self.tech)), [45, 0])
        self.assertEqual(widths(_gdstk_bytes(top, self.tech)), [45, 45])

    def test_a_file_that_isnt_a_gds_is_refused_in_the_crates_words(self) -> None:
        self.refused(b"", ValueError, "the GDS of external cell ext: not a GDS file: ")


def _random_cells(rng: random.Random, tech: Tech, relaxed: bool) -> Cell:
    """A top cell of shapes, pins and placements of random cells, two
    levels deep, on the PDK's layers, far from the origin too; where
    `relaxed`, some of their nets' metal and poly with relaxed strips."""
    pinned = [
        layer.name
        for layer in tech.rules.layers
        if layer.HasField("pin") and layer.HasField("label")
    ]
    layers = [*tech.metals, "poly", "nwell", *pinned]
    nets = ["", "a", "b", "vdd", "sé", "net_with_a_longer_name"]

    def drawn(name: str, children: list[Cell]) -> Cell:
        cell = Cell(name)
        span = rng.choice([1_000, 50_000, 2_000_000_000])
        for _ in range(rng.randrange(0, 30)):
            x, y = rng.randrange(-span, span), rng.randrange(-span, span)
            rect = Rect(x, y, x + rng.randrange(1, 900), y + rng.randrange(1, 900))
            cell.add(
                rng.choice(layers),
                rect,
                rng.choice(nets),
                relaxed_strip=relaxed and rng.random() < 0.2,
            )
        # Touching strips of one net, so that unions are of several.
        for _ in range(rng.randrange(0, 4)):
            x, y = rng.randrange(-span, span), rng.randrange(-span, span)
            layer, net = rng.choice([*tech.metals, "poly"]), rng.choice(nets)
            for k in range(rng.randrange(1, 6)):
                cell.add(
                    layer,
                    Rect(x + 100 * k, y, x + 100 * k + 150, y + 30 * (k + 1)),
                    net,
                    relaxed_strip=relaxed and k % 2 == 1,
                )
        for _ in range(rng.randrange(0, 3)):
            x, y = rng.randrange(-span, span), rng.randrange(-span, span)
            rect = Rect(x, y, x + rng.randrange(1, 900), y + rng.randrange(1, 900))
            cell.pin(rng.choice(nets[1:]), rng.choice(pinned), rect)
        for index, child in enumerate(children):
            cell.place(f"X{index}", child).orient(
                rng.choice([0, 90, 180, 270]), rng.random() < 0.5
            ).move(rng.randrange(-span, span), rng.randrange(-span, span))
        cell.freeze()
        return cell

    leaves = [drawn(f"leaf{k}", []) for k in range(rng.randrange(1, 3))]
    middle = drawn("middle", [rng.choice(leaves) for _ in range(rng.randrange(0, 3))])
    return drawn("top", [middle, *rng.sample(leaves, len(leaves)), middle])


def _read(data: bytes) -> dict[str, gdstk.Cell]:
    path = Path(tempfile.mkdtemp()) / "read.gds"
    path.write_bytes(data)
    return _cells(gdstk.read_gds(str(path), unit=1e-9))


def _properties(element: Any) -> list[tuple[object, ...]]:
    """`element`'s GDS properties, each its attribute and its value without
    the NULs after its text, which pad it."""
    return [
        (number, value.rstrip(b"\0") if isinstance(value, bytes) else value)
        for _, number, value in element.properties
    ]


def _placements(cell: gdstk.Cell) -> list[tuple[object, ...]]:
    """What `cell`'s references place, an array's each: the cell placed,
    its origin, rotation, magnification and reflection, and the
    reference's properties."""
    found: list[tuple[object, ...]] = []
    for r in cell.references:
        name = r.cell.name if isinstance(r.cell, gdstk.Cell) else r.cell
        offsets = r.repetition.get_offsets() if r.repetition.size else [(0.0, 0.0)]
        for dx, dy in offsets:
            found.append(
                (name, r.origin[0] + dx, r.origin[1] + dy)
                + (r.rotation, r.magnification, r.x_reflection, *_properties(r))
            )
    return sorted(found, key=repr)


# Whether this machine is x86-64, whose gdstk writes the files that the
# crate writes on every machine, and to which the cases hold them. An
# Apple-silicon Mac's gdstk rounds an array's and a turned or scaled
# reference's figures otherwise (the hashes of the files of every case,
# gdstk's and the crate's, on both machines, 2026-11-27).
X86 = platform.machine().lower() in ("x86_64", "amd64")

# The digest of each case's files of the crate's, in turn (`GdstkTest.ours`),
# which the case holds to gdstk's files on x86-64, and to this on every
# machine. A case whose files change, which its comparisons with gdstk hold
# on x86-64, has its new digest in its failure there.
WRITTEN = {
    "test_a_coordinate_past_32_bits_is_refused": (
        "70d5ef2f94ab26d4af4aa3ee66d3ba15513bf381626d1ad4c3107a2f433c9149"
    ),
    "test_a_missing_rectangle_under_a_union_is_found": (
        "3addb7f420e79a0351ed3876295f28fca16b27f6e079cd1ce9a281bc2c060ef1"
    ),
    "test_a_name_is_its_last_structures": (
        "c5111eee690e21b3b42f1967d120d6994cd3debc8c79215e35fd758bb9f93313"
    ),
    "test_a_propertys_padding_is_no_part_of_its_value": (
        "1b084060a3528f5e30cb7f144e69505a2b32c05359f673459cc0163570e28354"
    ),
    "test_a_rectangle_split_in_two_is_found": (
        "9fcc865c4f26ee21cac0df66cd8b91b0cc5f8435ba520636f70daf5d14a16bfd"
    ),
    "test_a_union_of_many_vertices_is_cut_in_the_file": (
        "bad287bf4d54658bef23cfe49621ec64a6017be824342bd5a273f7c6247f003c"
    ),
    "test_an_array_off_the_origin_is_as_the_format_places_it": (
        "d6c75104d7be9f7d3234706ac021326372f6de625e875dfdf42a23eb997bf645"
    ),
    "test_an_arrays_points_are_rounded_as_gdstk_summed_them": (
        "bc732db39a7eacb57b2a7f6a16b68e9a7ab483e0ddca7834136ad2ee887f7f3b"
    ),
    "test_cells_drawn_elsewhere": (
        "6b20ae0cdae60d877b30082e8bb8a623657649dcc020e3f3da604491b6021f03"
    ),
    "test_paths_and_arrays_where_gdstk_wrote_them_otherwise": (
        "219caddc782901076b73c8771f5250738ea9fd700917656c69470d7ead699692"
    ),
    "test_random_cells": (
        "c62cfb3c388c3cca4b5aac895d1f66cc4b8f4a06badeac27a29dcde77b6ae53a"
    ),
    "test_seeded_cells_drawn_elsewhere_in_every_unit": (
        "83caea43471163d0c9ee614fc77800dbb314b66822d3d8789e74ea77b8e1c499"
    ),
    "test_the_cells_here": (
        "b220b6da815a883185d20455d9f3c58f6d6a3521bd13a6c3ce0425128cbe7035"
    ),
    "test_the_content_is_compared": (
        "e98c917cef0c6e558c34b2191d534791427d00a286f5c54cda43cb9718fc4368"
    ),
}


class GdstkTest(unittest.TestCase):
    """The crate's file is the bytes that gdstk wrote of the same cells,
    but the unions of relaxed strips, which cover what gdstk's covered, and
    the cells drawn elsewhere, which hold what gdstk's held: on x86-64,
    whose gdstk wrote the files that the crate writes on every machine; and
    on every machine, the crate's files are those of `WRITTEN`'s digests."""

    def setUp(self) -> None:
        self._written = hashlib.sha256()
        self._partial = False

    @contextmanager
    def subTest(self, msg: Any = None, **params: Any) -> Iterator[None]:
        """unittest's subtest, which also notes that the case's digest is
        partial where the subtest failed or errored, as its files may then
        be fewer than the case writes (`assert_written`). A skip leaves the
        digest held, so that no skip hides a file that moved, and a subtest
        that skipped before it wrote fails the digest, as a case that
        wrote less should. Without a `msg`, unittest's own default names
        the subtest, as `None` would be shown as one."""
        context = (
            super().subTest(**params) if msg is None else super().subTest(msg, **params)
        )
        with context:
            try:
                yield
            except unittest.SkipTest:
                raise
            except BaseException:
                self._partial = True
                raise

    def ours(self, top: Cell, tech: Tech) -> bytes:
        """The crate's file of `top`, which the case's digest takes."""
        data = _bytes(top, tech)
        self._written.update(hashlib.sha256(data).digest())
        return data

    def assert_written(self) -> None:
        """The crate's files of the case, in turn, are those of its digest
        in `WRITTEN`, on every machine; not held where a subtest failed, as
        the digest is then partial, and the subtest's failure says why, so
        that no replacement digest of a partial case is printed (commit 6c2044a0f's
        review)."""
        if self._partial:
            return
        self.assertEqual(
            self._written.hexdigest(),
            WRITTEN.get(self._testMethodName),
            "the crate's files of the case moved: where its comparisons with "
            "gdstk pass, on x86-64, give WRITTEN its digest",
        )

    def assert_same_content(self, new: bytes, old: bytes) -> None:
        """The same cells, and in each what it holds: on each GDS layer, of
        the polygons of each list of properties, the same region; the same
        paths, each as gdstk reads it; the
        same labels, each its text, layers, position, anchor, transform and
        properties; and the same placements, an array's each. The proposal's
        gate for a cell drawn elsewhere, whose bytes may differ: its records'
        order, an array written as one or as its placements, a path's
        records that hold what their absence would."""
        mine, gdstks = _read(new), _read(old)
        self.assertEqual(sorted(mine), sorted(gdstks))
        for name, cell in mine.items():
            theirs = gdstks[name]

            def shapes(c: gdstk.Cell) -> dict[tuple[object, ...], list[gdstk.Polygon]]:
                """Each region of polygons by its GDS layer and the
                properties that its polygons carry, so that two polygons'
                properties exchanged differ."""
                found: dict[tuple[object, ...], list[gdstk.Polygon]] = {}
                for p in c.polygons:
                    key = (p.layer, p.datatype, *_properties(p))
                    found.setdefault(key, []).append(p)
                return found

            def paths(c: gdstk.Cell) -> list[tuple[object, ...]]:
                """Each path as gdstk reads it: its layers, its ends and
                extensions, its spine, its widths, whether they scale, and
                its properties; exactly, as a path's polygons, wide and of
                short steps, can cross themselves, which a region's
                comparison doesn't hold to itself."""
                found = []
                for path in c.paths:
                    held = cast(gdstk.FlexPath, path)
                    found.append(
                        (tuple(held.layers), tuple(held.datatypes), held.ends)
                        + (held.spine().tolist(), held.widths().tolist())
                        + (held.scale_width, *_properties(held))
                    )
                return sorted(found, key=repr)

            def labels(c: gdstk.Cell) -> list[tuple[object, ...]]:
                return sorted(
                    (
                        (lb.text, lb.layer, lb.texttype, tuple(lb.origin), lb.anchor)
                        + (lb.rotation, lb.magnification, lb.x_reflection)
                        + tuple(_properties(lb))
                        for lb in c.labels
                    ),
                    key=repr,
                )

            regions, others = shapes(cell), shapes(theirs)
            self.assertEqual(sorted(regions, key=repr), sorted(others, key=repr), name)
            for key, polygons in regions.items():
                self.assertEqual(
                    gdstk.boolean(polygons, others[key], "xor"), [], (name, key)
                )
            self.assertEqual(paths(cell), paths(theirs), name)
            self.assertEqual(labels(cell), labels(theirs), name)
            self.assertEqual(_placements(cell), _placements(theirs), name)

    def assert_alike(self, top: Cell, tech: Tech, new: bytes, old: bytes) -> None:
        """The same cells in the same order, and in each every record the
        same and in the same order, its labels and references too, but a
        relaxed strips' union's polygons, which cover, union by union, what
        the union's shapes cover, as commit 73cc0bf44's gate held every block's."""
        mine, gdstks = _read(new), _read(old)
        self.assertEqual(list(mine), list(gdstks))
        cells = top.cells()
        united_layers = {*tech.metals, "poly"}
        for name, cell in mine.items():
            theirs = gdstks[name]

            def labels(c: gdstk.Cell) -> list[tuple[object, ...]]:
                return [
                    (lb.text, tuple(lb.origin), lb.layer, lb.texttype, lb.anchor)
                    + (_property(lb, names.NET_LABEL_PROPERTY),)
                    for lb in c.labels
                ]

            def references(c: gdstk.Cell) -> list[tuple[object, ...]]:
                return [
                    (
                        r.cell.name if isinstance(r.cell, gdstk.Cell) else r.cell,
                        tuple(r.origin),
                        r.rotation,
                        r.x_reflection,
                    )
                    + (_property(r, names.INSTANCE_NAME_PROPERTY),)
                    for r in c.references
                ]

            self.assertEqual(labels(cell), labels(theirs))
            self.assertEqual(references(cell), references(theirs))
            drawn = cells.get(name)
            if drawn is None or drawn.external is not None:
                self.assertEqual(
                    [[tuple(q) for q in p.points] for p in cell.polygons],
                    [[tuple(q) for q in p.points] for p in theirs.polygons],
                )
                continue
            # What the cell writes, in order: a rectangle of each shape but
            # the union's, where the union's first shape stood, then each
            # pin's rectangle.
            united = {
                (s.layer, s.net)
                for s in drawn.shapes
                if s.relaxed_strip and s.layer in united_layers
            }
            # Each entry its GDS layer, its rectangles and whether it is a
            # union's, of which only the region is held.
            plan: list[tuple[tuple[int, int], list[Rect], bool]] = []
            seen: set[tuple[str, str]] = set()
            for shape in drawn.shapes:
                key = (shape.layer, shape.net)
                gds_layer = tech.layer(shape.layer).gds
                pair = (gds_layer.layer, gds_layer.datatype)
                if key not in united:
                    plan.append((pair, [shape.rect], False))
                elif key not in seen:
                    seen.add(key)
                    rects = [s.rect for s in drawn.shapes if (s.layer, s.net) == key]
                    plan.append((pair, rects, True))
            for pin in drawn.pins:
                pin_layer = tech.layer(pin.layer).pin
                plan.append(((pin_layer.layer, pin_layer.datatype), [pin.rect], False))
            at = [0, 0]
            for pair, rects, union in plan:
                if not union:
                    # An ordinary shape's or a pin's rectangle: one polygon,
                    # this rectangle, on this layer.
                    (r,) = rects
                    for k, polygons in enumerate((cell.polygons, theirs.polygons)):
                        self.assertLess(at[k], len(polygons), (name, r))
                        self.assertEqual(
                            _box(polygons[at[k]]),
                            (*pair, r.x0, r.y0, r.x1, r.y1),
                            f"{name}: an ordinary rectangle",
                        )
                        at[k] += 1
                    continue
                region = gdstk.boolean(
                    [gdstk.rectangle((r.x0, r.y0), (r.x1, r.y1)) for r in rects],
                    [],
                    "or",
                )
                area = sum(p.area() for p in region)
                for k, polygons in enumerate((cell.polygons, theirs.polygons)):
                    taken: list[gdstk.Polygon] = []
                    while sum(p.area() for p in taken) < area - 0.5:
                        self.assertLess(at[k], len(polygons), (name, rects))
                        polygon = polygons[at[k]]
                        self.assertEqual((polygon.layer, polygon.datatype), pair)
                        taken.append(polygon)
                        at[k] += 1
                    self.assertEqual(
                        gdstk.boolean(taken, region, "xor"), [], (name, rects)
                    )
            self.assertEqual(at, [len(cell.polygons), len(theirs.polygons)], name)

    def test_the_cells_here(self) -> None:
        sky = Tech(pdk_testing.load("sky130A"))
        gf = Tech(pdk_testing.load("gf180mcuD"))
        top = _top(_child())
        plain = self.ours(top, sky)
        relaxed = RelaxedStripTest.relaxed()
        united = self.ours(relaxed, gf)
        if X86:
            self.assertEqual(plain, _gdstk_bytes(top, sky))
            self.assertNotEqual(united, _gdstk_bytes(relaxed, gf))
            self.assert_alike(relaxed, gf, united, _gdstk_bytes(relaxed, gf))
        self.assert_written()

    def test_random_cells(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            tech = Tech(pdk_testing.load(pdk))
            for seed in range(60):
                with self.subTest(pdk=pdk, seed=seed):
                    top = _random_cells(random.Random(seed), tech, relaxed=False)
                    written = self.ours(top, tech)
                    if X86:
                        self.assertEqual(written, _gdstk_bytes(top, tech))
                    top = _random_cells(random.Random(seed), tech, relaxed=True)
                    written = self.ours(top, tech)
                    if X86:
                        self.assert_alike(top, tech, written, _gdstk_bytes(top, tech))
        self.assert_written()

    def test_cells_drawn_elsewhere(self) -> None:
        tech = Tech(pdk_testing.load("sky130A"))
        pin = Pin("p", "m1", Rect(0, 0, 500, 500))
        external = Cell.from_gds("ext", _external_gds("ext", "ext_sub"), [pin])
        top = ExternalTest.top(external, _child())
        written = self.ours(top, tech)
        if X86:
            self.assert_same_content(written, _gdstk_bytes(top, tech))
        # The cells drawn elsewhere first, each before what it places.
        self.assertEqual(list(_read(written)), ["ext", "ext_sub", "child", "top"])
        self.assert_written()

    def test_seeded_cells_drawn_elsewhere_in_every_unit(self) -> None:
        """Seeded files of every kind of element (`_seeded_external`), at
        1 nm, which gdstk kept, and at other units, which it scaled and
        rounded: 0.1 nm, 10 nm, 5 nm, 0.25 nm, 1 um, and units of 56 bits
        of fraction at random, near 1 nm and 0.1 nm."""
        tech = Tech(pdk_testing.load("sky130A"))
        rng = random.Random(23)
        units = [_real(m) for m in (1e-9, 1e-10, 1e-8, 5e-9, 2.5e-10, 1e-6)]
        cases = [(unit, seed) for unit in units for seed in range(30)]
        for seed in range(60):
            exponent = rng.choice([57, 58])
            fraction = rng.randrange(1 << 52, 1 << 56).to_bytes(7, "big")
            cases.append((bytes([exponent]) + fraction, seed))
        for unit, seed in cases:
            with self.subTest(unit=unit.hex(), seed=seed):
                data = _seeded_external(random.Random(seed), unit)
                top = ExternalTest.top(Cell.from_gds("ext", data, []))
                written = self.ours(top, tech)
                if X86:
                    self.assert_same_content(written, _gdstk_bytes(top, tech))
        self.assert_written()

    def test_an_arrays_points_are_rounded_as_gdstk_summed_them(self) -> None:
        """An array along its axes, its end points gdstk's `origin + count *
        pitch`, rounded, which differ from each end scaled alone by a nm in
        these, at 0.1 nm and 0.25 nm."""
        tech = Tech(pdk_testing.load("sky130A"))
        cases = {
            1e-10: [
                (2, -38111, -15885, -1589),
                (4, -15298, -2565, -256),
                (2, 12656, -13945, -1394),
            ],
            2.5e-10: [
                (3, -21219, 26650, 6662),
                (3, 23207, -20138, -5034),
                (4, -36956, 3770, 943),
            ],
        }
        for metres, arrays in cases.items():
            elements = [
                _record(0x0B, 0)
                + _string(0x12, b"sub")
                + _record(0x13, 2, struct.pack(">hh", columns, 1))
                + _xy((origin, 0), (end, 0), (origin, 100))
                + _record(0x11, 0)
                for columns, origin, end, _ in arrays
            ]
            data = _gds_file(
                _real(metres),
                [("sub", [_boundary(1, (0, 0), (9, 0), (9, 9))]), ("ext", elements)],
            )
            top = ExternalTest.top(Cell.from_gds("ext", data, []))
            written = self.ours(top, tech)
            if X86:
                self.assert_same_content(written, _gdstk_bytes(top, tech))
            references = _read(written)["ext"].references
            # An array of a GDS is read with its vectors (`v1`).
            ends: list[int] = []
            for r in references:
                columns, v1 = r.repetition.columns, r.repetition.v1
                assert columns is not None and v1 is not None
                ends.append(round(r.origin[0] + columns * v1[0]))
            self.assertEqual(ends, [end for *_, end in arrays], metres)
        self.assert_written()

    def test_paths_and_arrays_where_gdstk_wrote_them_otherwise(self) -> None:
        """Paths of type 3, which gdstk read as 4's ends with their
        extensions, and of a step of one database unit, which its tolerance
        dropped; and an array at gdstk's cutoff of `|abs(dot) - 1| <
        1e-12`, which it kept, beside one past it."""
        tech = Tech(pdk_testing.load("sky130A"))

        def path(kind: int, *spine: tuple[int, int]) -> bytes:
            records = (
                _record(0x0D, 2, struct.pack(">h", 1))
                + _record(0x0E, 2, struct.pack(">h", 0))
                + _record(0x21, 2, struct.pack(">h", kind))
                + _record(0x0F, 3, struct.pack(">i", 10))
                + _record(0x30, 3, struct.pack(">i", 5))
                + _record(0x31, 3, struct.pack(">i", 7))
            )
            return _record(0x09, 0) + records + _xy(*spine) + _record(0x11, 0)

        def array(end: int) -> bytes:
            return (
                _record(0x0B, 0)
                + _string(0x12, b"sub")
                + _record(0x13, 2, struct.pack(">hh", 7, 2))
                + _xy((0, 0), (end, 10), (0, 100))
                + _record(0x11, 0)
            )

        elements = [
            path(3, (0, 0), (100, 100)),
            path(0, (0, 9), (0, 10), (100, 10)),
            array(7_070_640),
            array(7_070_000),
        ]
        sub = _boundary(1, (0, 0), (9, 0), (9, 9))
        data = _gds_file(_real(1e-9), [("sub", [sub]), ("ext", elements)])
        top = ExternalTest.top(Cell.from_gds("ext", data, []))
        written = self.ours(top, tech)
        if X86:
            self.assert_same_content(written, _gdstk_bytes(top, tech))
        ext = _read(written)["ext"]
        self.assertEqual(
            sorted(r.repetition.size for r in ext.references), [0] * 14 + [14]
        )
        self.assert_written()

    def test_an_array_off_the_origin_is_as_the_format_places_it(self) -> None:
        """An array whose column end's y is 0 and row end's x is 0, off
        the origin: the format's vectors, ((100 - 10)/2, (0 - 20)/2) and
        ((0 - 10)/2, (100 - 20)/2), its last placement at (50, 50), where
        gdstk took them along the axes and put it at (55, 60)."""
        tech = Tech(pdk_testing.load("sky130A"))
        array = (
            _record(0x0B, 0)
            + _string(0x12, b"sub")
            + _record(0x13, 2, struct.pack(">hh", 2, 2))
            + _xy((10, 20), (100, 0), (0, 100))
            + _record(0x11, 0)
        )
        sub = _boundary(1, (0, 0), (9, 0), (9, 9))
        data = _gds_file(_real(1e-9), [("sub", [sub]), ("ext", [array])])
        top = ExternalTest.top(Cell.from_gds("ext", data, []))

        def origins(written: bytes) -> list[tuple[object, ...]]:
            return sorted(p[1:3] for p in _placements(_read(written)["ext"]))

        self.assertEqual(
            origins(self.ours(top, tech)), [(5, 60), (10, 20), (50, 50), (55, 10)]
        )
        if X86:
            self.assertEqual(
                origins(_gdstk_bytes(top, tech)),
                [(10, 20), (10, 60), (55, 20), (55, 60)],
            )
        self.assert_written()

    def test_a_name_is_its_last_structures(self) -> None:
        """Two structures of one name in a file: the last is the cell's, as
        gdstk took it."""
        tech = Tech(pdk_testing.load("sky130A"))
        data = _gds_file(
            _real(1e-9),
            [
                ("sub", [_boundary(1, (0, 0), (1, 0), (1, 1))]),
                ("sub", [_boundary(2, (0, 0), (2, 0), (2, 2))]),
                ("ext", [_sref("sub", 0, 0)]),
            ],
        )
        top = ExternalTest.top(Cell.from_gds("ext", data, []))
        written = self.ours(top, tech)
        if X86:
            self.assert_same_content(written, _gdstk_bytes(top, tech))
        self.assertEqual([p.layer for p in _read(written)["sub"].polygons], [2])
        self.assert_written()

    def test_the_content_is_compared(self) -> None:
        """The comparison of cells drawn elsewhere passes the same content
        in other bytes, gdstk's of the crate's file, and finds a moved
        point, a property, a label's angle, a placement of an array and two
        shapes' properties exchanged."""
        tech = Tech(pdk_testing.load("sky130A"))
        label = (
            _record(0x0C, 0)
            + _record(0x0D, 2, struct.pack(">h", 5))
            + _record(0x16, 2, struct.pack(">h", 2))
            + _record(0x1A, 1, struct.pack(">H", 0))
            + _record(0x1C, 5, _real(30.0))
            + _xy((15, 25))
            + _string(0x19, b"a")
            + _record(0x11, 0)
        )
        array = (
            _record(0x0B, 0)
            + _string(0x12, b"sub")
            + _record(0x13, 2, struct.pack(">hh", 3, 2))
            + _xy((5, 15), (36, 15), (5, 56))
            + _record(0x11, 0)
        )
        square = _boundary(1, (0, 0), (100, 0), (100, 100), (0, 100))

        def valued(x: int, value: bytes) -> bytes:
            named = _record(0x2B, 2, struct.pack(">h", 7)) + _string(0x2C, value)
            corners = (x, 500), (x + 100, 500), (x + 100, 600), (x, 600)
            return _boundary(2, *corners, properties=named)

        two = [valued(0, b"first"), valued(300, b"second")]
        data = _gds_file(
            _real(1e-10), [("sub", [square]), ("ext", [square, label, array, *two])]
        )
        top = ExternalTest.top(Cell.from_gds("ext", data, []))
        written = self.ours(top, tech)

        def edited(change: Any) -> bytes:
            path = Path(tempfile.mkdtemp()) / "edited.gds"
            path.write_bytes(written)
            read = gdstk.read_gds(str(path), unit=1e-9)
            change(_cells(read)["ext"])
            read.write_gds(str(path), timestamp=gds.TIMESTAMP)
            return path.read_bytes()

        def moved(cell: gdstk.Cell) -> None:
            cell.polygons[0].translate(1, 0)

        def valued(cell: gdstk.Cell) -> None:
            cell.polygons[0].set_gds_property(5, "x")

        def turned(cell: gdstk.Cell) -> None:
            cell.labels[0].rotation += 0.5

        def placed(cell: gdstk.Cell) -> None:
            (array,) = cell.references
            array.repetition = gdstk.Repetition(3, 2, v1=(3.1, 0), v2=(0, 4.1))

        def swapped(cell: gdstk.Cell) -> None:
            # The two disjoint polygons on one layer, their properties
            # exchanged: the same region, the same properties, but not of
            # the same shapes.
            first, second = (p for p in cell.polygons if p.layer == 2)
            first.set_gds_property(7, "second")
            second.set_gds_property(7, "first")

        self.assert_same_content(written, edited(lambda cell: None))
        self.assertNotEqual(written, edited(lambda cell: None))
        for change in (moved, valued, turned, placed, swapped):
            with (
                self.subTest(change=change.__name__),
                self.assertRaises(AssertionError),
            ):
                self.assert_same_content(written, edited(change))
        self.assert_written()

    def test_a_union_of_many_vertices_is_cut_in_the_file(self) -> None:
        """A comb's union, of some 400 vertices: one polygon in `library`,
        as gdstk held it, and pieces of 199 vertices at most in the file, as
        gdstk cut it, covering what gdstk's covered."""
        tech = Tech(pdk_testing.load("gf180mcuD"))
        comb = Cell("comb")
        comb.add("m1", Rect(0, 0, 20_000, 280), "a")
        for k in range(100):
            comb.add(
                "m1", Rect(200 * k, 280, 200 * k + 100, 1000), "a", relaxed_strip=True
            )
        comb.freeze()
        m1 = tech.layer("m1").gds

        def sizes(library: gdstk.Library) -> list[int]:
            (cell,) = _cells(library).values()
            return sorted(
                p.size
                for p in cell.polygons
                if (p.layer, p.datatype) == (m1.layer, m1.datatype)
            )

        if X86:
            self.assertEqual(
                sizes(gds.library(comb, tech)), sizes(_gdstk_library(comb, tech))
            )
        (size,) = sizes(gds.library(comb, tech))
        self.assertGreater(size, 199)
        data = self.ours(comb, tech)
        written = _read(data)["comb"].polygons
        self.assertGreater(len(written), 1)
        self.assertLessEqual(max(p.size for p in written), 199)
        if X86:
            self.assert_alike(comb, tech, data, _gdstk_bytes(comb, tech))
        self.assert_written()

    def test_a_propertys_padding_is_no_part_of_its_value(self) -> None:
        """A property's value padded with two NULs, which gdstk kept as its
        bytes, is its text: it is written without them, and compared so."""
        library = gdstk.Library(unit=1e-6, precision=1e-9)
        cell = library.new_cell("ext")
        box = gdstk.rectangle((0, 0), (1, 2), layer=68, datatype=20)
        box.set_gds_property(2, cast(Any, b"AB\0\0"))
        cell.add(box)
        path = Path(tempfile.mkdtemp()) / "nuls.gds"
        library.write_gds(str(path))
        data = path.read_bytes()
        self.assertIn(b"AB\0\0", data)
        tech = Tech(pdk_testing.load("sky130A"))
        top = ExternalTest.top(Cell.from_gds("ext", data, []))
        written = self.ours(top, tech)
        if X86:
            self.assert_same_content(written, _gdstk_bytes(top, tech))
        self.assertNotIn(b"AB\0\0", written)
        self.assertEqual(_properties(_read(written)["ext"].polygons[0]), [(2, b"AB")])
        self.assert_written()

    def test_a_coordinate_past_32_bits_is_refused(self) -> None:
        """A GDS at 1 nm holds coordinates of 32 bits: past them, a cell
        is refused, in `write` and in `library`, where gdstk wrote the low
        32 bits, elsewhere, and its library held them."""
        tech = Tech(pdk_testing.load("sky130A"))
        words = (
            "far: a shape on m1 at 2147483648 nm, past the 32 bits that a GDS "
            "coordinate holds"
        )
        far = Cell("far")
        far.add("m1", Rect(0, 0, 2**31, 10), "a")
        far.freeze()
        with self.assertRaisesRegex(OverflowError, f"^{words}$"):
            gds.write(far, tech, Path(tempfile.mkdtemp()) / "far.gds")
        with self.assertRaisesRegex(OverflowError, f"^{words}$"):
            gds.library(far, tech)
        # The last that 32 bits hold is written.
        edge = Cell("edge")
        edge.add("m1", Rect(-(2**31), 0, 2**31 - 1, 10), "a")
        edge.freeze()
        boxes = {_box(p) for p in _read(self.ours(edge, tech))["edge"].polygons}
        self.assertIn((68, 20, -(2**31), 0, 2**31 - 1, 10), boxes)
        self.assert_written()

    def test_a_missing_rectangle_under_a_union_is_found(self) -> None:
        """A rectangle of another net, under a union on its layer: a file
        without it covers the same region on that layer, and is still
        found to differ, as each record is held in its order."""
        tech = Tech(pdk_testing.load("gf180mcuD"))

        def cell(under: bool) -> Cell:
            drawn = Cell("under")
            drawn.add("m1", Rect(0, 0, 2000, 2000), "a")
            drawn.add("m1", Rect(2000, 0, 2100, 2000), "a", relaxed_strip=True)
            if under:
                drawn.add("m1", Rect(500, 500, 600, 600), "b")
            drawn.freeze()
            return drawn

        under, bare = self.ours(cell(True), tech), self.ours(cell(False), tech)
        if X86:
            self.assert_alike(cell(True), tech, under, _gdstk_bytes(cell(True), tech))
        with self.assertRaises(AssertionError):
            self.assert_alike(cell(True), tech, under, bare)
        self.assert_written()

    def test_a_rectangle_split_in_two_is_found(self) -> None:
        """A file whose one ordinary rectangle is written as two halves
        that cover it, its every other record as written, is found to
        differ by that rectangle: each ordinary shape is one polygon, held
        to its box, where an oracle of regions alone took the halves."""
        tech = Tech(pdk_testing.load("gf180mcuD"))
        whole = Cell("split")
        whole.add("m1", Rect(0, 0, 2000, 2000), "a", relaxed_strip=True)
        whole.add("m2", Rect(0, 0, 1000, 1000), "b")
        whole.freeze()
        written = self.ours(whole, tech)
        if X86:
            self.assert_alike(whole, tech, written, _gdstk_bytes(whole, tech))
        # The same file, but that b's rectangle, its last polygon, is two
        # halves, written in its place.
        path = Path(tempfile.mkdtemp()) / "split.gds"
        path.write_bytes(written)
        library = gdstk.read_gds(str(path), unit=1e-9)
        (split,) = library.cells
        assert isinstance(split, gdstk.Cell)
        last = split.polygons[-1]
        self.assertEqual(_box(last)[2:], (0, 0, 1000, 1000))
        split.remove(last)
        for x0, x1 in ((0, 500), (500, 1000)):
            split.add(
                gdstk.rectangle(
                    (x0, 0), (x1, 1000), layer=last.layer, datatype=last.datatype
                )
            )
        library.write_gds(str(path), timestamp=gds.TIMESTAMP)
        halves = path.read_bytes()
        self.assertEqual(
            [lb.text for lb in _read(halves)["split"].labels],
            [lb.text for lb in _read(written)["split"].labels],
        )
        with self.assertRaisesRegex(AssertionError, "split: an ordinary rectangle"):
            self.assert_alike(whole, tech, written, halves)
        self.assert_written()

    def test_a_hierarchy_of_any_depth_on_a_small_stack(self) -> None:
        """20,000 cells, each placing the next, written by `_core.gds_file`
        on a thread of a 128 KiB stack: the crate walks the hierarchy with
        a stack of its own, not a call for each level."""
        tech = Tech(pdk_testing.load("sky130A"))
        depth = 20_000
        library = cell_pb2.Library(top="c0", pdk="sky130A")
        for k in range(depth):
            cell = library.cells.add(name=f"c{k}")
            cell.geometry.SetInParent()
            if k + 1 < depth:
                cell.geometry.placements.add(name="X1", cell=f"c{k + 1}")
        data = library.SerializeToString()
        found: list[bytes] = []

        def run() -> None:
            found.append(_core.gds_file(data, tech._core, True))

        previous = threading.stack_size(128 * 1024)
        try:
            thread = threading.Thread(target=run)
            thread.start()
            thread.join()
        finally:
            threading.stack_size(previous)
        (written,) = found
        names = [cell.name for cell in _read(written).values()]
        self.assertEqual(len(names), depth)
        self.assertEqual((names[0], names[-1]), (f"c{depth - 1}", "c0"))

    def test_refusals(self) -> None:
        """What `_core.gds_file` refuses before reading anything: values
        of other types than gds.py gives it."""
        tech = Tech(pdk_testing.load("sky130A"))
        cells = _child().library("sky130A")
        bad = cast(Any, bytearray(cells.SerializeToString()))
        with self.assertRaisesRegex(TypeError, "library must be bytes, not bytearray"):
            _core.gds_file(bad, tech._core, True)
        # The library first, then the rules.
        with self.assertRaisesRegex(TypeError, "library must be bytes, not bytearray"):
            _core.gds_file(bad, cast(Any, None), True)
        with self.assertRaisesRegex(TypeError, "tech must be a _core.Tech, not Tech"):
            _core.gds_file(cells.SerializeToString(), cast(Any, tech), True)
        with self.assertRaisesRegex(TypeError, "fractured must be a bool, not int"):
            _core.gds_file(cells.SerializeToString(), tech._core, cast(Any, 1))
        with self.assertRaisesRegex(ValueError, "the cells' Library"):
            _core.gds_file(b"\xff", tech._core, True)
        # Of several bad arguments, the first in that order, and `fractured`
        # before the library's bytes are decoded.
        nothing = cast(Any, None)
        with self.assertRaisesRegex(TypeError, "library must be bytes, not bytearray"):
            _core.gds_file(bad, nothing, nothing)
        with self.assertRaisesRegex(
            TypeError, "tech must be a _core.Tech, not NoneType"
        ):
            _core.gds_file(cells.SerializeToString(), nothing, nothing)
        with self.assertRaisesRegex(
            TypeError, "fractured must be a bool, not NoneType"
        ):
            _core.gds_file(b"\xff", tech._core, nothing)


if __name__ == "__main__":
    unittest.main()
