"""cut_paired's circuit without `parasitic_symmetry()`, drawn from
cut_paired_nested.stk, its subcells one level deeper and mirrored by their
placer, one of them of a box asymmetric about its axis, which would make its
parasitics differ (stick_format.md, "Its depth"). As cut_paired, drawn from
cut_paired.stk, cut between its rows across its axis into two
subcells (stick_format.md, "Subcells"; proposals/done/stick_hierarchy.md,
"Symmetry across a cut"), as the double tail would be cut into an input
stage and a latch: `pair`, the input pair M1 and M2 about M0, their tail,
clocked by clk; and `load`, M3 and M4, biased by bias. Each subcell draws
its pairs about its own axis, at its x = 0, and stands alone in its row of
cells with that axis on the frame's. outn and outp cross both cuts, at pins
that are each other's images; vss too, at two pins of each subcell's that
are each other's images, both joined; clk and bias each at one pin on the
axis. A fixture of the cut's symmetry, which simulates nothing: its loads
are biased NMOS, so that no well or net crosses the axis inside a subcell.
The input pair asks for the same metal too, which the block's own layout
states by equal coverage, though `pair` draws the pair inside `both`, two
levels down (stick_format.md, "Same metal"). It has no layout code of its
own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import EqualMetalCoverage, Symmetric, minimal_match
from ledare.schematic.schematic import Netlist, bias, clock, generator, ground, inp, out
from ledare.tests.subcell_test.cut_pb2 import CutPairedParameters


@generator(
    parameters=CutPairedParameters,
    ports=[
        inp("inp"),
        inp("inn"),
        clock("clk"),
        bias("bias"),
        out("outp"),
        out("outn"),
        ground("vss"),
    ],
)
def cut_paired_nested(p: CutPairedParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=2)
    netlist.add("M0", nmos, d="tail", g="clk", s="vss", b="vss")
    netlist.add("M1", nmos, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="tail", b="vss")
    netlist.add("M3", nmos, d="outn", g="bias", s="vss", b="vss")
    netlist.add("M4", nmos, d="outp", g="bias", s="vss", b="vss")
    netlist.add_intents(
        Symmetric(("M1", "M2")),
        Symmetric(("M3", "M4")),
        *minimal_match(["M1", "M2"]),
        EqualMetalCoverage(("M1", "M2")),
        *minimal_match(["M3", "M4"]),
    )
