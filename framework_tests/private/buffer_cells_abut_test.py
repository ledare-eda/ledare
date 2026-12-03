# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""How the rows' placement reads the inverter's `abut("left", "right")`, which
each inverter's cell, drawn from the inverter's stick diagram through the Rust
layout binaries, records (decisions/routing.md, "Two cells of a row of cells
stand edge to edge where both abut there ..."), placing a buffer's two
inverters in a row of cells, `cells("X1 X2")`, from a diagram of rows alone
(`placed_rows_testing.run_stick_placed`), on both PDKs: the buffer's own two,
of two sizes and heights, whose supply rails don't meet, stand by the rules;
two of one size, whose rails meet, edge to edge. The buffer's own diagram
places its inverters in a row of cells too (buffer.stk's `cells("X1 X2")`),
where they stand by the rules.

The test's arguments give what draws the inverter from its diagram:

    --diagram=<diagram rlocation>
    --descriptors=<code descriptors rlocation>
    --stick-expand=<rlocation>
    --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from blocks.buffer import buffer_pb2
from blocks.buffer.buffer_pb2 import BufferParameters
from blocks.inverter import inverter_pb2
from ledare import block as block_lib
from ledare.layout import cell_pb2, placed_rows_testing
from ledare.layout.cell import Cell, from_library
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows import placed_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing

BUFFER = block_lib.load("//blocks/buffer:buffer")
buffer = BUFFER.generator
inverter = block_lib.load("//blocks/inverter:inverter").generator


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """What draws the inverter from its diagram, from the test's arguments."""

    diagram: Path
    descriptors: Path
    stick_expand: Path
    draw: Path


@dataclass(frozen=True)
class _PlacedInstance:
    """One inverter instance placed in `stages`, with its transform and box."""

    name: str
    cell: Cell
    transform: Transform
    bbox: Rect


@dataclass(frozen=True)
class _PlacedStages:
    """The `stages` row of cells as `place_rows` + `draw --placed` placed it."""

    instances: dict[str, _PlacedInstance]
    row: placed_pb2.Row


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


def _draw_inverter(
    parameters: inverter_pb2.InverterParameters, pdk: pdk_lib.Pdk
) -> Cell:
    """Draws the inverter at `parameters` on `pdk` from its stick diagram
    through `stick_declarations`, `place_rows`, `stick_expand`, and `draw`."""
    inv_block = inverter(parameters, pdk)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        prep = placed_rows_testing.prepare_stick(
            work,
            inv_block,
            pdk,
            label="//blocks/inverter:inverter",
            descriptors=_Files.descriptors,
            path=_Files.diagram,
            name="inverter.stk",
            parameters=parameters,
        )
        expanded_path = work / "expanded.binpb"
        cells_path = work / "cells.binpb"
        placed_rows_testing.run(
            [
                str(_Files.stick_expand),
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--message={prep.message}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                prep.variant_flag,
                f"--rows={prep.rows}",
                f"--output={expanded_path}",
            ],
            "stick_expand on inverter.stk",
        )
        placed_rows_testing.run(
            [
                str(_Files.draw),
                "draw",
                f"--block={prep.label}",
                f"--variant={prep.variant}",
                f"--pdk={pdk.name}",
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                f"--parameters-text={prep.parameters_text}",
                f"--parameters={prep.parameters}",
                f"--circuit-in={prep.circuit}",
                f"--images={prep.images}",
                f"--pdk-descriptor={prep.descriptor}",
                f"--declarations={prep.declared}",
                f"--statements={prep.statements}",
                f"--rows={prep.rows}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'drawn.gds'}",
                f"--cells={cells_path}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit.binpb'}",
            ],
            "draw on inverter.stk",
        )
        return from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))


def _without_abutting(cell: Cell, pdk: pdk_lib.Pdk) -> Cell:
    """A copy of `cell` with every cell's `abutting` edges cleared."""
    library = cell.library(pdk.name)
    for entry in library.cells:
        entry.geometry.ClearField("abutting")
    return from_library(library)


def _placed(
    parameters: buffer_pb2.BufferParameters,
    pdk: pdk_lib.Pdk,
    cache: dict[tuple[str, str], Cell],
    *,
    abut: bool = True,
) -> _PlacedStages:
    """The buffer at `parameters` on `pdk`, its inverters drawn from their
    diagram, the edges at which they abut cleared unless `abut`, placed in
    one row of cells from a diagram of rows alone (`run_stick_placed`)."""
    schematic = buffer(parameters, pdk)
    drawn_by_name: dict[str, Cell] = {}
    for stage in (parameters.first, parameters.second):
        inv_block = inverter(stage, pdk)
        key = (pdk.name, inv_block.name)
        if key not in cache:
            cache[key] = _draw_inverter(stage, pdk)
        if inv_block.name not in drawn_by_name:
            cell = cache[key]
            drawn_by_name[inv_block.name] = (
                cell if abut else _without_abutting(cell, pdk)
            )
    with tempfile.TemporaryDirectory() as directory:
        run = placed_rows_testing.run_stick_placed(
            Path(directory),
            schematic,
            pdk,
            label="//blocks/buffer:buffer",
            descriptors=_Files.descriptors,
            text=_STAGES,
            name="stages.stk",
            children=list(drawn_by_name.values()),
        )
    (stages,) = [r for r in run.placed.rows.rows.rows if r.name == "stages"]
    instances: dict[str, _PlacedInstance] = {}
    for placement in run.placed.instances:
        child = drawn_by_name[placement.cell]
        transform = Transform(
            placement.x, placement.y, placement.rotation, placement.mirror
        )
        instances[placement.name] = _PlacedInstance(
            name=placement.name,
            cell=child,
            transform=transform,
            bbox=transform.rect(child.bbox),
        )
    return _PlacedStages(instances=instances, row=stages)


def _gap(stages: _PlacedStages) -> int:
    """How far the second inverter's box stands right of the first's."""
    return stages.instances["X2"].bbox.x0 - stages.instances["X1"].bbox.x1


class BufferCellsAbutTest(unittest.TestCase):
    def _seam(self, stages: _PlacedStages) -> set[str]:
        """The two inverters' shapes that touch or overlap at the seam, by
        layer and net, each pair held to one of the buffer's nets, as
        `finish`'s check of shorts would hold them."""
        nets: dict[str, dict[str, str]] = {}
        for contact in stages.row.contacts:
            _, instance, port = contact.name.split(".")[:3]
            nets.setdefault(instance, {})[port] = contact.shape.net
        drawn: dict[str, list[tuple[str, str, Rect]]] = {}
        for k in ("X1", "X2"):
            instance = stages.instances[k]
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
        cache: dict[tuple[str, str], Cell] = {}
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                parameters = BUFFER.parameters(name, BufferParameters)
                # The buffer's own inverters each abut at their left and
                # right edges, but the second, three times as wide, is the
                # taller, its supply rail above the first's, which would end
                # at the seam against the second's ordinary shapes: they
                # stand by the rules.
                stages = _placed(parameters, pdk, cache)
                for instance in stages.instances.values():
                    self.assertEqual(instance.cell.abutting, {"left", "right"})
                self.assertGreater(_gap(stages), 0)
                # Two inverters of the first's size: their ground and supply
                # rails meet at the seam, each on one net, every other shape
                # of theirs keeping its margin from the edge, and they stand
                # edge to edge, the seam shorting nothing.
                twins = buffer_pb2.BufferParameters()
                twins.CopyFrom(parameters)
                twins.second.CopyFrom(twins.first)
                stages = _placed(twins, pdk, cache)
                self.assertEqual(_gap(stages), 0)
                self.assertTrue({"m1 vss", "m1 vdd"} <= self._seam(stages))
                # The same cells stating no edge stand apart by the rules
                # between their shapes: the cells' `abut` is what stands
                # them together.
                stages = _placed(twins, pdk, cache, abut=False)
                self.assertGreater(_gap(stages), 0)

    def test_seam_refuses_different_nets_touching_at_the_seam(self) -> None:
        """Seed: `_seam` maps each child's local net through `row.contacts` to
        its parent net and fails if two touching shapes across `X1` and `X2`
        share a local name (`rail`) mapped to different buffer nets."""
        left = Cell("inv_l")
        left.add("m1", Rect(-1000, 0, 0, 400), "rail")
        left.freeze()
        right = Cell("inv_r")
        right.add("m1", Rect(0, 0, 1000, 400), "rail")
        right.freeze()
        row = placed_pb2.Row(name="stages")
        row.contacts.add(name="stages.X1.rail", shape=cell_pb2.Shape(net="vdd"))
        row.contacts.add(name="stages.X2.rail", shape=cell_pb2.Shape(net="vss"))
        stages = _PlacedStages(
            instances={
                "X1": _PlacedInstance("X1", left, Transform(0, 0), left.bbox),
                "X2": _PlacedInstance("X2", right, Transform(0, 0), right.bbox),
            },
            row=row,
        )
        with self.assertRaises(AssertionError) as raised:
            self._seam(stages)
        self.assertEqual(
            str(raised.exception),
            "'vdd' != 'vss'\n- vdd\n+ vss\n : m1 at (-1, 0)-(0, 0.4) um and (0, 0)-(1, 0.4) um",
        )


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--diagram", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--draw", required=True)
    args, rest = parser.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.stick_expand = _runfile(args.stick_expand)
    _Files.draw = _runfile(args.draw)
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
