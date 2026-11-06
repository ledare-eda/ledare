"""A specimen of the notches that G13's end pads would leave beside more
of their net (`relaxed_rules.end_pads`): two vias of one net at the
ends of two narrow m1 lines whose pads would stand nearer each other than
m1's space, though the lines don't, and a third line of the net, ending
where they do, that the second's pad would stand as near, the three
joined below, off the cell's mirror axes, so that the two vias are no
mirror pair. `Layout.finish` draws both pads, with the net's metal
filling the room between them and between the second and the third
line, which DRC passes; on a PDK whose descriptor names no end pads, it
draws neither."""

from __future__ import annotations

from dataclasses import dataclass

from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, inout

# The net of the lines, the vias and the rail.
NET = "p"


@dataclass(frozen=True)
class Case:
    cell: Cell
    # The vias' cuts, left and right.
    cuts: tuple[Rect, Rect]


def build(pdk: Pdk) -> Case:
    """The specimen, finished."""
    netlist = Netlist()
    netlist.net(NET)
    layout = Layout(netlist.build("notched_pads", [inout(NET)]), pdk)
    tech = layout.tech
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
    for x in xs[:2]:
        layout.via(NET, x, 0, "m1", "m2", landed=("m1", "m2"))
        cuts.append(Rect.centered(x, 0, cut.size_nm, cut.size_nm))
    # The third line ends where the others do, as metal of the net beyond
    # a cut, within the deck's reach of it, would make the cut no line's
    # end (`relaxed_rules.end_pad_candidates_at_cut`).
    for x in xs:
        layout.add("m1", Rect(x - line // 2, -2000, x + line // 2, top), NET)
    layout.add("m1", Rect(xs[0] - line // 2, -2000, xs[2] + line // 2, -1500), NET)
    layout.add("m2", Rect(0, -line // 2, 4 * pitch, line // 2), NET)
    layout.pin(NET, "m2", Rect(0, -line // 2, line, line // 2))
    return Case(layout.finish(), (cuts[0], cuts[1]))
