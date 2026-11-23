"""A specimen of G13's end pads beside a MIM capacitor's bottom plate as
its decks grow it (`relaxed_rules.end_pads`): one unit of a capacitor on
gf180mcuD, a leg of the bottom plate's metal below it as long as the
plate's reach less the plate's enclosure of the top plate, so that its
foot stands where the decks' plate ends, a stub as wide as the leg down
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

from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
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
    unit = layout.capacitor_unit("C")
    unit.place(left=0, bottom=0)
    plate = unit.terminal("C", "b")
    bottom, above = plate.layer, unit.terminal("C", "a").layer
    rules = next(c for c in pdk.descriptor.layout.capacitors if c.bottom == bottom)
    cut = tech.cut_between(bottom, above)
    enclosure = tech.enclosure(bottom, cut.name)
    wire = max(cut.size_nm + 2 * enclosure.sides, tech.width(bottom))
    b = plate.rect
    leg = rules.plate_reach_nm - tech.enclosure(bottom, rules.plate).sides
    foot = b.y0 - leg
    x0 = tech.snap_down(b.cx) - wire // 2
    layout.add(bottom, Rect(x0, foot, x0 + wire, b.y0), plate.net)
    # The via's pad, its two cuts along x, as tall as a cut and its sides'
    # enclosure, its top `GAP` below the foot.
    height = cut.size_nm + 2 * enclosure.sides
    y = foot - GAP - height // 2
    x = x0 + wire // 2
    layout.via(plate.net, x, y, bottom, above, landed=(bottom, above), cuts=2)
    # The stub, from the pad's bottom edge, as the lowering draws a wire
    # into a via's pad.
    layout.add(bottom, Rect(x0, y - height // 2, x0 + wire, foot), plate.net)
    track = tech.width(above)
    # The track turns down at its end to the net's pin, below the via, so
    # that the cell's box leaves its pads room.
    end = x + 4 * SIDE // 5
    layout.add(above, Rect(x, y - track // 2, end, y + track // 2), plate.net)
    down = Rect(end - track, y - SIDE // 2, end, y + track // 2)
    layout.add(above, down, plate.net)
    layout.pin(plate.net, above, Rect(down.x0, down.y0, down.x1, down.y0 + track))
    top = unit.terminal("C", "a")
    layout.pin(top.net, top.layer, top.rect)
    cell = layout.finish()
    cuts = tuple(
        s.rect
        for s in cell.shapes
        if s.layer == cut.name and s.rect.y0 < foot and s.rect.y1 > y - height
    )
    return Case(cell, bottom, cuts, foot)
