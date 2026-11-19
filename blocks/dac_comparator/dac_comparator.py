"""The capacitor DAC of a SAR ADC and the comparator that stands on it.

The DAC is fully differential: two capacitor arrays (blocks/cdac), XP
and XN, whose top plates, `topp` and `topn`, are the StrongARM
comparator's inputs (blocks/strongarm), XC. A SAR's switches drive the
arrays' bottom plates, `b0p` ... `bdp` and `b0n` ... `bdn`, from below, and
its logic takes the comparator's outputs and drives its clocks, clk and
its complement clkb, from above
(blocks/cdac/requirements/sar_adc.bzl). The two halves are mirror
images, the comparator on their axis, so the schematic declares the arrays
a symmetric pair, and the comparator maps its own inputs and outputs by its
own symmetry.

The arrays' bottom plates are read from the array's circuit, its ports but
`top` and `vss`, in their order (blocks/cdac/cdac.star), and its ports
follow from them, so the generator builds the array before it states its
ports, which `@generator` states from the parameters alone.

The layout, which composes the blocks, is dac_comparator_layout.py.
"""

from __future__ import annotations

from blocks.cdac.cdac import cdac
from blocks.dac_comparator.dac_comparator_pb2 import DacComparatorParameters
from blocks.strongarm.strongarm import strongarm
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    PortSpec,
    clock,
    ground,
    inp,
    out,
    supply,
)


def _ports(plates: list[str]) -> list[PortSpec]:
    return [
        inp("topp", edge="bottom"),
        inp("topn", edge="bottom"),
        *(inp(f"{b}p", edge="bottom") for b in plates),
        *(inp(f"{b}n", edge="bottom") for b in plates),
        clock("clk", edge="top", complement="clkb"),
        clock("clkb", edge="top", complement="clk"),
        out("outp", edge="top"),
        out("outn", edge="top"),
        supply("vdd"),
        ground("vss"),
    ]


def _dac_comparator(p: DacComparatorParameters, pdk: Pdk) -> Block:
    array = cdac(p.dac, pdk)
    plates = [pin for pin in array.pins if pin not in ("top", "vss")]
    netlist = Netlist()
    for name, side in (("XP", "p"), ("XN", "n")):
        connections = {b: f"{b}{side}" for b in plates}
        netlist.add(name, array, top=f"top{side}", vss="vss", **connections)
    netlist.add(
        "XC",
        strongarm(p.comparator, pdk),
        inp="topp",
        inn="topn",
        clk="clk",
        clkb="clkb",
        outp="outp",
        outn="outn",
        vdd="vdd",
        vss="vss",
    )
    # The arrays are mirror images, the comparator on the axis; their
    # parasitics are to match, but for the outputs' to the supplies, which
    # the comparator's own schematic lets differ (its README, "Electrical
    # contract and crossing choice").
    netlist.add_intents(
        Symmetric(("XP", "XN")),
        ParasiticSymmetry(exclude_capacitances=(("outp", "vdd"), ("outp", "vss"))),
    )
    return netlist.build("dac_comparator", _ports(plates))


dac_comparator = Generator(
    "dac_comparator", DacComparatorParameters, _dac_comparator, __name__
)
