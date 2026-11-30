# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A specimen of the notches that G13's end pads would leave beside more
of their net (the crate `relaxed_pads`'s `end_pads`): two vias of one net at the
ends of two narrow m1 lines whose pads would stand nearer each other than
m1's space, though the lines don't, and a third line of the net, ending
where they do, that the second's pad would stand as near, the three
joined below, off the cell's mirror axes, so that the two vias are no
mirror pair. `finish_placed` draws both pads, with the net's metal
filling the room between them and between the second and the third
line, which DRC passes; on a PDK whose descriptor names no end pads, it
draws neither."""

from __future__ import annotations

import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

from ledare.layout import cell_pb2, placed_rows_testing
from ledare.layout.cell import Cell, from_library
from ledare.layout.devices import primitives
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.schematic import Netlist, inout

# The net of the lines, the vias and the rail.
NET = "p"

_FINISH_PLACED = own_path("ledare/layout/draw/finish_placed")


@dataclass(frozen=True)
class Case:
    cell: Cell
    # The vias' cuts, left and right.
    cuts: tuple[Rect, Rect]
    # Finished GDS bytes written directly by `finish_placed`.
    gds: bytes


def _add_shape(
    placed: draw_placed_pb2.Placed,
    layer: str,
    rect: Rect,
    net: str,
    source: cell_pb2.Shape.Source.ValueType,
) -> None:
    shape = placed.cell.shapes.add(layer=layer, net=net, source=source)
    shape.rect.CopyFrom(cell_pb2.Rect(x0=rect.x0, y0=rect.y0, x1=rect.x1, y1=rect.y1))


def build(pdk: Pdk) -> Case:
    """The specimen, its shapes written into a `Placed` cell, the vias'
    stacks as the PDK's rules draw them (`primitives.via`), finished through
    `finish_placed`."""
    netlist = Netlist()
    block = netlist.build("notched_pads", [inout(NET, no_connect=True)])
    tech = Tech(pdk)
    cut = tech.cut_between("m1", "m2")
    ends = tech.enclosure("m1", cut.name).ends
    space = tech.space("m1")
    # Lines a little wider than the cut, so at most twice its width, the
    # space and a grid step or four apart; their pads, wider by the cut's
    # end enclosure on each side, stand nearer than the space.
    line = cut.size_nm + 4 * tech.grid
    pitch = line + space + 4 * tech.grid
    top = cut.size_nm // 2 + ends
    xs = (pitch, 2 * pitch, 3 * pitch)
    cuts = []
    placed = draw_placed_pb2.Placed()
    for x in xs[:2]:
        for shape in primitives.via(tech, "m1", "m2", x, 0, NET, None, ("m1", "m2")):
            _add_shape(
                placed, shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED
            )
        cuts.append(Rect.centered(x, 0, cut.size_nm, cut.size_nm))
    # The third line ends where the others do, as metal of the net beyond
    # a cut, within the deck's reach of it, would make the cut no line's
    # end (the crate `relaxed_fill`'s `end_pad_candidates`).
    block_src = cell_pb2.Shape.BLOCK
    for x in xs:
        _add_shape(
            placed, "m1", Rect(x - line // 2, -2000, x + line // 2, top), NET, block_src
        )
    _add_shape(
        placed,
        "m1",
        Rect(xs[0] - line // 2, -2000, xs[2] + line // 2, -1500),
        NET,
        block_src,
    )
    _add_shape(placed, "m2", Rect(0, -line // 2, 4 * pitch, line // 2), NET, block_src)
    pin = placed.cell.pins.add(net=NET, layer="m2")
    pin.rect.CopyFrom(cell_pb2.Rect(x0=0, y0=-line // 2, x1=line, y1=line // 2))

    finish_bin = placed_rows_testing.runfile(_FINISH_PLACED)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        placed_path = work / "placed.binpb"
        circuit_path = work / "circuit.binpb"
        descriptor_path = work / "descriptor.binpb"
        cells_path = work / "cells.binpb"
        gds_path = work / "layout.gds"
        placed_path.write_bytes(placed.SerializeToString())
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        ran = subprocess.run(
            [
                str(finish_bin),
                f"--placed={placed_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--cells={cells_path}",
                f"--gds={gds_path}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if ran.returncode != 0:
            output = (ran.stderr or ran.stdout).strip()
            raise LayoutError(f"finish_placed exited {ran.returncode}: {output}")
        cell = from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))
        return Case(cell, (cuts[0], cuts[1]), gds_path.read_bytes())
