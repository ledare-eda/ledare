"""A complete native-row specimen: a symmetric pair's rows, and the graph
that routes them, kept in textproto (testdata/assisted_pair.txtpb): each
net's gate and drain accessed on m2 and its mate's the image under
mirror_x, each landing ordered against the rows' bounds and exported, and
each vss source strapped down to the ground rail. A script selects the
pair's contacts by the schematic's intent with `matched_nets`
(ledare/layout/procedural/fixtures/matched_nets_terminals.stk.star). The
rows are their declarations given as data, placed as the drawing step
places a diagram's (`Layout.place_declarations`)."""

from dataclasses import dataclass
from pathlib import Path

from ledare import units
from ledare.layout.cell import Cell
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing import graph_texts
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.stick.cases import case_drawing
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.schematic import Block, Netlist, ground, inp, out


def schematic(pdk: Pdk, *, fingers: int = 2) -> Block:
    n = Netlist()
    device = pdk.device_class("core").nmos(
        w=units.um(4), l=units.um(1), fingers=fingers
    )
    n.add("M1", device, d="outa", g="ina", s="vss", b="vss")
    n.add("M2", device, d="outb", g="inb", s="vss", b="vss")
    n.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    return n.build(
        "assisted_pair",
        [inp("ina"), inp("inb"), out("outa"), out("outb"), ground("vss")],
    )


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    native: NativeRows
    graph: Graph
    drawn: DrawnGraph

    @property
    def rows(self) -> Rows:
        """The rows' message of the specimen's rows as placed
        (rows/placed.proto, `NativeRows.placed`), at their gap stated,
        which the inspection reads as it reads a drawing's rows that its
        lowering drew on (the drawing program's ``--lowered-rows``)."""
        placed = self.native.placed
        assert placed is not None, "rows placed by the placement hold its message"
        return placed.rows

    @property
    def lowered(self) -> Drawn:
        """What the specimen's lowering drew, as the lowering's `Drawn`, which
        the inspection reads alone (inspection.py's `inspect`): the fields of
        it that the Python lowering's `DrawnGraph` keeps (lowered.py's
        `_drawn_graph`), the rest, which the inspection doesn't read, empty.
        The specimen alone lowers a `Layout` built in Python for the
        inspection, until that lowering goes (proposals/layout_in_rust.md,
        step 17)."""
        drawn = self.drawn
        return Drawn(
            points=drawn.points,
            shapes=drawn.shapes,
            constraints=drawn.constraints,
            runs=drawn.runs,
            access_bounds=drawn.access_bounds,
            orders=drawn.orders,
        )


def graph() -> Graph:
    """The specimen's graph, built from ina and outa."""
    return graph_texts.read(Path(__file__).parent / "testdata" / "assisted_pair.txtpb")


def build(pdk: Pdk) -> Case:
    block = schematic(pdk)
    layout = Layout(block, pdk)
    native = layout.place_declarations(
        case_drawing.declarations(
            case_drawing.transistors("devices", "M1", sd="down", right=["M2"]),
            case_drawing.taps("ground", "vss"),
            gaps=[2000],
        )
    )
    routing = graph()
    drawn = apply_lowering(layout, routing, native.pins, objects_of(native))
    return Case(block, layout.finish(), native, routing, drawn)
