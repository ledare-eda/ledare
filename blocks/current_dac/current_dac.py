"""Three binary-weighted sinks steered between two current outputs."""

from __future__ import annotations

from blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import value_in
from ledare.schematic.intents import minimal_match, precise_match
from ledare.schematic.schematic import (
    Netlist,
    bias,
    generator,
    ground,
    inp,
    out,
    supply,
)

BITS = 3
CONTROLS = ("a", "b", "c")
SOURCES = ("M0", "M1", "M2", "M3", "M4")
STEERING = ("MAp", "MAn", "MBp", "MBn", "MCp", "MCn", "MD")


@generator(
    parameters=CurrentDacParameters,
    ports=[
        bias("ibias", edge="bottom"),
        supply("vdd", edge="bottom"),
        ground("vss"),
        out("outp", edge="top"),
        out("outn", edge="top"),
        *(inp(net, edge="bottom") for bit in CONTROLS for net in (bit, bit + "n")),
    ],
)
def current_dac(p: CurrentDacParameters, pdk: Pdk, netlist: Netlist) -> None:
    """outp sinks code times Iref, outn (8-code) times Iref.

    M4 is an electrical dummy LSB, permanently steered to outn through MD,
    distinct from the layout's nonconducting end dummies. Together the
    outputs always draw eight LSBs; M0 takes another one as reference.
    """
    if p.reference_units <= 0:
        raise ValueError("reference_units must be positive")
    if value_in(p.reference_current, "A") <= 0:
        raise ValueError("reference_current must be positive")
    core = pdk.device_class("core")
    for name, weight, drain in (
        ("M0", 1, "ibias"),
        ("M1", 1, "xa"),
        ("M2", 2, "xb"),
        ("M3", 4, "xc"),
        ("M4", 1, "xd"),
    ):
        part = core.nmos(
            w=p.unit.w,
            l=p.unit.l,
            fingers=p.unit.fingers,
            multiplier=p.unit.multiplier * p.reference_units * weight,
        )
        netlist.add(name, part, d=drain, g="ibias", s="vss", b="vss")
    for bit, letter in enumerate(CONTROLS):
        switch = core.nmos(
            w=p.steering.w,
            l=p.steering.l,
            fingers=p.steering.fingers,
            multiplier=p.steering.multiplier * 2**bit,
        )
        for side, gate in (("p", letter), ("n", letter + "n")):
            netlist.add(
                "M" + letter.upper() + side,
                switch,
                d="out" + side,
                g=gate,
                s="x" + letter,
                b="vss",
            )
    netlist.add("MD", core.nmos_of(p.steering), d="outn", g="vdd", s="xd", b="vss")
    # Ratios between source currents set the DAC's linearity; switch
    # mismatch affects only the small drop above their sources.
    netlist.add_intents(*precise_match(SOURCES))
    netlist.add_intents(*minimal_match(STEERING))
