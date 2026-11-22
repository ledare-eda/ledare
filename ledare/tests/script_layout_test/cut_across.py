"""A block with pairs and `parasitic_symmetry()` drawn from a script,
cut_across.stk.star, cut between its rows across its axis into two subcells
(procedural_layouts.md, "Subcells"), as subcell_test's `cut_paired` is cut
from its diagram: `upper`, the input pair M1 and M2, whose drains, xn and
xp, drive the gates of `lower`'s pair, M3 and M4. Each subcell draws its
pair about its own axis, at its x = 0, and stands alone in its row of cells,
mirrored, with that axis on the block's; xn and xp cross the cut, at pins
that are each other's images, and vss too, at a pin at each end of each
subcell's tap rail, and the block's own wires join them, one side's the
image of the other's, which its symmetry test compares as any wire. A fixture of the
cut's symmetry, which simulates nothing. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import ParasiticSymmetry, Symmetric, minimal_match
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn_pb2 import DrawnParameters


@generator(
    parameters=DrawnParameters,
    ports=[inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")],
)
def cut_across(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    netlist.add("M1", nmos, d="xn", g="inp", s="vss", b="vss")
    netlist.add("M2", nmos, d="xp", g="inn", s="vss", b="vss")
    netlist.add("M3", nmos, d="outn", g="xn", s="vss", b="vss")
    netlist.add("M4", nmos, d="outp", g="xp", s="vss", b="vss")
    netlist.add_intents(
        Symmetric(("M1", "M2")),
        Symmetric(("M3", "M4")),
        ParasiticSymmetry(),
        *minimal_match(("M1", "M2")),
        *minimal_match(("M3", "M4")),
    )
