"""A block of three transistors and an instance of drawn's, drawn from a
script whose subcells stand side by side in one row of cells beside the
instance, sliced_row.stk.star (procedural_layouts.md, "Subcells"):
`slice(i)`, as sliced.stk.star's, placed three times, the middle one
mirrored, and X3, the block drawn from its own script, which the build
fills in from its target. Each transistor has its own gate and drain, its
source and body the ground; X3's nets are the block's ports. Its
transistors' size is X3's. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn import drawn
from ledare.tests.script_layout_test.paired_pb2 import PairedParameters


@generator(
    parameters=PairedParameters,
    ports=[
        *(inp(f"g{i}") for i in range(3)),
        *(inout(f"d{i}") for i in range(3)),
        inp("inp"),
        inp("inn"),
        inout("outp"),
        inout("outn"),
        ground("vss"),
    ],
)
def sliced_row(p: PairedParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.drawn.w, l=core.min_length_nm, fingers=p.drawn.fingers)
    for i in range(3):
        netlist.add(f"M{i}", nmos, d=f"d{i}", g=f"g{i}", s="vss", b="vss")
    netlist.add(
        "X3",
        drawn(p.drawn, pdk),
        inp="inp",
        inn="inn",
        outp="outp",
        outn="outn",
        vss="vss",
    )
