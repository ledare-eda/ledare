"""The current mirror (ic/blocks/current_mirror) as a specimen of native
placement and authored routing.

The block's own layout, from its parameters, and a variant of its picture
that the block doesn't draw: its output collected on m3 rather than m2,
over the block's schematic and placement.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Literal

from python.runfiles import runfiles

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import (
    ROUTING,
    current_mirror_layout,
    place_mirror,
)
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from ic.ledare import parameters
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block

# The block's picture with its output collected on m3.
ROUTING_M3 = ROUTING.replace("━", "═")

LAYERS: tuple[Literal["m2", "m3"], ...] = ("m2", "m3")


def params(pdk: str, overrides: str = "") -> CurrentMirrorParameters:
    """The block's parameters on `pdk`, from its parameter file, with the
    textproto `overrides` merged over them as a variant's are."""
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/current_mirror/parameters/{pdk}.textproto")
    assert path is not None
    base = parameters.parse(Path(path).read_text(), CurrentMirrorParameters)
    return parameters.overridden(base, overrides) if overrides else base


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    native: NativeRows


def build(
    pdk: Pdk,
    p: CurrentMirrorParameters | None = None,
    *,
    layer: Literal["m2", "m3"] = "m2",
) -> Case:
    """The mirror drawn from `p`, by default the block's parameters on
    `pdk`: the block's own layout, or with its output on m3."""
    p = p if p is not None else params(pdk.name)
    if layer == "m2":
        drawn = current_mirror_layout.draw(p, pdk)
        assert drawn.native_rows is not None
        return Case(drawn.schematic, drawn.cell, drawn.native_rows)
    layout = Layout(current_mirror(p, pdk), pdk)
    native = place_mirror(layout)
    draw(layout, expand(parse(ROUTING_M3), native, name="mirror"), native)
    return Case(layout.schematic, layout.finish(), native)
