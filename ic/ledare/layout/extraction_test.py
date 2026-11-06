"""Tests the extraction's helpers."""

from __future__ import annotations

import math
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path

import gdstk

from ic.ledare.layout import extraction, names

# A cell as Magic extracts it with only its pin, y, labelled: a_5_8 has a
# resistor network, which replaced its node; a_9_9 has none, and keeps its
# node, with the `#` of a generated name.
_EXT = """\
node "a_5_8#" 10 100 5 8 m1 0 0
node "y" 10 100 20 30 m1 0 0
node "a_9_9#" 1 1 9 9 m2 0 0
"""

_SPICE = """\
* comment   kept as  it is
.subckt cell y
X0 a_5_8.t0 y.t1 a_9_9# vss nfet
R0 a_5_8.t0 a_5_8.n1 3
R1 y y.t1 2
C0 a_5_8.n1 y 1f
C1 a_5_8.t0 vss 0.5f
.ends
"""


def _named_ext(*nodes: tuple[str, str]) -> str:
    """The .ext file of the cell with every net labelled: `nodes` are the
    names and locations ("5 8 m1") of its nodes."""
    return "".join(f'node "{name}" 1 1 {at} 0 0\n' for name, at in nodes)


class NamedNetsTest(unittest.TestCase):
    def test_nets_are_named_by_their_location(self) -> None:
        named = extraction._named_nets(
            _SPICE,
            _EXT,
            _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"), ("XX1.n2", "9 9 m2")),
        )
        self.assertIn("* comment   kept as  it is", named)
        # mid's node with the most capacitance, a_5_8.n1, gets its name.
        self.assertIn("X0 mid.t0 y.t1 XX1.n2 vss nfet", named)
        self.assertIn("R0 mid.t0 mid 3", named)
        self.assertIn("C0 mid y 1f", named)

    def test_every_net_has_a_name(self) -> None:
        with self.assertRaisesRegex(names.NamesError, "a_9_9 is not in the extraction"):
            extraction._named_nets(
                _SPICE, _EXT, _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"))
            )

    def test_a_name_is_one_net(self) -> None:
        with self.assertRaisesRegex(names.NamesError, "two nets are labelled mid"):
            extraction._named_nets(
                _SPICE,
                _EXT,
                _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"), ("mid", "9 9 m2")),
            )
        with self.assertRaisesRegex(names.NamesError, "are at one place"):
            extraction._named_nets(
                _SPICE,
                _EXT,
                _named_ext(("mid", "5 8 m1"), ("y", "5 8 m1"), ("x", "9 9 m2")),
            )


def _square(x: float, y: float, layer: int, datatype: int) -> gdstk.Polygon:
    return gdstk.rectangle((x - 0.1, y - 0.1), (x + 0.1, y + 0.1), layer, datatype)


class LabelsTest(unittest.TestCase):
    def setUp(self) -> None:
        # A block with pin a, a square on its pin layer, and net m, labelled
        # on its metal, next to a via of the same size.
        child = gdstk.Cell("child")
        # The pins: their shapes on the pin layer, over the metal. b's is
        # oblong, with its label off its centre (rounded to the grid).
        child.add(
            _square(0, 0, 34, 10),
            _square(0, 0, 34, 0),
            gdstk.Label("a", (0, 0), layer=34, texttype=10),
            gdstk.rectangle((3, 0), (4, 5), layer=34, datatype=10),
            gdstk.Label("b", (3.5, 2.4995), layer=34, texttype=10),
        )
        net = gdstk.Label("m", (1, 0), layer=34, texttype=0)
        net.set_gds_property(names.NET_LABEL_PROPERTY, names.NET_LABEL)
        child.add(net, _square(1, 0, 35, 0))
        # Placed as X1, and turned a quarter as X10.
        top = gdstk.Cell("top")
        for name, origin, rotation in (
            ("X1", (10, 0), 0.0),
            ("X10", (0, 10), 1.5707963267948966),
        ):
            reference = gdstk.Reference(child, origin, rotation)
            reference.set_gds_property(names.INSTANCE_NAME_PROPERTY, name)
            top.add(reference)
        library = gdstk.Library()
        library.add(top, child)
        # Through a file: GDS pads odd-length strings with a NUL.
        path = Path(tempfile.mkdtemp()) / "cells.gds"
        library.write_gds(str(path))
        cells = {
            cell.name: cell
            for cell in gdstk.read_gds(str(path)).cells
            if isinstance(cell, gdstk.Cell)
        }
        self.top, self.child = cells["top"], cells["child"]

    def test_pins_are_labels_not_marked_as_nets(self) -> None:
        self.assertEqual(
            [label.text for label in extraction._pins(self.child)], ["a", "b"]
        )
        # The pins' shapes, not the metal under them or the via under the
        # net's label.
        shapes = extraction._pin_shapes(self.child, {(34, 10)})
        self.assertEqual(
            sorted((s.layer, s.datatype, s.bounding_box()[0][0]) for s in shapes),
            [(34, 10, -0.1), (34, 10, 3.0)],
        )

    def test_nets_inside_blocks_are_named_with_their_instances(self) -> None:
        labels = {
            label.text: tuple(round(float(v), 6) for v in label.origin)
            for label in extraction._labels_inside(self.top)
        }
        self.assertEqual(labels, {"XX1.m": (11.0, 0.0), "XX10.m": (0.0, 11.0)})


# Transistors as Magic's .res.ext file lists them (see ext(5)): the model,
# the channel's lower left and upper right corners in Magic's units, the
# substrate's and the gate's nodes, the gate's length and attributes, and
# each other terminal's node, length and attributes; then a resistor's
# line, with two terminals, which isn't a transistor's, and a line of
# another kind.
_RES_EXT = """\
scale 1000 1 5
device msubckt nfet -1796 1718 -1795 1719  "vss.t3" "a.t1" 400 0 "y" 400 1,2 "vss.t0" 400 1,2
device msubckt pfet 50 20 51 21  "vdd.t1" "a.t0" 400 0 "vdd.t2" 400 1,2 "y.t1#" 400 1,2
device msubckt pfet 30 20 31 21  "vdd.t1" "a.t0" 400 0 "y.t1#" 400 1,2 "vdd.t2" 400 1,2
device rsubckt res 0 0 1 1  "vss" 800 0 "a" 400 0
resist "a.t1" 100
"""

# The netlist that Magic extracted with the .res.ext file: X1 and X2 in
# parallel, on the same nodes, X1 with its drain and source the other way
# round; X3, which the .res.ext file doesn't list; and lines of no
# transistor.
_RES_SPICE = """\
.subckt cell a y vdd vss
X0 y a.t1 vss.t0 vss.t3 nfet ad=0.28 pd=2.28 w=2 l=2
X2 vdd.t2 a.t0 y.t1# vdd.t1 pfet w=2 l=2
X1 y.t1# a.t0 vdd.t2 vdd.t1 pfet w=2 l=2
X3 y a vss vss nfet w=2 l=2
R0 a a.t0 2.0
.ends
"""


class DevicePointsTest(unittest.TestCase):
    def test_transistors_are_found_by_model_and_nodes(self) -> None:
        # In nm, at 0.005 um per unit; devices in parallel are paired in
        # the order of their names and points.
        self.assertEqual(
            extraction._points(_RES_SPICE, _RES_EXT, 0.005),
            [("X0", -8980, 8590), ("X1", 150, 100), ("X2", 250, 100)],
        )


def _column(
    x0: int, contacts: int, pitch: int = 340
) -> list[tuple[int, int, int, int]]:
    """A column of 170 nm contact cuts from x0, `contacts` of them, the
    first 40 nm above the diffusion's bottom edge."""
    return [(x0, 40 + k * pitch, x0 + 170, 210 + k * pitch) for k in range(contacts)]


# A shape of a fixture: a rectangle, (x0, y0, x1, y1), or a polygon's points.
_Shape = tuple[int, int, int, int] | list[tuple[int, int]]

# How `_placed` places a fixture's point: as drawn, reflected across the
# diagonal, x for y, so that the gates run along x and what was the left
# side is the bottom, and turned a quarter, so that the left side is the
# bottom too.
_PLACINGS = {
    "drawn": lambda x, y: (x, y),
    "reflected": lambda x, y: (y, x),
    "turned": lambda x, y: (-y, x),
}

# A gate whose poly is one polygon with its head above the diffusion, a
# contact's pad wider than the gate, as Ledare's GDS merges them.
_HEADED_GATE = [
    (0, -130),
    (150, -130),
    (150, 1130),
    (250, 1130),
    (250, 1400),
    (-100, 1400),
    (-100, 1130),
    (0, 1130),
]


def _placed(
    shapes: Mapping[str, Sequence[_Shape]], placing: str
) -> dict[str, list[gdstk.Polygon]]:
    """`shapes` as polygons, each point placed as `_PLACINGS[placing]`."""
    move = _PLACINGS[placing]
    placed: dict[str, list[gdstk.Polygon]] = {}
    for layer, found in shapes.items():
        placed[layer] = []
        for shape in found:
            if isinstance(shape, tuple):
                x0, y0, x1, y1 = shape
                shape = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            placed[layer].append(gdstk.Polygon([move(x, y) for x, y in shape]))
    return placed


class SourceDrainSquaresTest(unittest.TestCase):
    """Each transistor's nrd and nrs, from its gate's edge to the nearest
    contact cut on each side, over its width (1000 nm here), or half way to
    the next gate where none comes first."""

    def _squares(
        self,
        shapes: Mapping[str, Sequence[_Shape]],
        corners: list[tuple[str, int, int, int, int]],
        placing: str = "drawn",
    ) -> dict[str, tuple[float, float]]:
        """The squares of the transistors whose channels are `corners`, by
        their names: their rectangles (x0, y0, x1, y1), whose lower left
        corner, once placed, Magic gives."""
        move = _PLACINGS[placing]
        points = []
        for name, x0, y0, x1, y1 in corners:
            xs, ys = zip(move(x0, y0), move(x1, y1), strict=True)
            points.append((name, min(xs), min(ys)))
        return extraction._source_drain_squares(_placed(shapes, placing), points)

    def test_both_sides_at_the_least_space_with_odd_and_even_contacts(self) -> None:
        for contacts in (3, 2):
            shapes: dict[str, Sequence[_Shape]] = {
                "diff": [(-285, 0, 435, 1000)],
                "poly": [(0, -130, 150, 1130)],
                "contact": [*_column(-225, contacts), *_column(205, contacts)],
            }
            for placing in _PLACINGS:
                with self.subTest(contacts=contacts, placing=placing):
                    squares = self._squares(shapes, [("X0", 0, 0, 150, 1000)], placing)
                    (nrd, nrs) = squares["X0"]
                    self.assertAlmostEqual(nrd, 0.055)
                    self.assertAlmostEqual(nrs, 0.055)

    def test_a_drain_further_from_its_gate(self) -> None:
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 1435, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [*_column(-225, 3), *_column(1205, 3)],
        }
        # Turned a quarter, the drain, on the right, is on the top.
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                squares = self._squares(shapes, [("X0", 0, 0, 150, 1000)], placing)
                (nrd, nrs) = squares["X0"]
                self.assertAlmostEqual(nrd, 1.055)
                self.assertAlmostEqual(nrs, 0.055)

    def test_a_gate_merged_with_its_head(self) -> None:
        """A gate drawn as one polygon with its head, which reaches past
        the channel on both sides, along the channel's length: the squares
        are those of the gate drawn alone, however it is placed."""
        alone: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 1435, 1000)],
            "poly": [(0, -130, 150, 1130), (-100, 1130, 250, 1400)],
            "contact": [*_column(-225, 3), *_column(1205, 3)],
        }
        merged = {**alone, "poly": [_HEADED_GATE]}
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                squares = self._squares(merged, [("X0", 0, 0, 150, 1000)], placing)
                self.assertEqual(
                    squares,
                    self._squares(alone, [("X0", 0, 0, 150, 1000)], placing),
                )
                self.assertAlmostEqual(squares["X0"][0], 1.055)
                self.assertAlmostEqual(squares["X0"][1], 0.055)

    def test_a_shared_region_with_contacts(self) -> None:
        """Two fingers on one diffusion, a column of contacts between them:
        each has its own side's space to them."""
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 865, 1000)],
            "poly": [(0, -130, 150, 1130), (430, -130, 580, 1130)],
            "contact": [*_column(-225, 3), *_column(205, 3), *_column(635, 3)],
        }
        corners = [("X0", 0, 0, 150, 1000), ("X1", 430, 0, 580, 1000)]
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                squares = self._squares(shapes, corners, placing)
                self.assertAlmostEqual(squares["X0"][0], 0.055)
                self.assertAlmostEqual(squares["X1"][1], 0.055)

    def test_a_series_stack_without_contacts_between(self) -> None:
        """Two gates on one diffusion with no contact between them, as in a
        series stack: the diffusion between them is half each one's."""
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 865, 1000)],
            "poly": [(0, -130, 150, 1130), (430, -130, 580, 1130)],
            "contact": [*_column(-225, 3), *_column(635, 3)],
        }
        corners = [("X0", 0, 0, 150, 1000), ("X1", 430, 0, 580, 1000)]
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                squares = self._squares(shapes, corners, placing)
                self.assertAlmostEqual(squares["X0"][0], 0.14)
                self.assertAlmostEqual(squares["X0"][1], 0.055)
                self.assertAlmostEqual(squares["X1"][0], 0.055)
                self.assertAlmostEqual(squares["X1"][1], 0.14)

    def test_contacts_beyond_the_channels_width_are_not_its(self) -> None:
        """A cut on the drain's diffusion beside the channel, past its
        width, is no contact of its: the drain contacted only there has the
        squares of one with no contact, and contacted across from the gate
        too, those of that contact alone."""
        spur: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 1435, 1000), (150, 1000, 400, 1600)],
            "poly": [(0, -130, 150, 1130)],
            "contact": _column(-225, 3),
        }
        beyond = {**spur, "contact": [*spur["contact"], (205, 1300, 375, 1470)]}
        across = {**beyond, "contact": [*beyond["contact"], *_column(1205, 3)]}
        corners = [("X0", 0, 0, 150, 1000)]
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                self.assertEqual(
                    self._squares(beyond, corners, placing),
                    self._squares(spur, corners, placing),
                )
                self.assertEqual(self._squares(spur, corners, placing)["X0"][0], 0)
                self.assertAlmostEqual(
                    self._squares(across, corners, placing)["X0"][0], 1.055
                )

    def test_another_diffusions_contacts_and_gates_are_not_its(self) -> None:
        """A drain without contacts has no squares, beside an island of
        diffusion of its own, apart from it, with contacts and a gate across
        from the drain."""
        alone: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 435, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": _column(-225, 3),
        }
        island = {
            "diff": [*alone["diff"], (705, 0, 1735, 1000)],
            "poly": [*alone["poly"], (1300, -130, 1450, 1130)],
            "contact": [*alone["contact"], *_column(1100, 3)],
        }
        corners = [("X0", 0, 0, 150, 1000)]
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                squares = self._squares(island, corners, placing)
                self.assertEqual(squares, self._squares(alone, corners, placing))
                self.assertEqual(squares["X0"][0], 0)
                self.assertAlmostEqual(squares["X0"][1], 0.055)

    def test_a_gate_that_bends_has_none(self) -> None:
        """A gate that bends round a corner of its diffusion, which is beside
        its channel on sides of both directions, has no one length and
        width, and no squares."""
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, -285, 1000, 1000)],
            "poly": [
                [
                    (0, -415),
                    (150, -415),
                    (150, 1000 - 150),
                    (1130, 850),
                    (1130, 1000),
                    (0, 1000),
                ]
            ],
            "contact": [*_column(-225, 3), (400, 300, 570, 470)],
        }
        squares = self._squares(shapes, [("X0", 0, -285, 1000, 1000)])
        self.assertEqual(squares, {"X0": (0.0, 0.0)})

    def test_a_transistor_in_no_channel_fails(self) -> None:
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 435, 1000)],
            "poly": [],
            "contact": [],
        }
        with self.assertRaisesRegex(Exception, "X0 .* is in no channel"):
            self._squares(shapes, [("X0", 0, 0, 150, 1000)])


class ShapesTest(unittest.TestCase):
    """The shapes that the squares are read from, of the layout as the
    extraction flattens it."""

    def test_a_turned_child_cells_gate_merged_with_its_head(self) -> None:
        """A child cell's transistor, its gate one polygon with its head,
        placed turned a quarter: its squares are those of the transistor
        drawn so."""
        layers = {(1, 0): "diff", (2, 0): "poly", (3, 0): "contact"}
        child = gdstk.Cell("child")
        child.add(gdstk.rectangle((-0.285, 0), (1.435, 1), layer=1))
        child.add(
            gdstk.Polygon([(x / 1000, y / 1000) for x, y in _HEADED_GATE], layer=2)
        )
        for x0, y0, x1, y1 in [*_column(-225, 3), *_column(1205, 3)]:
            child.add(
                gdstk.rectangle((x0 / 1000, y0 / 1000), (x1 / 1000, y1 / 1000), layer=3)
            )
        top = gdstk.Cell("top")
        top.add(gdstk.Reference(child, origin=(5, 7), rotation=math.pi / 2))
        library = gdstk.Library()
        library.add(top, child)
        with tempfile.TemporaryDirectory() as directory:
            gds = Path(directory) / "layout.gds"
            library.write_gds(str(gds))
            flat = extraction._flat(gds, Path(directory) / "flat", nets=False)
            shapes = extraction._shapes(flat, layers)
        self.assertEqual(sorted(len(found) for found in shapes.values()), [1, 1, 6])
        # Turned about (5, 7) um, the channel is 4000 to 5000 nm along x
        # and 7000 to 7150 along y, its drain at the top.
        squares = extraction._source_drain_squares(shapes, [("X0", 4000, 7000)])
        self.assertAlmostEqual(squares["X0"][0], 1.055)
        self.assertAlmostEqual(squares["X0"][1], 0.055)


if __name__ == "__main__":
    unittest.main()
