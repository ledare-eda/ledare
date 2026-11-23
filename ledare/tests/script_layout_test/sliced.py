"""A block of three transistors drawn from a script whose subcells are calls
of functions with arguments, sliced.stk.star (procedural_layouts.md,
"Subcells"): `slice(i)`, placed three times by the block's own layout, the
middle one mirrored, each placing `unit(i)`, which draws Mi over its tap, so
that its build draws two levels of subcells, three calls at each, the
block's `subcell_depth`. Each transistor has its own gate and drain, its
source and body the ground. Its size is drawn's transistors'. It has no
layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn_pb2 import DrawnParameters


@generator(
    parameters=DrawnParameters,
    ports=[
        *(inp(f"g{i}") for i in range(3)),
        *(inout(f"d{i}") for i in range(3)),
        ground("vss"),
    ],
)
def sliced(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    for i in range(3):
        netlist.add(f"M{i}", nmos, d=f"d{i}", g=f"g{i}", s="vss", b="vss")
