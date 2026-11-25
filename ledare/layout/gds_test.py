"""Tests writing cells to GDS, by reading the files back with gdstk."""

from __future__ import annotations

import math
import struct
import tempfile
import unittest
from collections import Counter
from collections.abc import Collection
from pathlib import Path

import gdstk

from ledare.layout import gds, names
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

    def test_a_nets_strips_and_lines_are_written_as_their_union(self) -> None:
        tech = Tech(pdk_lib.load("gf180mcuD"))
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

    def _top(self, *cells: Cell) -> Cell:
        top = Cell("top")
        for index, cell in enumerate(cells):
            top.place(f"X{index}", cell).move(10_000 * index, 0)
        top.freeze()
        return top

    def test_external_cells_come_with_their_subcells(self) -> None:
        pin = Pin("p", "m1", Rect(0, 0, 500, 500))
        external = Cell.from_gds("ext", _external_gds("ext", "ext_sub"), [pin])
        library = gds.library(self._top(external, _child()), self.tech)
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
            gds.library(self._top(external), self.tech)

    def test_the_cell_must_be_named_after_the_module(self) -> None:
        external = Cell.from_gds("ext", _external_gds("ext", "sub"), [])
        external.external = (_external_gds("other", "sub"), "other")
        with self.assertRaisesRegex(
            ValueError, "external cell other must be named ext"
        ):
            gds.library(self._top(external), self.tech)

    def test_subcells_of_one_name_are_an_error(self) -> None:
        first = Cell.from_gds("first", _external_gds("first", "via"), [])
        second = Cell.from_gds("second", _external_gds("second", "via"), [])
        with self.assertRaisesRegex(ValueError, "two cells are named via"):
            gds.library(self._top(first, second), self.tech)

    def test_a_subcell_cant_have_the_name_of_a_cell(self) -> None:
        external = Cell.from_gds("ext", _external_gds("ext", "child"), [])
        with self.assertRaisesRegex(ValueError, "two cells are named child"):
            gds.library(self._top(external, _child()), self.tech)


if __name__ == "__main__":
    unittest.main()
