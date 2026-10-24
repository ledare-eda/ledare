"""Self-contained mirror specimens for native placement and authored routing."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, row, tap
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

ROUTING = """
mirror [  vss.sd↓ @vss             iin.sd+g @iin             ]  # M2 M1 M2
            iout.sd↓ ━━━━━━━━━━━━@iout━━━━━━━━━━━━ iout.sd↓
ground [───────────────────────── vss ─────────────────────────]
"""

ROUTING_M3 = ROUTING.replace("━", "═")


@dataclass(frozen=True)
class Params:
    width_nm: int = 4000
    length_nm: int = 1000
    fingers: int = 2
    ratio: int = 2


def schematic(p: Params, pdk: Pdk) -> Block:
    """Two matched transistors sharing their gates and sources."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=p.width_nm, l=p.length_nm, fingers=p.fingers),
        d="iin",
        g="iin",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M2",
        core.nmos(w=p.width_nm, l=p.length_nm, fingers=p.fingers, multiplier=p.ratio),
        d="iout",
        g="iin",
        s="vss",
        b="vss",
    )
    netlist.add_intents(*moderate_match(("M1", "M2")))
    return netlist.build("current_mirror", [inout("iin"), inout("iout"), ground("vss")])


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    native: NativeRows


def place_mirror(layout: Layout, *, dummies: int = 0) -> NativeRows:
    """Place regression specimens, optionally with tied end dummies."""
    native = layout.place_rows(
        row("M2 M1 M2", name="mirror", sd="down", dummies=dummies),
        tap("vss", name="ground"),
        gaps=[2000],
    )
    if native.row(native.rows[0].declaration).sources("vss", kind="gate"):
        raise LayoutError(
            "current mirror: separate dummy gate contacts need additional routing; "
            "use dummies=0"
        )
    return native


def build(
    pdk: Pdk,
    *,
    params: Params | None = None,
    layer: Literal["m2", "m3"] = "m2",
    dummies: int = 0,
) -> Case:
    block = schematic(params if params is not None else Params(), pdk)
    layout = Layout(block, pdk)
    native = place_mirror(layout, dummies=dummies)
    picture = parse(ROUTING if layer == "m2" else ROUTING_M3)
    draw(layout, expand(picture, native, name="mirror"), native)
    return Case(block, layout.finish(), native)
