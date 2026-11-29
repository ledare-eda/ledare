# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuit of alike.schi.star built directly with `Netlist`, `alike`, and
the child that both place, `leg`: so that alike_test.py holds the package that
the script builds through its generator byte for byte to this one's, whose
module has the same name, `alike`, its content's hash after it."""

from __future__ import annotations

from fractions import Fraction

from ledare import units
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.schematic import intents
from ledare.schematic.intents import (
    Aggressor,
    AgingCritical,
    DummySwitch,
    EndDummies,
    ForwardBiased,
    Mirrored,
    ParasiticSymmetry,
    ResistanceCritical,
    Sensitive,
    SpeedCritical,
    Symmetric,
    WiringDropMatch,
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    bias,
    clock,
    ground,
    inout,
    inp,
    no_connect,
    out,
    supply,
)
from ledare.tests.script_test.alike_pb2 import AlikeParameters, ChildParameters


def _leg(p: ChildParameters, pdk: Pdk) -> Block:
    """A resistor of the PDK's class's least width, its body on vss."""
    netlist = Netlist()
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=p.length),
        a="a",
        b="b",
        body="vss",
    )
    return netlist.build("leg", [inout("a"), inout("b"), ground("vss")])


leg = Generator("leg", ChildParameters, _leg, __name__)


_ALIKE_PORTS = [
    inp("inp", edge="bottom"),
    inp("inn", edge="bottom"),
    out("outp", edge="top"),
    out("outn", edge="top"),
    inout("mid", edge="left"),
    bias("vb", edge="right"),
    clock("clk", edge="top", complement="clkb"),
    clock("clkb", edge="top", complement="clk"),
    supply("vdd"),
    ground("vss"),
    ground("sub", no_connect=True),
]


def _alike(p: AlikeParameters, pdk: Pdk) -> Block:
    netlist = Netlist()
    tail_ua = quantity.value_in(p.tail_current, "uA")
    if tail_ua <= 0:
        raise ValueError(
            f"the tail current is {tail_ua!r} uA, and a tail's current is positive"
        )
    core = pdk.device_class("core")
    for name, gate, drain in (("M1", "inp", "outp"), ("M2", "inn", "outn")):
        netlist.add(
            name,
            core.nmos(
                w=p.input_width,
                l=p.input_length,
                fingers=p.input_fingers,
                multiplier=p.input_multiplier,
            ),
            d=drain,
            g=gate,
            s="tail",
            b="vss",
        )
    netlist.add(
        "M3",
        core.nmos(w=p.input_width, l=p.input_length, multiplier=int(tail_ua // 10)),
        d="tail",
        g="vb",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M4",
        core.nmos(w=p.input_width, l=p.input_length),
        d="outp",
        g="clkb",
        s="outn",
        b="vss",
    )
    # M4's dummy switches, one on each of its nodes, each half as wide,
    # their gates on clk, the complement of M4's clock.
    for name, node in (("MDP", "outp"), ("MDN", "outn")):
        netlist.add(
            name,
            core.nmos(w=units.length_nm(p.input_width) // 2, l=p.input_length),
            d=node,
            g="clk",
            s=node,
            b="vss",
        )
    for name, drain in (("M5", "outp"), ("M6", "outn")):
        netlist.add(name, core.pmos_of(p.load_size), d=drain, g="clk", s="vdd", b="vdd")

    high = pdk.resistor_class("poly_high")
    taps = ["vdd", *(f"r{k}" for k in range(1, p.units)), "vb"]
    chain = [f"R{k}" for k in range(p.units)]
    for k, name in enumerate(chain):
        netlist.add(
            name,
            high.resistor(l=p.resistor_length, w=p.resistor_width),
            a=taps[k],
            b=taps[k + 1],
            body="vss",
        )
    netlist.add("RD", high.resistor(l=p.resistor_length), a="mid", b="vss", body="vss")

    mim = pdk.capacitor_class("mim")
    bank = [f"C{k}" for k in range(p.bits)]
    for k, name in enumerate(bank):
        netlist.add(
            name,
            mim.capacitor(w=p.capacitor_side, l=p.capacitor_side, multiplier=1 << k),
            a="vdd",
            b="vss",
        )

    netlist.add(
        "D1",
        pdk.diode_class("ndiode").diode(w=p.diode_side, l=p.diode_side),
        a="vss",
        c="mid",
    )
    netlist.add("XR", leg(p.leg, pdk), a="mid", b=no_connect(), vss="vss")

    netlist.add_intents(
        Symmetric(("M1", "M2")),
        Symmetric(("M5", "M6")),
        *minimal_match(("M1", "M2")),
        *moderate_match(chain, electrical=()),
        *precise_match(bank, electrical=(WiringDropMatch(),), without=(EndDummies,)),
        ParasiticSymmetry(
            nets=("outp", "outn"), exclude_capacitances=(("outp", "vdd"),)
        ),
        AgingCritical("M3"),
        Mirrored(("R0", "R1")),
        Sensitive("vb"),
        Aggressor("clk"),
        SpeedCritical("clk"),
        ResistanceCritical("tail"),
        ForwardBiased(
            "M4", "d", "clkb's feedthrough kicks outp below vss as M4 turns off"
        ),
        Symmetric(("MDP", "MDN")),
        DummySwitch("MDP", switch="M4", node="outp", ratio=Fraction(1, 2)),
        DummySwitch("MDN", switch="M4", node="outn", ratio=Fraction(1, 2)),
        intents.UnitDevices(("M5", "M6")),
        intents.GateDirection(("M5", "M6")),
        intents.Proximity(("M5", "M6")),
        intents.SameWell(("M5", "M6")),
        intents.SameContactPositions(("M5", "M6")),
        intents.CurrentDirection(("M5", "M6")),
        intents.Interdigitation(("M5", "M6")),
        intents.EndDummies(("M5", "M6")),
        intents.EqualDiffusionLengths(("M5", "M6")),
        intents.EqualMetalCoverage(("M5", "M6")),
        intents.NoMimAbove(("M5", "M6")),
        intents.NonMinimumSize(("M5", "M6")),
        intents.EqualWiring(("M5", "M6")),
        intents.CommonCentroid(("M5", "M6")),
        intents.EqualSecondMoments(("M5", "M6")),
        intents.CompactPlacement(("M5", "M6")),
        intents.EqualWellEdges(("M5", "M6")),
        intents.NoUnrelatedConductors(("M5", "M6")),
        intents.WiringDropMatch(("M5", "M6")),
        intents.EqualCouplingPerUnit(("M5", "M6")),
    )
    return netlist.build("alike", _ALIKE_PORTS)


alike = Generator("alike", AlikeParameters, _alike, __name__)
