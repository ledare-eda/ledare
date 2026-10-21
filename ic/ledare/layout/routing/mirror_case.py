"""A complete authored current mirror using public native row placement.

This adapter exercises the block-owned construction, including M3 and dummy
variants beyond its M2 default.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import draw_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing import DrawnGraph, Routing
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    native: NativeRows
    routing: Routing
    drawn: DrawnGraph


def build(pdk: Pdk, *, layer: Literal["m2", "m3"] = "m2", dummies: int = 0) -> Case:
    params = CurrentMirrorParams(fingers=2, ratio=2)
    params.w.um = 4
    params.l.um = 1
    block = current_mirror(params, pdk)
    layout = Layout(block, pdk)
    result = draw_mirror(layout, layer=layer, dummies=dummies)
    return Case(block, layout.finish(), result.native, result.routing, result.drawn)
