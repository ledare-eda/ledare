"""Two units of one MIM capacitor, each bottom plate left downwards on its
own metal and the two joined on the metal above (plate_reach_test,
plate_reach_check_test): from the plate itself, or from the foot of a leg
of the plate's metal drawn before the routing, by a stub as wide as a via's
pad down to a via up, the vias joined by a track. The units stand far apart,
so that nothing but the landings asks anything of the decks.

The lowering holds each routed shape of the bottom plate's layer the
capacitor's space from the plate as the decks grow it, whatever its net, on
a PDK whose capacitor states a reach (decisions/routing.md, "The proof
holds a MIM capacitor's bottom plate as its decks grow it ..."), and a cut
on the plate cut's GDS layer its contact space from the top plate."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.routing.graph import Graph, Pin, Segment, Via
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering
from ledare.layout.routing.lowering import Object
from ledare.layout.statements import Stated
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Netlist, inout

# The units' capacitors' sides, the least that each PDK's rules allow
# with room (gf180mcuD's MIMTM.8a asks 5 um).
SIDES = {"sky130A": 3000, "gf180mcuD": 5000}

# How far apart the units stand beyond their plates.
APART = 20000


@dataclass(frozen=True)
class Case:
    """A case's layout, as the lowering left it, with its block, what the
    lowering drew (its end pads' rooms among it), and the rules' figures
    that the tests read: the bottom plate's layer, the cut up from it, the
    stubs' and legs' width, and the units' bottom plates and top plates."""

    layout: Layout
    drawn: DrawnGraph
    block: Block
    bottom: str
    cut: str
    wire: int
    plates: tuple[Rect, ...]
    tops: tuple[Rect, ...]

    @property
    def tech(self) -> Tech:
        return self.layout.tech

    def finished(self) -> Cell:
        """The layout's cell, finished."""
        return self.layout.finish()


def _graph(bottom: str, above: str, wire: int) -> Graph:
    """b0 and b1, each down on `bottom` by a stub `wire` wide to a via up to
    `above`, the two vias joined there by a track."""
    return Graph(
        nodes=(
            Pin("b0", "b0"),
            Pin("b1", "b1"),
            Via("v0", bottom, above),
            Via("v1", bottom, above),
        ),
        segments=(
            Segment("stub0", bottom, "b0", "v0", "down", width=wire),
            Segment("stub1", bottom, "b1", "v1", "down", width=wire),
            Segment("track", above, "v0", "v1", "right"),
        ),
    )


def build(
    pdk: Pdk,
    leg: int,
    held: bool = False,
    stated: Sequence[Stated] = (),
    tight: bool = False,
) -> Case:
    """The case on `pdk`, lowered: with no leg where `leg` is 0, the plate
    itself each stub's pin, else a leg `leg` nm long below the plate's
    middle, as wide as the stub, its foot, its last stub's width, the pin.
    Where `held`, each unit and its leg an object that keeps other metal of
    the bottom plate's layer the capacitor's space, as a capacitor row's
    bound does, so that the order completion can keep the vias' pads from
    the plate; where `tight`, each object ends at its leg's foot, as a
    capacitor row's bound does, else a stub's width past it. `stated` is
    stated of the layout before the lowering, as two cuts along x at the
    vias. Raises what the lowering raises."""
    netlist = Netlist()
    netlist.add(
        "C",
        pdk.capacitor_class("mim").capacitor(
            w=SIDES[pdk.name], l=SIDES[pdk.name], multiplier=2
        ),
        a="top",
        b="bottom",
    )
    block = netlist.build("plate_reach", [inout("top"), inout("bottom")])
    layout = Layout(block, pdk)
    layout.state(*stated)
    tech = layout.tech
    units = [layout.capacitor_unit("C") for _ in range(2)]
    first = units[0].terminal("C", "b")
    bottom, above = first.layer, units[0].terminal("C", "a").layer
    rules = next(c for c in pdk.descriptor.layout.capacitors if c.bottom == bottom)
    for k, unit in enumerate(units):
        unit.place(left=k * (first.rect.width + APART), bottom=0)
    cut = tech.cut_between(bottom, above)
    wire = max(
        cut.size_nm + 2 * tech.enclosure(bottom, cut.name).sides, tech.width(bottom)
    )
    pins: dict[str, Shape] = {}
    objects: dict[str, Object] = {}
    plates = []
    for k, unit in enumerate(units):
        plate = unit.terminal("C", "b")
        plates.append(plate.rect)
        b = plate.rect
        pins[f"b{k}"] = plate
        if leg:
            x0 = tech.snap_down(b.cx) - wire // 2
            layout.add(bottom, Rect(x0, b.y0 - leg, x0 + wire, b.y0), plate.net)
            foot = Rect(x0, b.y0 - leg, x0 + wire, b.y0 - leg + wire)
            pins[f"b{k}"] = Shape(bottom, foot, plate.net)
        if held:
            objects[f"unit{k}"] = Object(
                rect=Rect(b.x0, b.y0 - leg - (0 if tight else wire), b.x1, b.y1),
                spaces={bottom: rules.space_nm},
            )
    # A unit's top plate, which its bottom plate encloses by the rules'.
    enclosure = tech.enclosure(bottom, rules.plate).sides
    tops = tuple(p.grown(-enclosure, -enclosure) for p in plates)
    drawn = apply_lowering(layout, _graph(bottom, above, wire), pins, objects or None)
    return Case(layout, drawn, block, bottom, cut.name, wire, tuple(plates), tops)
