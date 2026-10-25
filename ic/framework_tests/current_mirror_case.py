"""The current mirror (ic/blocks/current_mirror) as a specimen of native
placement and authored routing.

The block's own layout, from its parameters, and a variant of its picture
that the block doesn't draw: its output collected on m3 rather than m2,
over the block's schematic and placement, at the block's parameters
(`params`), from its parameters library.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.blocks.current_mirror import current_mirror_parameters
from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import (
    ROUTING,
    current_mirror_layout,
    place_mirror,
)
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block

# The block's picture with its output collected on m3.
ROUTING_M3 = ROUTING.replace("━", "═")

LAYERS: tuple[Literal["m2", "m3"], ...] = ("m2", "m3")


# The block's processes.
PROCESSES = current_mirror_parameters.PROCESSES


def params(pdk: str) -> CurrentMirrorParameters:
    """The block's parameters on `pdk`, one of PROCESSES."""
    return current_mirror_parameters.parameters(pdk)


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    native: NativeRows


def build(
    pdk: Pdk,
    p: CurrentMirrorParameters,
    *,
    layer: Literal["m2", "m3"] = "m2",
) -> Case:
    """The mirror drawn from `p`: the block's own layout, or with its output
    on m3."""
    if layer == "m2":
        drawn = current_mirror_layout.draw(p, pdk)
        assert drawn.native_rows is not None
        return Case(drawn.schematic, drawn.cell, drawn.native_rows)
    layout = Layout(current_mirror(p, pdk), pdk)
    native = place_mirror(layout)
    draw(layout, expand(parse(ROUTING_M3), native, name="mirror"), native)
    return Case(layout.schematic, layout.finish(), native)
