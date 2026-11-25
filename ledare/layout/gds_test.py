"""Tests writing cells to GDS, by reading the files back with gdstk, and
by what gdstk wrote of them, gds.py's writer before the crate `cell_gds`
kept here as the oracle (`_gdstk_library`): of the cells below, of seeded
random cells and of cells drawn elsewhere, the same bytes where no net has a
relaxed strip, and where one has, the same labels and references and on
each layer the same region, the crate's unions being polygons of their own
form (`outlines`)."""

from __future__ import annotations

import math
import random
import struct
import tempfile
import threading
import unittest
from collections import Counter
from collections.abc import Collection
from pathlib import Path
from typing import Any, cast

import gdstk

from ledare.layout import _core, cell_pb2, gds, names
from ledare.layout.cell import Cell, Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib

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
        for net, shape in sorted(_gdstk_labelled(cell, tech).items()):
            gds = tech.layer(shape.layer).gds
            r = shape.rect
            label = gdstk.Label(
                net,
                (_gdstk_um(tech.snap_down(r.cx)), _gdstk_um(tech.snap_down(r.cy))),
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


def _gdstk_labelled(cell: Cell, tech: Tech) -> dict[str, Shape]:
    """The shape of each of `cell`'s nets that its label goes on: one on the
    lowest metal the net has a shape on, the lowest-left of them. Nets with
    pins have none: their pins' labels name them, and Magic joins pieces
    with the same label, so a second label would hide a break between them
    from LVS."""
    pins = {pin.net for pin in cell.pins}
    chosen: dict[str, Shape] = {}

    def key(shape: Shape) -> tuple[int, int, int, int, int]:
        r = shape.rect
        return (tech.metals.index(shape.layer), r.y0, r.x0, r.y1, r.x1)

    for shape in cell.shapes:
        if not shape.net or shape.net in pins or shape.layer not in tech.metals:
            continue
        known = chosen.get(shape.net)
        if known is None or key(shape) < key(known):
            chosen[shape.net] = shape
    return chosen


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
        self.tech = Tech(pdk_lib.load("sky130A"))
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
        tech = Tech(pdk_lib.load("gf180mcuD"))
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
        self.tech = Tech(pdk_lib.load("sky130A"))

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


class GdstkTest(unittest.TestCase):
    """The crate's file is the bytes that gdstk wrote of the same cells,
    but the unions of relaxed strips, which cover what gdstk's covered."""

    def assert_alike(self, top: Cell, tech: Tech, new: bytes, old: bytes) -> None:
        """The same cells in the same order, and in each every record the
        same and in the same order, its labels and references too, but a
        relaxed strips' union's polygons, which cover, union by union, what
        the union's shapes cover, as MR !1208's gate held every block's."""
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
        sky = Tech(pdk_lib.load("sky130A"))
        gf = Tech(pdk_lib.load("gf180mcuD"))
        top = _top(_child())
        self.assertEqual(_bytes(top, sky), _gdstk_bytes(top, sky))
        relaxed = RelaxedStripTest.relaxed()
        self.assertNotEqual(_bytes(relaxed, gf), _gdstk_bytes(relaxed, gf))
        self.assert_alike(relaxed, gf, _bytes(relaxed, gf), _gdstk_bytes(relaxed, gf))

    def test_random_cells(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            tech = Tech(pdk_lib.load(pdk))
            for seed in range(60):
                with self.subTest(pdk=pdk, seed=seed):
                    top = _random_cells(random.Random(seed), tech, relaxed=False)
                    self.assertEqual(_bytes(top, tech), _gdstk_bytes(top, tech))
                    top = _random_cells(random.Random(seed), tech, relaxed=True)
                    self.assert_alike(
                        top, tech, _bytes(top, tech), _gdstk_bytes(top, tech)
                    )

    def test_cells_drawn_elsewhere(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        pin = Pin("p", "m1", Rect(0, 0, 500, 500))
        external = Cell.from_gds("ext", _external_gds("ext", "ext_sub"), [pin])
        top = ExternalTest.top(external, _child())
        self.assertEqual(_bytes(top, tech), _gdstk_bytes(top, tech))

    def test_a_union_of_many_vertices_is_cut_in_the_file(self) -> None:
        """A comb's union, of some 400 vertices: one polygon in `library`,
        as gdstk held it, and pieces of 199 vertices at most in the file, as
        gdstk cut it, covering what gdstk's covered."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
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

        self.assertEqual(
            sizes(gds.library(comb, tech)), sizes(_gdstk_library(comb, tech))
        )
        (size,) = sizes(gds.library(comb, tech))
        self.assertGreater(size, 199)
        written = _read(_bytes(comb, tech))["comb"].polygons
        self.assertGreater(len(written), 1)
        self.assertLessEqual(max(p.size for p in written), 199)
        self.assert_alike(comb, tech, _bytes(comb, tech), _gdstk_bytes(comb, tech))

    def test_cells_drawn_elsewhere_as_gdstk_wrote_them(self) -> None:
        """Each record as gdstk wrote it, though reading it into the gds
        crate's values and writing them again would change it: a
        property's value padded with two NULs, which its string ends
        before, and one with a NUL inside, which no string holds."""
        library = gdstk.Library(unit=1e-6, precision=1e-9)
        cell = library.new_cell("ext")
        for value in (b"AB\0\0", b"A\0B"):
            box = gdstk.rectangle((0, 0), (1, 2), layer=68, datatype=20)
            box.set_gds_property(2, cast(Any, value))
            cell.add(box)
        path = Path(tempfile.mkdtemp()) / "nuls.gds"
        library.write_gds(str(path))
        data = path.read_bytes()
        self.assertIn(b"AB\0\0", data)
        self.assertIn(b"A\0B", data)
        tech = Tech(pdk_lib.load("sky130A"))
        top = ExternalTest.top(Cell.from_gds("ext", data, []))
        written = _bytes(top, tech)
        self.assertEqual(written, _gdstk_bytes(top, tech))
        self.assertIn(b"AB\0\0", written)

    def test_a_coordinate_past_32_bits_is_refused(self) -> None:
        """A GDS at 1 nm holds coordinates of 32 bits: past them, a cell
        is refused, in `write` and in `library`, where gdstk wrote the low
        32 bits, elsewhere, and its library held them."""
        tech = Tech(pdk_lib.load("sky130A"))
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
        boxes = {_box(p) for p in _read(_bytes(edge, tech))["edge"].polygons}
        self.assertIn((68, 20, -(2**31), 0, 2**31 - 1, 10), boxes)

    def test_a_missing_rectangle_under_a_union_is_found(self) -> None:
        """A rectangle of another net, under a union on its layer: a file
        without it covers the same region on that layer, and is still
        found to differ, as each record is held in its order."""
        tech = Tech(pdk_lib.load("gf180mcuD"))

        def cell(under: bool) -> Cell:
            drawn = Cell("under")
            drawn.add("m1", Rect(0, 0, 2000, 2000), "a")
            drawn.add("m1", Rect(2000, 0, 2100, 2000), "a", relaxed_strip=True)
            if under:
                drawn.add("m1", Rect(500, 500, 600, 600), "b")
            drawn.freeze()
            return drawn

        self.assert_alike(
            cell(True), tech, _bytes(cell(True), tech), _gdstk_bytes(cell(True), tech)
        )
        with self.assertRaises(AssertionError):
            self.assert_alike(
                cell(True), tech, _bytes(cell(True), tech), _bytes(cell(False), tech)
            )

    def test_a_rectangle_split_in_two_is_found(self) -> None:
        """A file whose one ordinary rectangle is written as two halves
        that cover it, its every other record as written, is found to
        differ by that rectangle: each ordinary shape is one polygon, held
        to its box, where an oracle of regions alone took the halves."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
        whole = Cell("split")
        whole.add("m1", Rect(0, 0, 2000, 2000), "a", relaxed_strip=True)
        whole.add("m2", Rect(0, 0, 1000, 1000), "b")
        whole.freeze()
        written = _bytes(whole, tech)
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

    def test_a_hierarchy_of_any_depth_on_a_small_stack(self) -> None:
        """20,000 cells, each placing the next, written by `_core.gds_file`
        on a thread of a 128 KiB stack: the crate walks the hierarchy with
        a stack of its own, not a call for each level."""
        tech = Tech(pdk_lib.load("sky130A"))
        depth = 20_000
        library = cell_pb2.Library(top="c0", pdk="sky130A")
        for k in range(depth):
            cell = library.cells.add(name=f"c{k}")
            cell.geometry.SetInParent()
            if k + 1 < depth:
                cell.geometry.placements.add(name="X1", cell=f"c{k + 1}")
        data = library.SerializeToString()
        found: list[bytes] = []

        def unasked() -> bytes:
            raise AssertionError("asked")

        def run() -> None:
            found.append(_core.gds_file(data, tech._core, unasked, True))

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
        tech = Tech(pdk_lib.load("sky130A"))
        cells = _child().library("sky130A")

        def unasked() -> bytes:
            raise AssertionError("asked")

        bad = cast(Any, bytearray(cells.SerializeToString()))
        with self.assertRaisesRegex(TypeError, "library must be bytes, not bytearray"):
            _core.gds_file(bad, tech._core, unasked, True)
        # The library first, then the rules.
        with self.assertRaisesRegex(TypeError, "library must be bytes, not bytearray"):
            _core.gds_file(bad, cast(Any, None), unasked, True)
        with self.assertRaisesRegex(TypeError, "tech must be a _core.Tech, not Tech"):
            _core.gds_file(cells.SerializeToString(), cast(Any, tech), unasked, True)
        with self.assertRaisesRegex(TypeError, "fractured must be a bool, not int"):
            _core.gds_file(cells.SerializeToString(), tech._core, unasked, cast(Any, 1))
        with self.assertRaisesRegex(ValueError, "the cells' Library"):
            _core.gds_file(b"\xff", tech._core, unasked, True)
        # Of several bad arguments, the first in that order, and `fractured`
        # before the library's bytes are decoded.
        nothing = cast(Any, None)
        with self.assertRaisesRegex(TypeError, "library must be bytes, not bytearray"):
            _core.gds_file(bad, nothing, unasked, nothing)
        with self.assertRaisesRegex(
            TypeError, "tech must be a _core.Tech, not NoneType"
        ):
            _core.gds_file(cells.SerializeToString(), nothing, unasked, nothing)
        with self.assertRaisesRegex(
            TypeError, "fractured must be a bool, not NoneType"
        ):
            _core.gds_file(b"\xff", tech._core, unasked, nothing)
        external = Cell.from_gds("ext", _external_gds("ext", "ext_sub"), [])
        placed = ExternalTest.top(external).library("sky130A").SerializeToString()
        with self.assertRaisesRegex(TypeError, "externals' GDS must be bytes, not str"):
            _core.gds_file(placed, tech._core, cast(Any, lambda: "gds"), True)
        with self.assertRaisesRegex(ValueError, "the cells drawn elsewhere' GDS"):
            _core.gds_file(placed, tech._core, lambda: b"", True)


if __name__ == "__main__":
    unittest.main()
