"""Tests the extraction's helpers."""

from __future__ import annotations

import math
import random
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path

import gdstk

from ledare.circuit import external_spice
from ledare.circuit.external_spice import Spice
from ledare.layout import extraction, names
from ledare.pdk import pdk as pdk_lib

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
X0 a_5_8.t0 y.t1 a_9_9# vss nfet_03v3
R0 a_5_8.t0 a_5_8.n1 3
R1 y y.t1 2
C0 a_5_8.n1 y 1f
C1 a_5_8.t0 vss 0.5f
.ends
"""


def _magic(spice: str) -> Spice:
    """`spice`, Magic's text on gf180mcuD, as the extraction parses it."""
    pdk = pdk_lib.load("gf180mcuD")
    return external_spice.parse(
        "cell", spice, external_spice.vocabulary(pdk.descriptor), generated=True
    )


def _named_ext(*nodes: tuple[str, str]) -> str:
    """The .ext file of the cell with every net labelled: `nodes` are the
    names and locations ("5 8 m1") of its nodes."""
    return "".join(f'node "{name}" 1 1 {at} 0 0\n' for name, at in nodes)


class NamedNetsTest(unittest.TestCase):
    def test_nets_are_named_by_their_location(self) -> None:
        named = extraction._named_nets(
            _magic(_SPICE),
            _EXT,
            _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"), ("XX1.n2", "9 9 m2")),
        ).text()
        self.assertIn("* comment   kept as  it is", named)
        # mid's node with the most capacitance, a_5_8.n1, gets its name.
        self.assertIn("X0 mid.t0 y.t1 XX1.n2 vss nfet_03v3", named)
        self.assertIn("R0 mid.t0 mid 3", named)
        self.assertIn("C0 mid y 1f", named)

    def test_every_net_has_a_name(self) -> None:
        with self.assertRaisesRegex(names.NamesError, "a_9_9 is not in the extraction"):
            extraction._named_nets(
                _magic(_SPICE), _EXT, _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"))
            )

    def test_a_name_is_one_net(self) -> None:
        with self.assertRaisesRegex(names.NamesError, "two nets are labelled mid"):
            extraction._named_nets(
                _magic(_SPICE),
                _EXT,
                _named_ext(("mid", "5 8 m1"), ("y", "20 30 m1"), ("mid", "9 9 m2")),
            )
        with self.assertRaisesRegex(names.NamesError, "are at one place"):
            extraction._named_nets(
                _magic(_SPICE),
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
# another kind. A node that Magic named has its `#` in both.
_RES_EXT = """\
scale 1000 1 5
device msubckt nfet_03v3 -1796 1718 -1795 1719  "vss.t3" "a.t1" 400 0 "y" 400 1,2 "vss.t0" 400 1,2
device msubckt pfet_03v3 50 20 51 21  "vdd.t1" "a.t0" 400 0 "vdd.t2" 400 1,2 "a_7_7#" 400 1,2
device msubckt pfet_03v3 30 20 31 21  "vdd.t1" "a.t0" 400 0 "a_7_7#" 400 1,2 "vdd.t2" 400 1,2
device rsubckt res 0 0 1 1  "vss" 800 0 "a" 400 0
resist "a.t1" 100
"""

# The netlist that Magic extracted with the .res.ext file: X1 and X2 in
# parallel, on the same nodes, X1 with its drain and source the other way
# round; X3, which the .res.ext file doesn't list; and lines of no
# transistor.
_RES_SPICE = """\
.subckt cell a y vdd vss
X0 y a.t1 vss.t0 vss.t3 nfet_03v3 ad=0.28p pd=2.28u w=2u l=2u
X2 vdd.t2 a.t0 a_7_7# vdd.t1 pfet_03v3 w=2u l=2u
X1 a_7_7# a.t0 vdd.t2 vdd.t1 pfet_03v3 w=2u l=2u
X3 y a vss vss nfet_03v3 w=2u l=2u
R0 a a.t0 2.0
.ends
"""


class DevicePointsTest(unittest.TestCase):
    def test_transistors_are_found_by_model_and_nodes(self) -> None:
        # In nm, at 0.005 um per unit; devices in parallel are paired in
        # the order of their names and points.
        self.assertEqual(
            extraction._points(_magic(_RES_SPICE), _RES_EXT, 0.005),
            [("X0", -8980, 8590), ("X1", 150, 100), ("X2", 250, 100)],
        )


# Two MIM capacitors on a's and b's same nodes, as Magic extracts them on
# gf180mcuD: at (0, 0) a turned 5 by 8 one, read 8 by 5, and at (75, 0) um
# an upright 6 by 9 one; Magic names the 6 by 9 card first, so that pairing
# cards and devices by their order alone would put the 6 by 9 on the turned
# plate. X2 is on nodes that no device is on.
_CAP = "cap_mim_2f0_m4m5_noshield"
_MIM_SPICE = f"""\
.subckt cell a b
X0 a.t0 b.t0 {_CAP} c_width=6u c_length=9u
X1 a.t0 b.t0 {_CAP} c_width=8u c_length=5u
X2 a.t1 b.t0 {_CAP} c_width=8u c_length=5u
.ends
"""
_MIM_EXT = f"""\
scale 1000 1 0.5
device csubckt {_CAP} 0 0 1 1 l=1000 w=1600 "None" "a" 3056 0 "b" 5200 0,0
device csubckt {_CAP} 15000 0 15001 1 l=1800 w=1200 "None" "a" 3056 0 "b" 5200 0,0
"""
_MIM_RES_EXT = f"""\
device csubckt {_CAP} 15000 0 15001 1  "None" "a.t0" 9664 0 "b.t0" -3928 0,0
device csubckt {_CAP} 0 0 1 1  "None" "a.t0" 9664 0 "b.t0" -3928 0,0
"""


class PlatePointsTest(unittest.TestCase):
    def test_capacitors_are_found_by_nodes_and_the_size_magic_read(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        points = extraction._plate_points(
            _magic(_MIM_SPICE), _MIM_EXT, _MIM_RES_EXT, 0.005, pdk
        )
        self.assertEqual(points, {"X0": (75_000, 0), "X1": (0, 0)})

    def test_a_capacitor_of_no_plate_is_refused_where_one_stands_turned(
        self,
    ) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        spice = _magic(_MIM_SPICE)
        points = extraction._plate_points(spice, _MIM_EXT, _MIM_RES_EXT, 0.005, pdk)
        extraction._check_plates(spice, points, [], pdk)
        with self.assertRaisesRegex(
            extraction.eda.ToolError, "MIM capacitors X2, so not which"
        ):
            extraction._check_plates(spice, points, [(0, 0, 8000, 5000)], pdk)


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


def _spread(depth: int, ends: Sequence[int], between: Sequence[int] = ()) -> float:
    """The squares that the stretches of a 1000 nm width that a column's
    cuts don't reach add, on a piece of diffusion `depth` nm deep from the
    gate: each at an end of the column, u, u^3 / (3 D W^2), and each between
    two cuts as two halves of it, which the cuts on both sides feed."""
    cubes = sum(u**3 for u in ends) + sum(2 * (g / 2) ** 3 for g in between)
    return cubes / (3 * depth * 1000**2)


# The stretches of a 1000 nm width that `_column`'s three cuts don't reach,
# at its ends and between them: 40 nm below the first, 110 above the last,
# and 170 between each two.
_THREE = {"ends": (40, 110), "between": (170, 170)}


def _diffusions(
    shapes: Mapping[str, Sequence[_Shape]],
    corners: list[tuple[str, int, int, int, int]],
    placing: str = "drawn",
) -> dict[str, extraction._Diffusion]:
    """The diffusions of the transistors whose channels are `corners`, by
    their names: their rectangles (x0, y0, x1, y1), whose lower left
    corner, once placed, Magic gives."""
    move = _PLACINGS[placing]
    points = []
    for name, x0, y0, x1, y1 in corners:
        xs, ys = zip(move(x0, y0), move(x1, y1), strict=True)
        points.append((name, min(xs), min(ys)))
    return extraction._diffusions(_placed(shapes, placing), points)


class SourceDrainSquaresTest(unittest.TestCase):
    """Each transistor's nrd and nrs, of each side's column of contacts:
    from its gate's edge to the column's nearest cut, over its width (1000
    nm here), with the spreading along each stretch of the width that the
    column's cuts don't reach (`_spread`); or half way to the next gate
    where none comes first."""

    def _squares(
        self,
        shapes: Mapping[str, Sequence[_Shape]],
        corners: list[tuple[str, int, int, int, int]],
        placing: str = "drawn",
    ) -> dict[str, tuple[float, float]]:
        """The squares (nrd, nrs) of the transistors whose channels are
        `corners` (`_diffusions`)."""
        return {
            name: (found.nrd, found.nrs)
            for name, found in _diffusions(shapes, corners, placing).items()
        }

    def test_both_sides_at_the_least_space_with_odd_and_even_contacts(self) -> None:
        """Three cuts in each column, and two, which reach half the width:
        the stretch above them, 450 nm, spreads far more."""
        spread = {
            3: _spread(285, **_THREE),
            2: _spread(285, ends=(40, 450), between=(170,)),
        }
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
                    self.assertAlmostEqual(nrd, 0.055 + spread[contacts])
                    self.assertAlmostEqual(nrs, 0.055 + spread[contacts])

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
                self.assertAlmostEqual(nrd, 1.055 + _spread(1285, **_THREE))
                self.assertAlmostEqual(nrs, 0.055 + _spread(285, **_THREE))

    def test_a_contact_at_a_corner_against_a_column(self) -> None:
        """DMF.4's worst and best: a drain contacted by one cut at its
        corner, as far from its gate as a column across it, has the
        squares of the column's distance and the spreading along the 790
        nm above the cut, about 0.63 more than the column's 0.0595; and one
        cut in the middle of the width, which two stretches of 415 nm
        feed, a quarter of the corner's spreading."""
        column: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 435, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [*_column(-225, 3), *_column(205, 3)],
        }
        corner = {**column, "contact": [*_column(-225, 3), (205, 40, 375, 210)]}
        middle = {**column, "contact": [*_column(-225, 3), (205, 415, 375, 585)]}
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                corners = [("X0", 0, 0, 150, 1000)]
                ((across, _),) = self._squares(column, corners, placing).values()
                ((at_corner, nrs),) = self._squares(corner, corners, placing).values()
                ((centred, _),) = self._squares(middle, corners, placing).values()
                self.assertAlmostEqual(across, 0.055 + _spread(285, **_THREE))
                self.assertAlmostEqual(at_corner, 0.055 + _spread(285, ends=(40, 790)))
                self.assertAlmostEqual(centred, 0.055 + _spread(285, ends=(415, 415)))
                self.assertAlmostEqual(nrs, across)

    def test_each_strip_conducts_to_its_nearest_cut(self) -> None:
        """A drain with a cut at each end of its width, one at the gate's
        least space and one 200 nm further, 435 nm deep: each cut's strip
        conducts to it, and the stretch between them, fed from both sides,
        at each side's cut's distance; with a cut at the corner near the
        gate and a column across it 200 nm further, the squares lie
        between the column's at either distance."""
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 585, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [*_column(-225, 3), (205, 0, 375, 170), (405, 830, 575, 1000)],
        }
        depth = 435
        total = 170 * 55 + 170 * 255 + 660 * (55 + 255) / 2 + 660**3 / (12 * depth)
        mixed = {
            **shapes,
            "contact": [*_column(-225, 3), (205, 40, 375, 210), *_column(405, 3)],
        }
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                squares = self._squares(shapes, [("X0", 0, 0, 150, 1000)], placing)
                self.assertAlmostEqual(squares["X0"][0], total / 1000**2)
                found = self._squares(mixed, [("X0", 0, 0, 150, 1000)], placing)
                self.assertLess(found["X0"][0], 0.255 + _spread(depth, **_THREE))
                self.assertGreater(found["X0"][0], 0.055 + _spread(depth, **_THREE))

    def test_a_cut_moved_past_another_moves_the_squares_a_little(self) -> None:
        """The reviewer's case: two cuts on an 800 nm deep drain, at the
        gate's least space and 165 nm further, whose spans along the
        gate's length overlap and, the second moved 5 nm from the gate,
        don't. Grouped into columns they gave 0.06606 squares and 0.26046;
        now each strip's distance moves by 5 nm at most, so the squares
        move by at most 5 nm over the width."""
        base: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 950, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [*_column(-225, 3), (205, 40, 375, 210)],
        }
        squares = [
            self._squares(
                {**base, "contact": [*base["contact"], (370 + dx, 620, 540 + dx, 790)]},
                [("X0", 0, 0, 150, 1000)],
            )["X0"][0]
            for dx in (0, 5)
        ]
        self.assertGreater(squares[1], squares[0])
        self.assertLessEqual(squares[1] - squares[0], 5 / 1000)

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
                self.assertAlmostEqual(
                    squares["X0"][0], 1.055 + _spread(1285, **_THREE)
                )
                self.assertAlmostEqual(squares["X0"][1], 0.055 + _spread(285, **_THREE))

    def test_a_shared_region_with_contacts(self) -> None:
        """Two fingers on one diffusion, a column of contacts between them:
        each has its own side's space to them, and half the region's depth
        to spread in, as the other's current shares it."""
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 865, 1000)],
            "poly": [(0, -130, 150, 1130), (430, -130, 580, 1130)],
            "contact": [*_column(-225, 3), *_column(205, 3), *_column(635, 3)],
        }
        corners = [("X0", 0, 0, 150, 1000), ("X1", 430, 0, 580, 1000)]
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                squares = self._squares(shapes, corners, placing)
                self.assertAlmostEqual(squares["X0"][0], 0.055 + _spread(140, **_THREE))
                self.assertAlmostEqual(squares["X1"][1], 0.055 + _spread(140, **_THREE))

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
                self.assertAlmostEqual(squares["X0"][1], 0.055 + _spread(285, **_THREE))
                self.assertAlmostEqual(squares["X1"][0], 0.055 + _spread(285, **_THREE))
                self.assertAlmostEqual(squares["X1"][1], 0.14)

    def test_a_contact_past_the_channels_width_feeds_its_end(self) -> None:
        """A cut on the drain's diffusion beside the channel, 55 nm from the
        gate and 300 nm past the width: the drain contacted only there is a
        stretch of the whole width fed from that end through the 300 nm
        between, on the 1285 nm deep piece, where it counted as having no
        contact before; contacted across from the gate too, by a column
        1055 nm from it, the cut feeds the stretch above the column at the
        column's potential, lower than its own, and lowers its squares."""
        spur: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 1435, 1000), (150, 1000, 400, 1600)],
            "poly": [(0, -130, 150, 1130)],
            "contact": _column(-225, 3),
        }
        beyond = {**spur, "contact": [*spur["contact"], (205, 1300, 375, 1470)]}
        column = {**spur, "contact": [*spur["contact"], *_column(1205, 3)]}
        across = {**beyond, "contact": [*beyond["contact"], *_column(1205, 3)]}
        corners = [("X0", 0, 0, 150, 1000)]
        width, depth = 1000, 1285
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                self.assertEqual(self._squares(spur, corners, placing)["X0"][0], 0)
                self.assertAlmostEqual(
                    self._squares(beyond, corners, placing)["X0"][0],
                    (width * 55 + 300 * width**2 / depth + width**3 / (3 * depth))
                    / width**2,
                )
                plain = self._squares(column, corners, placing)["X0"][0]
                self.assertAlmostEqual(plain, 1.055 + _spread(1285, **_THREE))
                self.assertLess(self._squares(across, corners, placing)["X0"][0], plain)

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
                self.assertAlmostEqual(squares["X0"][1], 0.055 + _spread(285, **_THREE))

    def test_a_gate_that_bends_has_none(self) -> None:
        """A gate that bends round a corner of its diffusion, which is beside
        its channel on sides of both directions, has no one length and
        width, and no squares, nor sa or sb."""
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
        found = _diffusions(shapes, [("X0", 0, -285, 1000, 1000)])
        self.assertEqual(
            found, {"X0": extraction._Diffusion(0.0, 0.0, 0, 0, False, 0.0)}
        )

    def test_a_cut_past_the_widths_end_feeds_the_stretch_there(self) -> None:
        """A source whose diffusion widens past its channel's width, away
        from its gate, with a cut there 130 nm from the gate and 130 nm
        past the width's end: beside a column, it feeds the stretch at that
        end, at the column's potential, lower than its own distance's, and
        moves the squares by less than 0.5 %, that stretch's fall and its
        weight within the far end's side; alone, it feeds the whole width, a
        stretch fed from one side through the 130 nm between, W d + x W^2 /
        D + W^3 / (3 D), over W^2, on the 285 nm deep piece, where it
        counted no squares before, as an uncontacted source."""
        column: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 435, 1000), (-285, -400, -120, 0)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [*_column(-225, 3), *_column(205, 3)],
        }
        beyond = (-270, -300, -130, -130)
        fed = {**column, "contact": [*column["contact"], beyond]}
        alone = {**column, "contact": [beyond, *_column(205, 3)]}
        corners = [("X0", 0, 0, 150, 1000)]
        width, depth = 1000, 285
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                (plain,) = _diffusions(column, corners, placing).values()
                (with_it,) = _diffusions(fed, corners, placing).values()
                (only,) = _diffusions(alone, corners, placing).values()
                self.assertAlmostEqual(plain.nrs, 0.055 + _spread(285, **_THREE))
                self.assertAlmostEqual(with_it.nrs, plain.nrs, delta=0.005 * plain.nrs)
                self.assertNotEqual(with_it.nrs, plain.nrs)
                self.assertAlmostEqual(
                    only.nrs,
                    (width * 130 + 130 * width**2 / depth + width**3 / (3 * depth))
                    / width**2,
                )
                self.assertTrue(only.estimated)
                self.assertAlmostEqual(only.beyond, only.nrs)

    def test_squares_that_rest_on_the_estimate_are_marked(self) -> None:
        """A transistor whose squares differ from what the wide-contact
        reading alone gives, the distance to the nearest cut over the
        width, as a column of cuts with stretches between them does, is
        marked, with the squares that the estimate adds beyond it, the
        larger of its sides'; one contacted across its whole width on both
        sides, or uncontacted, is not."""
        across: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 435, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [(-225, 0, -55, 1000), (205, 0, 375, 1000)],
        }
        column = {**across, "contact": [*_column(-225, 3), *_column(205, 3)]}
        drain = {**across, "contact": [(-225, 0, -55, 1000), *_column(205, 3)]}
        none = {**across, "contact": []}
        corners = [("X0", 0, 0, 150, 1000)]
        for shapes, estimated in (
            (across, False),
            (column, True),
            (drain, True),
            (none, False),
        ):
            with self.subTest(contacts=shapes["contact"]):
                (found,) = _diffusions(shapes, corners).values()
                self.assertEqual(found.estimated, estimated)
                beyond = max(found.nrd, found.nrs) - 0.055 if estimated else 0.0
                self.assertAlmostEqual(found.beyond, beyond)
                self.assertGreater(found.beyond, 0.001 if estimated else -1)
        (found,) = _diffusions(across, corners).values()
        self.assertAlmostEqual(found.nrd, 0.055)
        (found,) = _diffusions(drain, corners).values()
        self.assertAlmostEqual(found.nrs, 0.055)

    def test_a_transistor_in_no_channel_fails(self) -> None:
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 435, 1000)],
            "poly": [],
            "contact": [],
        }
        with self.assertRaisesRegex(Exception, "X0 .* is in no channel"):
            self._squares(shapes, [("X0", 0, 0, 150, 1000)])


def _stretches(
    cuts: Sequence[tuple[float, int, int]], width: int
) -> list[tuple[int, int]]:
    """Each stretch of a width from 0 to `width` that none of `cuts` (d,
    start, end) covers: its length, and the distance to the nearer of the
    cuts beside it, within the width or beyond it, which feed it."""
    edges = sorted({0, width, *(s for _, s, _ in cuts), *(e for _, _, e in cuts)})
    covered = [
        (s, e)
        for s, e in zip(edges, edges[1:])
        if any(c0 <= s and c1 >= e for _, c0, c1 in cuts)
    ]
    return [
        (
            e - s,
            min(
                [s - c1 for _, c1 in covered if c1 <= s]
                + [c0 - e for c0, _ in covered if c0 >= e]
            ),
        )
        for s, e in zip(edges, edges[1:])
        if s >= 0 and e <= width and (s, e) not in covered
    ]


class StripsTest(unittest.TestCase):
    """`_strips` moves continuously as any cut moves, within the width,
    across its ends and beyond them, by 1 nm: along the channel's length,
    by at most that nanometre of every point's potential, W in all; along
    the width, by what each of the cut's two ends exchanges, between a
    cut's distance and the potential of the stretch beside it, at most
    the largest distance and g (g + x) / D of the stretches beside, each
    its length g and the distance x to the cuts that feed it, and as much
    again for the shift of the potentials that feed the stretches nearby.
    A jump doesn't shrink with the step, as these do."""

    _WIDTH, _DEPTH, _SIZE = 1000, 800, 170

    def _squares(self, cuts: Sequence[tuple[float, int, int]]) -> float:
        return extraction._strips(cuts, 0, self._WIDTH, self._DEPTH) / self._WIDTH**2

    def _bound(
        self,
        cuts: Sequence[tuple[float, int, int]],
        *moved: Sequence[tuple[float, int, int]],
    ) -> float:
        """What moving a cut of `cuts` 1 nm along the width, to `moved`,
        may move the squares by."""
        largest = max(d for d, _, _ in cuts) + 1
        stretched = max(
            (
                g * (g + x)
                for c in (cuts, *moved)
                for g, x in _stretches(c, self._WIDTH)
            ),
            default=0,
        )
        return 4 * (largest + stretched / self._DEPTH) / self._WIDTH**2

    def test_a_cut_moved_a_nanometre_moves_the_squares_a_bounded_amount(self) -> None:
        width, size = self._WIDTH, self._SIZE
        draw = random.Random(1)
        for case in range(300):
            cuts = []
            for _ in range(draw.randint(1, 4)):
                # Within the width, across either end, or past it.
                start = draw.randrange(-width // 2, width + width // 2 - size + 1, 5)
                cuts.append((float(draw.randrange(55, 600, 5)), start, start + size))
            before = self._squares(cuts)
            for k, (d, start, end) in enumerate(cuts):
                for moved, along in (
                    ((d + 1, start, end), False),
                    ((d - 1, start, end), False),
                    ((d, start + 1, end + 1), True),
                    ((d, start - 1, end - 1), True),
                ):
                    after_cuts = [*cuts[:k], moved, *cuts[k + 1 :]]
                    # Along the length, every point's potential moves by at
                    # most the nanometre, which rounding may just pass.
                    bound = (
                        self._bound(cuts, after_cuts) if along else 1 / width + 1e-12
                    )
                    with self.subTest(case=case, cut=k, moved=moved):
                        self.assertLessEqual(
                            abs(self._squares(after_cuts) - before), bound
                        )

    def test_a_cut_moved_off_the_widths_end(self) -> None:
        """A cut slid off either end of the width, a nanometre at a time,
        from a sliver within it to past it: the stretch beside it, fed from
        both sides, then from beyond the end, moves as little as within the
        width, where dropping the cut at the end would cost the stretch
        g^3 / (4 D) at once, 0.040 squares of the 505 nm stretch here."""
        width, size = self._WIDTH, self._SIZE
        other = (55.0, 505, 505 + size)
        for low in (True, False):
            series = []
            for k in range(3, -4, -1):
                cut = (
                    (55.0, k - size, k) if low else (55.0, width - k, width - k + size)
                )
                series.append(([cut, other], self._squares([cut, other])))
            for (before_cuts, before), (after_cuts, after) in zip(series, series[1:]):
                with self.subTest(low=low, cuts=after_cuts):
                    self.assertLessEqual(
                        abs(after - before), self._bound(before_cuts, after_cuts)
                    )
                    self.assertLess(abs(after - before), 0.001)


class DiffusionLengthsTest(unittest.TestCase):
    """Each transistor's sa and sb: how far its active area runs from its
    gate's edge on its low side, left or below, and on its high side, as
    wide as its channel, through the gates and diffusion beside it and the
    taps butted to it."""

    def _lengths(
        self,
        shapes: Mapping[str, Sequence[_Shape]],
        corners: list[tuple[str, int, int, int, int]],
        placing: str,
    ) -> dict[str, tuple[int, int]]:
        return {
            name: (found.sa_nm, found.sb_nm)
            for name, found in _diffusions(shapes, corners, placing).items()
        }

    def test_one_finger(self) -> None:
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 1435, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [*_column(-225, 3), *_column(1205, 3)],
        }
        # Reflected or turned, the left side is the bottom: the low side.
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                self.assertEqual(
                    self._lengths(shapes, [("X0", 0, 0, 150, 1000)], placing),
                    {"X0": (285, 1285)},
                )

    def test_fingers_in_a_run(self) -> None:
        """Two fingers in one run of diffusion: each one's runs past the
        other's gate to the run's end."""
        shapes: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 865, 1000)],
            "poly": [(0, -130, 150, 1130), (430, -130, 580, 1130)],
            "contact": [*_column(-225, 3), *_column(205, 3), *_column(635, 3)],
        }
        corners = [("X0", 0, 0, 150, 1000), ("X1", 430, 0, 580, 1000)]
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                self.assertEqual(
                    self._lengths(shapes, corners, placing),
                    {"X0": (285, 715), "X1": (715, 285)},
                )

    def test_a_butted_tap(self) -> None:
        """A tap butted to the diffusion's end continues its active area:
        the run ends at the tap's far edge. A tap apart from it doesn't."""
        alone: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 435, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [*_column(-225, 3), *_column(205, 3)],
        }
        butted = {**alone, "tap": [(-585, 0, -285, 1000)]}
        apart = {**alone, "tap": [(-885, 0, -585, 1000)]}
        corners = [("X0", 0, 0, 150, 1000)]
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                self.assertEqual(
                    self._lengths(butted, corners, placing), {"X0": (585, 285)}
                )
                self.assertEqual(
                    self._lengths(apart, corners, placing), {"X0": (285, 285)}
                )

    def test_a_run_ends_where_it_narrows(self) -> None:
        """Diffusion narrower than the channel beyond its drain ends the
        run there; wider, or as wide in pieces, it runs on."""
        base: dict[str, Sequence[_Shape]] = {
            "diff": [(-285, 0, 435, 1000)],
            "poly": [(0, -130, 150, 1130)],
            "contact": [*_column(-225, 3), *_column(205, 3)],
        }
        narrower = {**base, "diff": [*base["diff"], (435, 0, 800, 600)]}
        wider = {**base, "diff": [*base["diff"], (435, -200, 800, 1200)]}
        pieces = {
            **base,
            "diff": [*base["diff"], (435, 0, 800, 500), (435, 500, 800, 1000)],
        }
        corners = [("X0", 0, 0, 150, 1000)]
        for placing in _PLACINGS:
            with self.subTest(placing=placing):
                self.assertEqual(
                    self._lengths(narrower, corners, placing), {"X0": (285, 285)}
                )
                self.assertEqual(
                    self._lengths(wider, corners, placing), {"X0": (285, 650)}
                )
                self.assertEqual(
                    self._lengths(pieces, corners, placing), {"X0": (285, 650)}
                )


class ShapesTest(unittest.TestCase):
    """The shapes that the squares are read from, of the layout as the
    extraction flattens it."""

    def test_a_turned_child_cells_gate_merged_with_its_head(self) -> None:
        """A child cell's transistor, its gate one polygon with its head,
        placed turned a quarter: its squares are those of the transistor
        drawn so."""
        layers = {"diff": (1, 0), "poly": (2, 0), "contact": (3, 0)}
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
        (found,) = extraction._diffusions(shapes, [("X0", 4000, 7000)]).values()
        self.assertAlmostEqual(found.nrd, 1.055 + _spread(1285, **_THREE))
        self.assertAlmostEqual(found.nrs, 0.055 + _spread(285, **_THREE))
        self.assertEqual((found.sa_nm, found.sb_nm), (285, 1285))


if __name__ == "__main__":
    unittest.main()
