"""The circuit of alike.star as a `@generator`, `alike`, and the child that
both place, `leg`: so that alike_test.py holds the package that the script
builds through its generator byte for byte to this one's, whose module has
the same name, `alike`, its content's hash after it."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.schematic.intents import (
    AgingCritical,
    EndDummies,
    ParasiticSymmetry,
    Symmetric,
    WiringDropMatch,
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.schematic.schematic import (
    Netlist,
    bias,
    clock,
    generator,
    ground,
    inout,
    inp,
    no_connect,
    out,
    supply,
)
from ledare.tests.script_test.alike_pb2 import AlikeParameters, ChildParameters


@generator(
    parameters=ChildParameters,
    ports=[inout("a"), inout("b"), ground("vss")],
)
def leg(p: ChildParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A resistor of the PDK's class's least width, its body on vss."""
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=p.length),
        a="a",
        b="b",
        body="vss",
    )


@generator(
    parameters=AlikeParameters,
    ports=[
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
    ],
)
def alike(p: AlikeParameters, pdk: Pdk, netlist: Netlist) -> None:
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
    )
