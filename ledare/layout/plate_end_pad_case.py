# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A specimen of G13's end pads beside a MIM capacitor's bottom plate as
its decks grow it (the crate `relaxed_pads`'s `end_pads`): one unit of a capacitor on
gf180mcuD, placed in a row of capacitor units from a procedural layout of
the row alone (`script_layout` + `draw --placed`), its leg down, whose foot
stands where the decks' plate ends, a stub as wide as the leg down from the
foot to a via up with two cuts side by side, and a track on the metal above
running right from the via, as a channel below a row of capacitor units draws
them. The via's pad stands `GAP` below the foot, past the capacitor's space,
as the lowering holds it; the end pads that G13's reading asks at its cuts
would stand within that space, where MIMTM.1 finds them, and `finish_placed`
draws none of them, saying why (decisions/layout_library.md, "A finished cell
draws G13's wider metal lines and cut end pads by default ...")."""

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
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.schematic import Netlist, inout

# The unit's sides, the least that gf180mcuD's MIMTM.8a allows with room.
SIDE = 5000

# How far below the leg's foot the via's pad stands: the capacitor's
# space, 1.2 um, and 75 nm, as the reproducer of commit 41121506a's turned units
# found it.
GAP = 1275

_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_SCRIPT_LAYOUT = own_path("ledare/layout/procedural/script_layout")
_DRAW = own_path("ledare/layout/draw/draw")
_FINISH_PLACED = own_path("ledare/layout/draw/finish_placed")


@dataclass(frozen=True)
class Case:
    """The finished cell, the bottom plate's layer, the via's cuts on it,
    the leg's foot's edge where the decks' plate ends, and the GDS bytes
    written directly by `finish_placed`."""

    cell: Cell
    bottom: str
    cuts: tuple[Rect, ...]
    foot: int
    gds: bytes


# The unit, its leg down, as a procedural layout of its row alone, which
# `script_layout` + `draw --placed` places as the drawing step's script mode
# does.
_UNIT = """def layout():
    place_rows([capacitor_units("unit", "C", legs = "down")])
"""


def _run(command: list[str], step: str) -> None:
    ran = subprocess.run(command, capture_output=True, text=True, check=False)
    if ran.returncode != 0:
        output = (ran.stderr or ran.stdout).strip()
        raise LayoutError(f"{step} exited {ran.returncode}: {output}")


def _add_shape(
    placed: draw_placed_pb2.Placed,
    layer: str,
    rect: Rect,
    net: str,
    source: cell_pb2.Shape.Source.ValueType,
) -> None:
    shape = placed.cell.shapes.add(layer=layer, net=net, source=source)
    shape.rect.CopyFrom(cell_pb2.Rect(x0=rect.x0, y0=rect.y0, x1=rect.x1, y1=rect.y1))


def _add_pin(placed: draw_placed_pb2.Placed, net: str, layer: str, rect: Rect) -> None:
    pin = placed.cell.pins.add(net=net, layer=layer)
    pin.rect.CopyFrom(cell_pb2.Rect(x0=rect.x0, y0=rect.y0, x1=rect.x1, y1=rect.y1))


def build(pdk: Pdk) -> Case:
    """The specimen on `pdk`, finished through `finish_placed`: a PDK whose
    capacitor states a reach (`CapacitorLayout.plate_reach_nm`)."""
    netlist = Netlist()
    netlist.add(
        "C",
        pdk.capacitor_class("mim").capacitor(w=SIDE, l=SIDE),
        a="top",
        b="bottom",
    )
    block = netlist.build("plate_end_pad", [inout("top"), inout("bottom")])
    tech = Tech(pdk)
    script_bin = placed_rows_testing.runfile(_SCRIPT_LAYOUT)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    finish_bin = placed_rows_testing.runfile(_FINISH_PLACED)
    descriptors = placed_rows_testing.runfile(_CASES_DESCRIPTORS)

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        script_path = work / "plate_end_pad.stk.star"
        script_path.write_text(_UNIT)
        params = NoParameters()
        parameters_path = work / "parameters.binpb"
        parameters_path.write_bytes(params.SerializeToString(deterministic=True))
        parameters_text = work / "parameters.txtpb"
        parameters_text.write_text("# proto-message: ledare.NoParameters\n")
        circuit_path = work / "circuit.binpb"
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        descriptor_path = work / "descriptor.binpb"
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        declarations_path = work / "declarations.binpb"
        statements_path = work / "rows_statements.binpb"
        rows_path = work / "rows.binpb"
        expanded_path = work / "expanded.binpb"
        placed_path = work / "placed.binpb"

        _run(
            [
                str(script_bin),
                f"--script={script_path}",
                "--name=plate_end_pad.stk.star",
                f"--descriptors={descriptors}",
                f"--parameters-text={parameters_text}",
                f"--parameters={parameters_path}",
                f"--circuit={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--rows-statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--text={work / 'text.txt'}",
                "--allow-unpinned-ports",
            ],
            "script_layout on plate_end_pad.stk.star",
        )
        _run(
            [
                str(draw_bin),
                "draw",
                "--block=//ledare/layout:plate_end_pad",
                "--variant=plate_end_pad",
                f"--pdk={pdk.name}",
                f"--script={script_path}",
                f"--descriptors={descriptors}",
                f"--pdks={','.join(placed_rows_testing.PDKS)}",
                f"--parameters-text={parameters_text}",
                f"--parameters={parameters_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'drawn.gds'}",
                f"--cells={work / 'cells.binpb'}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit_drawn.binpb'}",
                f"--placed={placed_path}",
            ],
            "draw --placed on plate_end_pad.stk.star",
        )

        placed = draw_placed_pb2.Placed.FromString(placed_path.read_bytes())
        pins_by_name = {pin.name: pin.shape for pin in placed.rows.rows.pins}
        leg_shape = pins_by_name["unit.C.b.0"]
        top_shape = pins_by_name["unit.C.a.0"]
        leg_rect = Rect.of(leg_shape.rect)
        top_rect = Rect.of(top_shape.rect)
        bottom, above = leg_shape.layer, top_shape.layer
        cut = tech.cut_between(bottom, above)
        enclosure = tech.enclosure(bottom, cut.name)
        wire = max(cut.size_nm + 2 * enclosure.sides, tech.width(bottom))
        # The row's leg ends at its foot, where the decks' plate ends.
        foot = leg_rect.y0
        x0 = tech.snap_down(leg_rect.cx) - wire // 2
        net = leg_shape.net
        block_shape = cell_pb2.Shape.BLOCK
        # The via's pad, its two cuts along x, as tall as a cut and its sides'
        # enclosure, its top `GAP` below the foot.
        height = cut.size_nm + 2 * enclosure.sides
        y = foot - GAP - height // 2
        x = x0 + wire // 2
        regions = primitives.row_regions(tech, bottom, above, 2, "x")
        for shape in primitives.via(
            tech, bottom, above, x, y, net, None, (bottom, above), regions=regions
        ):
            _add_shape(
                placed, shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED
            )
        # The stub, from the pad's bottom edge, as the lowering draws a wire
        # into a via's pad.
        _add_shape(
            placed, bottom, Rect(x0, y - height // 2, x0 + wire, foot), net, block_shape
        )
        track = tech.width(above)
        # The track turns down at its end to the net's pin, below the via, so
        # that the cell's box leaves its pads room.
        end = x + 4 * SIDE // 5
        _add_shape(
            placed,
            above,
            Rect(x, y - track // 2, end, y + track // 2),
            net,
            block_shape,
        )
        down = Rect(end - track, y - SIDE // 2, end, y + track // 2)
        _add_shape(placed, above, down, net, block_shape)
        _add_pin(placed, net, above, Rect(down.x0, down.y0, down.x1, down.y0 + track))
        _add_pin(placed, top_shape.net, top_shape.layer, top_rect)

        mutated_path = work / "mutated.binpb"
        mutated_path.write_bytes(placed.SerializeToString())
        fin_cells = work / "fin_cells.binpb"
        fin_gds = work / "plate_end_pad.gds"
        _run(
            [
                str(finish_bin),
                f"--placed={mutated_path}",
                f"--declarations={declarations_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--cells={fin_cells}",
                f"--gds={fin_gds}",
            ],
            "finish_placed on plate_end_pad",
        )
        cell = from_library(cell_pb2.Library.FromString(fin_cells.read_bytes()))
        cuts = tuple(
            s.rect
            for s in cell.shapes
            if s.layer == cut.name and s.rect.y0 < foot and s.rect.y1 > y - height
        )
        return Case(cell, bottom, cuts, foot, fin_gds.read_bytes())
