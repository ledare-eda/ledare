# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The buffer's stages join at its middle node, where the diagram's `mid`
wire lands on the first's output pin and the second's input pin, which spans
its column, over the range of second stages that decisions/blocks.md
("Inverter") states: from the narrowest that the inverter draws up to 7.8
times the first's widths on gf180mcuD and 4.4 times on sky130A, where the
second stage has a well tap between its rows, as inverter_x3 has there. Past
them, at 7.85 and 4.45 times, the rows' reach rule refuses the second stage,
at gf180mcuD's 20 um and sky130A's 6 um: the pins meet whatever the stages'
heights, each order of the diagram's tracks on its side of the first's
widths. A second stage at the first's own widths with the well tap is the
first's module with another layout, which one cell's hierarchy can't hold.
The buffer is drawn from its stick diagram, and its stages from the
inverter's, in the test's process, as a sweep draws them; its built cells
and filled GDS are read as the build wrote them.

    buffer_layout_test --cells=<pdk>=<rlocation> ... --gds=<pdk>=<rlocation> ...
        --buffer-diagram=<rlocation> --inverter-diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
        --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from blocks.buffer.buffer_pb2 import BufferParameters
from ledare import block
from ledare.layout import cell_pb2, child_cells, geometry
from ledare.layout.cell import Cell, from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.fill.fill_cells import SUFFIX
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

BUFFER = block.load("//blocks/buffer:buffer")
buffer = BUFFER.generator
inverter = block.load("//blocks/inverter:inverter").generator

_BUFFER = "//blocks/buffer:buffer"
_INVERTER = "//blocks/inverter:inverter"
_PDKS = ("gf180mcuD", "sky130A")

# The narrowest second stage that the inverter draws, as a multiple of the
# first's widths (sky130A's least NMOS width; on gf180mcuD, the narrowest
# whose diagram lowers), and the widest that its rows draw.
_RANGE = {"gf180mcuD": (0.6, 7.8), "sky130A": (0.35, 4.4)}

# The narrowest second stage beyond the range, on the grid of 0.05 that it
# is stated on, and why the buffer refuses it: on both PDKs its rows' reach
# rule, a point of its diffusion beyond the latch-up distance of its taps.
_BEYOND = {
    "gf180mcuD": (7.85, "from the contacts of the nearest tap rows that reach it"),
    "sky130A": (4.45, "from the contacts of the nearest tap rows that reach it"),
}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """What draws the buffer and its stages from their diagrams in the
    test's process, and each PDK's built cells, from the test's arguments."""

    cells: dict[str, Path] = {}
    gds: dict[str, Path] = {}
    buffer: diagram_drawer.DiagramLayout
    inverter: diagram_drawer.DiagramLayout


def _params(pdk: str, k: float) -> BufferParameters:
    """The buffer's parameters, with the second stage k times as wide as
    the first, on a 10 nm grid, and otherwise its own: with a well tap
    between its rows on sky130A."""
    p = BUFFER.parameters(pdk, BufferParameters)
    p.second.wn.um = round(p.first.wn.um * k, 2)
    p.second.wp.um = round(p.first.wp.um * k, 2)
    return p


# Second stages, as multiples of the first's widths, at which the
# diagram's `when` chooses one order of its tracks and the other would
# draw another layout or none, and the net whose m4 wire it puts higher,
# `mid` or `y` (decisions/blocks.md, "The buffer's layout is its stick
# diagram, ..."): at the first's widths, a tie, `mid` on top, where both
# orders draw on gf180mcuD; just wider, `y` on top; and within the range on
# sky130A, at 2.35 times, `y` on top, where `mid` on top draws nothing, so
# that a switch moved there fails.
_ORDERS = (
    ("gf180mcuD", 1.0, "mid"),
    ("gf180mcuD", 1.05, "y"),
    ("sky130A", 2.35, "y"),
)


def _draw(p: BufferParameters, pdk: str) -> child_cells.Drawing:
    """The buffer drawn from its diagram at `p` on `pdk`, its stages' cells
    drawn first, in this process, from the inverter's diagram, as a sweep
    draws them."""
    return child_cells.draw(_Files.buffer, p, pdk_testing.load(pdk), [_Files.inverter])


def _at(reference: gdstk.Reference) -> tuple[int, int, float, bool]:
    """Where `reference`, read in nm, places its cell, and how turned."""
    x, y = reference.origin
    return (round(x), round(y), reference.rotation, reference.x_reflection)


def _box_of(polygons: list[gdstk.Polygon]) -> tuple[int, int, int, int]:
    """The box of `polygons`, read in nm, as whole nm."""
    xs = [round(x) for p in polygons for x, _ in p.points]
    ys = [round(y) for p in polygons for _, y in p.points]
    return (min(xs), min(ys), max(xs), max(ys))


def _rectangle(polygon: gdstk.Polygon) -> tuple[int, int, int, int] | None:
    """`polygon`'s box where it is an axis-aligned rectangle, else None:
    four corners, in order, each edge horizontal or vertical, by turns, so
    that a polygon of the same corners that crosses itself isn't one."""
    points = [(round(x), round(y)) for x, y in polygon.points]
    if len(points) != 4:
        return None
    edges = list(zip(points, points[1:] + points[:1]))
    across = [a[1] == b[1] and a[0] != b[0] for a, b in edges]
    up = [a[0] == b[0] and a[1] != b[1] for a, b in edges]
    if not all(h != v for h, v in zip(across, up)):
        return None
    if not all(across[i] != across[i - 1] for i in range(4)):
        return None
    box = _box_of([polygon])
    corners = {(box[0], box[1]), (box[0], box[3]), (box[2], box[1]), (box[2], box[3])}
    return box if set(points) == corners else None


def _joining(cell: Cell) -> bool:
    """Whether one piece of `mid`'s metal on m4, its shapes there joined by
    touch, reaches over both of the cell's stages: a pad over each, apart,
    doesn't join them."""
    rects = [s.rect for s in cell.shapes if s.net == "mid" and s.layer == "m4"]
    return any(
        all(any(rects[i].overlaps(x.bbox) for i in piece) for x in cell.instances)
        for piece in geometry.regions(rects)
    )


class JoinTest(unittest.TestCase):
    def test_the_stages_join_over_the_stated_range(self) -> None:
        # Drawing finishes the cell, which checks that the middle node
        # joins both stages.
        for pdk, ends in _RANGE.items():
            for k in ends:
                with self.subTest(pdk=pdk, k=k):
                    _draw(_params(pdk, k), pdk)

    def test_the_second_stages_widths_choose_the_tracks_order(self) -> None:
        for pdk, k, top in _ORDERS:
            with self.subTest(pdk=pdk, k=k):
                cell = _draw(_params(pdk, k), pdk).cell
                heights = {
                    net: [
                        (s.rect.y0 + s.rect.y1) / 2
                        for s in cell.shapes
                        if s.layer == "m4" and s.net == net
                    ]
                    for net in ("mid", "y")
                }
                lower = "y" if top == "mid" else "mid"
                self.assertGreater(min(heights[top]), max(heights[lower]))

    def test_not_beyond_it(self) -> None:
        for pdk, (k, refused) in _BEYOND.items():
            with (
                self.subTest(pdk=pdk),
                self.assertRaisesRegex(LayoutError, refused),
            ):
                _draw(_params(pdk, k), pdk)

    def test_the_joins_run_over_the_stages_whose_marks_stay(self) -> None:
        # The buffer's join of its stages, `mid`, its diagram's track on m4,
        # runs over both stages in one piece of metal, each stage drawn from
        # the inverter's diagram, which states nothing for it: a stage's
        # fill gives way to a parent's metal on m1 to m5. Each stage's marks
        # on m3 and m4 stay whole in its placement's fill cell of the
        # buffer's filled GDS, each one rectangle exactly over the stage's
        # box where the buffer places it, so that a chip's fill keeps off it.
        for pdk in _RANGE:
            with self.subTest(pdk=pdk):
                cell = from_library(
                    cell_pb2.Library.FromString(_Files.cells[pdk].read_bytes())
                )
                self.assertEqual(len(cell.instances), 2)
                self.assertTrue(_joining(cell))
                library = gdstk.read_gds(str(_Files.gds[pdk]), unit=1e-9)
                (top,) = library.top_level()
                assert isinstance(top, gdstk.Cell)
                (holder,) = [c for c in library.cells if c.name == top.name + SUFFIX]
                assert isinstance(holder, gdstk.Cell)
                self.assertEqual(len(holder.references), 2)
                fill = pdk_testing.load(pdk).descriptor.verification.fill
                marks = [m for m in fill.marks if {"m3", "m4"} & set(m.keeps)]
                self.assertEqual(len(marks), 2, [m.name for m in marks])
                for placement in holder.references:
                    # The stage that the fill cell's placement stands at.
                    (stage,) = [
                        r
                        for r in top.references
                        if r.cell is not holder and _at(r) == _at(placement)
                    ]
                    box = _box_of(stage.get_polygons())
                    for mark in marks:
                        on = placement.get_polygons(
                            layer=mark.gds.layer, datatype=mark.gds.datatype
                        )
                        self.assertEqual(len(on), 1, mark.name)
                        self.assertEqual(_rectangle(on[0]), box, mark.name)

    def test_not_at_the_first_stages_widths_with_a_well_tap(self) -> None:
        # Cells are named after their schematic's module, and the well tap
        # doesn't change the circuit: a second stage at the first's widths
        # with one is the first's module drawn otherwise.
        with self.assertRaisesRegex(LayoutError, "two different cells are named"):
            _draw(_params("sky130A", 1.0), "sky130A")


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", action="append", default=[], help="pdk=rlocation")
    p.add_argument("--gds", action="append", default=[], help="pdk=rlocation")
    p.add_argument("--buffer-diagram", required=True)
    p.add_argument("--inverter-diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    for item in args.cells:
        pdk, _, rlocation = item.partition("=")
        _Files.cells[pdk] = _runfile(rlocation)
    for item in args.gds:
        pdk, _, rlocation = item.partition("=")
        _Files.gds[pdk] = _runfile(rlocation)
    programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    # The buffer's descriptors hold the inverter's parameters too, which
    # its own fields are, and type both diagrams.
    descriptors = _runfile(args.descriptors)
    _Files.buffer = diagram_drawer.DiagramLayout(
        buffer,
        diagram.Diagram(_runfile(args.buffer_diagram), descriptors, _PDKS, _BUFFER),
        programs,
    )
    _Files.inverter = diagram_drawer.DiagramLayout(
        inverter,
        diagram.Diagram(_runfile(args.inverter_diagram), descriptors, _PDKS, _INVERTER),
        programs,
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
