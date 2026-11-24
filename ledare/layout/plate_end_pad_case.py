"""A specimen of G13's end pads beside a MIM capacitor's bottom plate as
its decks grow it (`relaxed_rules.end_pads`): one unit of a capacitor on
gf180mcuD, placed in a row of capacitor units from a procedural layout of
the row alone, its leg down, whose foot stands where the decks' plate
ends, a stub as wide as the leg down
from the foot to a via up with two cuts side by side, and a track on the
metal above running right from the via, as a channel below a row of
capacitor units draws them. The via's pad stands `GAP` below the foot,
past the capacitor's space, as the lowering holds it; the end pads that
G13's reading asks at its cuts would stand within that space, where
MIMTM.1 finds them, and `Layout.finish` draws none of them, saying why
(decisions/layout_library.md, "A finished cell draws G13's wider metal
lines and cut end pads by default ...")."""

from __future__ import annotations

from dataclasses import dataclass

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.stick.cases import script_rows
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, inout

# The unit's sides, the least that gf180mcuD's MIMTM.8a allows with room.
SIDE = 5000

# How far below the leg's foot the via's pad stands: the capacitor's
# space, 1.2 um, and 75 nm, as the reproducer of !1124's turned units
# found it.
GAP = 1275


@dataclass(frozen=True)
class Case:
    """The finished cell, the bottom plate's layer, the via's cuts on it
    and the leg's foot's edge, where the decks' plate ends."""

    cell: Cell
    bottom: str
    cuts: tuple[Rect, ...]
    foot: int


# The unit, its leg down, as a procedural layout of its row alone, which a
# `Layout` places as the drawing step's script mode does.
_UNIT = """def layout():
    place_rows([capacitor_units("unit", "C", legs = "down")])
"""


def build(pdk: Pdk) -> Case:
    """The specimen on `pdk`, finished: a PDK whose capacitor states a
    reach (`CapacitorLayout.plate_reach_nm`)."""
    netlist = Netlist()
    netlist.add(
        "C",
        pdk.capacitor_class("mim").capacitor(w=SIDE, l=SIDE),
        a="top",
        b="bottom",
    )
    block = netlist.build("plate_end_pad", [inout("top"), inout("bottom")])
    layout = Layout(block, pdk)
    tech = layout.tech
    native = script_rows.rows(layout, "plate_end_pad.stk.star", text=_UNIT)
    (row,) = native.rows
    leg, top = row.terminal("C", "b.0"), row.terminal("C", "a.0")
    assert leg is not None and top is not None
    bottom, above = leg.shape.layer, top.shape.layer
    cut = tech.cut_between(bottom, above)
    enclosure = tech.enclosure(bottom, cut.name)
    wire = max(cut.size_nm + 2 * enclosure.sides, tech.width(bottom))
    # The row's leg ends at its foot, where the decks' plate ends.
    foot = leg.shape.rect.y0
    x0 = tech.snap_down(leg.shape.rect.cx) - wire // 2
    net = leg.shape.net
    drawn = layout.cell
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
        drawn.add(shape.layer, shape.rect, shape.net, cell_pb2.Shape.GENERATED)
    # The stub, from the pad's bottom edge, as the lowering draws a wire
    # into a via's pad.
    drawn.add(bottom, Rect(x0, y - height // 2, x0 + wire, foot), net, block_shape)
    track = tech.width(above)
    # The track turns down at its end to the net's pin, below the via, so
    # that the cell's box leaves its pads room.
    end = x + 4 * SIDE // 5
    drawn.add(above, Rect(x, y - track // 2, end, y + track // 2), net, block_shape)
    down = Rect(end - track, y - SIDE // 2, end, y + track // 2)
    drawn.add(above, down, net, block_shape)
    drawn.pin(net, above, Rect(down.x0, down.y0, down.x1, down.y0 + track))
    drawn.pin(top.shape.net, top.shape.layer, top.shape.rect)
    cell = layout.finish()
    cuts = tuple(
        s.rect
        for s in cell.shapes
        if s.layer == cut.name and s.rect.y0 < foot and s.rect.y1 > y - height
    )
    return Case(cell, bottom, cuts, foot)
