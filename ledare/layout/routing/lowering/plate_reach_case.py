"""Two units of one MIM capacitor, each bottom plate left downwards on its
own metal and the two joined on the metal above (plate_reach_check_test;
the lowering's of them are in Rust, cases/plate_reach.rs): from the plate itself, or from the foot of a leg
of the plate's metal drawn before the routing, by a stub as wide as a via's
pad down to a via up, the vias joined by a track. The units stand far apart,
so that nothing but the landings asks anything of the decks.

The lowering holds each routed shape of the bottom plate's layer the
capacitor's space from the plate as the decks grow it, whatever its net, on
a PDK whose capacitor states a reach (decisions/routing.md, "The proof
holds a MIM capacitor's bottom plate as its decks grow it ..."), and a cut
on the plate cut's GDS layer its contact space from the top plate.

The units are the cell of a block of their own, X, which the case's layout
places: their shapes the device library's drawing of a unit
(`passives.capacitor_unit`), written into that cell directly where the case
puts them, as no row of capacitor units states a leg of the case's length,
or none, which the case's legs are. The legs too are written into the case's
cell directly."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import passives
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
    stubs' and legs' width, the units' bottom plates and top plates, each
    unit's terminal over its top plate, left to right, and the legs that
    the case drew in its own cell, none where it draws none."""

    layout: Layout
    drawn: DrawnGraph
    block: Block
    bottom: str
    cut: str
    wire: int
    plates: tuple[Rect, ...]
    tops: tuple[Rect, ...]
    terminals: tuple[Shape, ...]
    legs: tuple[Rect, ...]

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
    units = Netlist()
    units.add(
        "C",
        pdk.capacitor_class("mim").capacitor(
            w=SIDES[pdk.name], l=SIDES[pdk.name], multiplier=2
        ),
        a="top",
        b="bottom",
    )
    child = units.build("plate_reach_units", [inout("top"), inout("bottom")])
    netlist = Netlist()
    netlist.add("X", child, top="top", bottom="bottom")
    block = netlist.build("plate_reach", [inout("top"), inout("bottom")])
    layout = Layout(block, pdk)
    layout.state(*stated)
    tech = layout.tech
    (device,) = child.module.netlist.devices
    drawing = passives.capacitor_unit(tech, "C", device.pdk_capacitor)
    box = Rect.bounding(s.rect for s in drawing.shapes)
    first = next(t.shape for t in drawing.terminals if t.name == "b")
    bottom = first.layer
    above = next(t.shape for t in drawing.terminals if t.name == "a").layer
    rules = next(c for c in pdk.descriptor.layout.capacitors if c.bottom == bottom)
    # Each unit where `Layout.capacitor_unit`'s `place` put it: its box's
    # left `k` plates' widths and `APART` each to the right, its bottom at 0.
    cell = Cell(child.name)
    plates: list[Shape] = []
    terminals: list[Shape] = []
    for k in range(2):
        dx, dy = k * (first.rect.width + APART) - box.x0, -box.y0
        drawn = [s.replace(rect=s.rect.moved(dx, dy)) for s in drawing.shapes]
        for shape in drawn:
            cell.add(shape.layer, shape.rect, shape.net)
        for terminal in drawing.terminals:
            moved = terminal.shape.rect.moved(dx, dy)
            # A pin stands on its net's metal: the unit's drawing covers
            # its terminal, which the child's cell, data that no finish
            # checks here, exports.
            if not any(
                s.layer == terminal.shape.layer
                and s.net == terminal.shape.net
                and s.rect.contains(moved)
                for s in drawn
            ):
                raise ValueError(
                    f"unit {k}'s drawing leaves its terminal {terminal.name}, "
                    f"{terminal.shape.layer} {moved}, uncovered"
                )
            cell.pin(terminal.shape.net, terminal.shape.layer, moved)
            if terminal.name == "b":
                plates.append(Shape(bottom, moved, terminal.shape.net))
            else:
                terminals.append(terminal.shape.replace(rect=moved))
    cell.freeze()
    layout.cell.place("X", cell)
    cut = tech.cut_between(bottom, above)
    wire = max(
        cut.size_nm + 2 * tech.enclosure(bottom, cut.name).sides, tech.width(bottom)
    )
    pins: dict[str, Shape] = {}
    objects: dict[str, Object] = {}
    legs: list[Rect] = []
    for k, plate in enumerate(plates):
        b = plate.rect
        pins[f"b{k}"] = plate
        if leg:
            x0 = tech.snap_down(b.cx) - wire // 2
            legs.append(Rect(x0, b.y0 - leg, x0 + wire, b.y0))
            layout.cell.add(bottom, legs[-1], plate.net, cell_pb2.Shape.BLOCK)
            foot = Rect(x0, b.y0 - leg, x0 + wire, b.y0 - leg + wire)
            pins[f"b{k}"] = Shape(bottom, foot, plate.net)
        if held:
            objects[f"unit{k}"] = Object(
                rect=Rect(b.x0, b.y0 - leg - (0 if tight else wire), b.x1, b.y1),
                spaces={bottom: rules.space_nm},
            )
    # A unit's top plate, which its bottom plate encloses by the rules'.
    enclosure = tech.enclosure(bottom, rules.plate).sides
    tops = tuple(p.rect.grown(-enclosure, -enclosure) for p in plates)
    drawn = apply_lowering(layout, _graph(bottom, above, wire), pins, objects or None)
    return Case(
        layout,
        drawn,
        block,
        bottom,
        cut.name,
        wire,
        tuple(p.rect for p in plates),
        tops,
        tuple(terminals),
        tuple(legs),
    )
