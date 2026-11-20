"""A complete native-row specimen: a symmetric pair's rows, and the graph
that routes them, kept in textproto (testdata/assisted_pair*.txtpb): each
net's gate and drain accessed on m2 and its mate's the image under
mirror_x, each landing ordered against the rows' bounds and exported, and
each vss source strapped down to the ground rail. A script selects the
pair's contacts by the schematic's intent with `matched_nets`
(ledare/layout/procedural/fixtures/matched_nets_terminals.stk.star)."""

from dataclasses import dataclass
from pathlib import Path

from ledare import units
from ledare.layout.cell import Cell
from ledare.layout.layout import Layout, NativeRows, row, tap
from ledare.layout.routing import graph_texts
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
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


def graph(*, reverse: bool = False) -> Graph:
    """The specimen's graph, built from ina and outa, or from inb and outb
    when ``reverse``."""
    name = "assisted_pair_reversed" if reverse else "assisted_pair"
    return graph_texts.read(Path(__file__).parent / "testdata" / f"{name}.txtpb")


def build(pdk: Pdk, *, reverse: bool = False) -> Case:
    block = schematic(pdk)
    layout = Layout(block, pdk)
    devices = row("M1 | M2", name="devices", sd="down")
    ground_row = tap("vss", name="ground")
    native = layout.place_rows(devices, ground_row, gaps=[2000])
    routing = graph(reverse=reverse)
    drawn = apply_lowering(layout, routing, native.pins, objects_of(native))
    return Case(block, layout.finish(), native, routing, drawn)
