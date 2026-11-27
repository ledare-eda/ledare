"""How the rows' placement reads the inverter's `abut("left", "right")`, which
each inverter's cell, drawn from the inverter's stick diagram, records
(decisions/routing.md, "Two cells of a row of cells stand edge to edge where
both abut there ..."), placing a buffer's two inverters in a row of cells, `cells("X1 X2")`, from
a diagram of rows alone (`case_drawing.rows`), on both PDKs: the buffer's own
two, of two sizes and heights, whose supply rails don't meet, stand by the
rules; two of one size, whose rails meet, edge to edge. The buffer's own
diagram places its inverters in a row of cells too (buffer.stk's
`cells("X1 X2")`), where they stand by the rules.

The test's arguments give what draws the inverter from its diagram:

    --diagram=<diagram rlocation>
    --descriptors=<code descriptors rlocation>
    --stick-declarations=<rlocation>
    --stick-expand=<rlocation>
    --pdk-descriptors=<rlocation> --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.buffer import buffer_parameters, buffer_pb2
from blocks.buffer.buffer import buffer
from blocks.inverter.inverter import inverter
from ledare.layout import cell_pb2, child_cells
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.rows.native import NativeRow
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import case_drawing
from ledare.pdk import pdk as pdk_lib


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """What draws the inverter from its diagram, from the test's arguments."""

    inverter: diagram.DiagramLayout


# The buffer's two inverters in one row of cells, as a diagram of rows alone.
_STAGES = """layout(
    frames = [
        frame(
            columns = [left_end(stages), right_end(stages)],
            rows = [stages := cells("X1 X2")],
        ),
    ],
)
"""


def _placed(
    parameters: buffer_pb2.BufferParameters, pdk: pdk_lib.Pdk, abut: bool = True
) -> tuple[Layout, NativeRow]:
    """The buffer at `parameters` on `pdk`, its inverters drawn from their
    diagram, the edges at which they abut cleared unless `abut`, placed in
    one row of cells from a diagram of rows alone, as the drawing step
    places them (`case_drawing.rows`), and the row as placed."""
    schematic = buffer(parameters, pdk)
    children = child_cells.drawn(schematic, pdk, [_Files.inverter])
    if not abut:
        cleared = []
        for child in children:
            library = cell_pb2.Library()
            library.CopyFrom(child.library)
            for cell in library.cells:
                cell.geometry.ClearField("abutting")
            cleared.append(
                ChildCell(child.generator, child.parameters, library, child.source)
            )
        children = ChildCells(cleared)
    layout = Layout(schematic, pdk, children)
    placed = case_drawing.rows(layout, "stages.stk", text=_STAGES)
    (stages,) = [r for r in placed.rows if r.declaration.name == "stages"]
    return layout, stages


def _gap(layout: Layout) -> int:
    """How far the second inverter's box stands right of the first's."""
    boxes = {i.name: i.bbox for i in layout.cell.instances}
    return boxes["X2"].x0 - boxes["X1"].x1


class BufferCellsAbutTest(unittest.TestCase):
    def _seam(self, layout: Layout, row: NativeRow) -> set[str]:
        """The two inverters' shapes that touch or overlap at the seam, by
        layer and net, each pair held to one of the buffer's nets, as
        `Layout.finish`'s check of shorts would hold them."""
        nets: dict[str, dict[str, str]] = {}
        for contact in row.contacts:
            _, instance, port = contact.name.split(".")[:3]
            nets.setdefault(instance, {})[port] = contact.shape.net
        placed = {i.name: i for i in layout.cell.instances}
        drawn: dict[str, list[tuple[str, str, Rect]]] = {}
        for k in ("X1", "X2"):
            instance = placed[k]
            drawn[k] = [
                (
                    shape.layer,
                    nets[k].get(shape.net, f"{k}/{shape.net}"),
                    instance.transform.rect(shape.rect),
                )
                for _, shape in instance.cell.flat()
                if shape.net
            ]
        met: set[str] = set()
        for layer, net, rect in drawn["X1"]:
            for other_layer, other, there in drawn["X2"]:
                if layer == other_layer and rect.touches(there):
                    self.assertEqual(net, other, f"{layer} at {rect} and {there}")
                    met.add(f"{layer} {net}")
        return met

    def test_inverters_abut_where_their_rails_meet(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                parameters = buffer_parameters.parameters(name)
                # The buffer's own inverters each abut at their left and
                # right edges, but the second, three times as wide, is the
                # taller, its supply rail above the first's, which would end
                # at the seam against the second's ordinary shapes: they
                # stand by the rules.
                layout, _ = _placed(parameters, pdk)
                for instance in layout.cell.instances:
                    self.assertEqual(instance.cell.abutting, {"left", "right"})
                self.assertGreater(_gap(layout), 0)
                # Two inverters of the first's size: their ground and supply
                # rails meet at the seam, each on one net, every other shape
                # of theirs keeping its margin from the edge, and they stand
                # edge to edge, the seam shorting nothing.
                twins = buffer_pb2.BufferParameters()
                twins.CopyFrom(parameters)
                twins.second.CopyFrom(twins.first)
                layout, row = _placed(twins, pdk)
                self.assertEqual(_gap(layout), 0)
                self.assertTrue({"m1 vss", "m1 vdd"} <= self._seam(layout, row))
                # The same cells stating no edge stand apart by the rules
                # between their shapes: the cells' `abut` is what stands
                # them together.
                layout, _ = _placed(twins, pdk, abut=False)
                self.assertGreater(_gap(layout), 0)


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--diagram", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--draw", required=True)
    args, rest = parser.parse_known_args(argv[1:])
    _Files.inverter = diagram.DiagramLayout(
        inverter,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.descriptors),
            ("gf180mcuD", "sky130A"),
            "//blocks/inverter:inverter",
        ),
        diagram.Programs(
            _runfile(args.stick_declarations),
            _runfile(args.stick_expand),
            _runfile(args.pdk_descriptors),
            _runfile(args.draw),
        ),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
