"""The circuit of alike.schi as a `@schematic`, `alike`: so that alike_test.py
holds the package that the file builds through the generator of the module
that the build writes of it, alike.py, byte for byte to this one's, whose
module has the same name, `alike`, its content's hash after it."""

from __future__ import annotations

from fractions import Fraction

from ledare.circuit import circuit_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import (
    DummySwitch,
    Intent,
    Mirrored,
    ResistanceCritical,
    dummy_switch_size,
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.schematic.parts import Part
from ledare.schematic.schematic import (
    bias,
    clock,
    ground,
    inp,
    out,
    schematic,
    supply,
)
from ledare.tests.schi_test.alike_pb2 import AlikeParameters


def _intents(p: AlikeParameters) -> list[Intent]:
    presets = {
        circuit_pb2.MatchGroup.MINIMAL: minimal_match,
        circuit_pb2.MatchGroup.MODERATE: moderate_match,
        circuit_pb2.MatchGroup.PRECISE: precise_match,
    }
    return [
        Mirrored(("M1", "M2")),
        Mirrored(("R1", "R2")),
        *presets[p.input_matching](("M1", "M2")),
        *minimal_match(("R1", "R2")),
        DummySwitch("MD", switch="M4", node="outp", ratio=Fraction(1, 2)),
        ResistanceCritical("M1.s"),
    ]


@schematic(
    parameters=AlikeParameters,
    ports=[
        inp("inp", edge="bottom"),
        inp("inn", edge="bottom"),
        out("outp", edge="top"),
        out("outn", edge="top"),
        bias("vb", edge="left"),
        clock("clk", edge="right", complement="clkb"),
        clock("clkb", edge="right", complement="clk"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing="""
               [vdd]                       [vdd]
                 |                           |
                 a                           a
     [vss]--bodyR1               [vss]--bodyR2
                 b                           b
                 |                           |
               [outp]---aC1b---------------[outn]
                 |                           |
                 d                           d
        [inp]--gM1b--[vss]           [vss]-bM2g--[inn]
                 s                           s
                 |                           |
                 *-------------*-------------*
                               |
                               d
                       [vb]--gM3b--[vss]
                               s
                               |
                             [vss]

              [clk]                       [clkb]
                |                           |
                g                           g
     [outp]---dM4s---[outn]      [outp]---dMDs---[outp]
                b                           b
                |                           |
              [vss]                       [vss]

         [vb]
           |
           d
  [vb]---gM6b---[vss]
           s
           |
         [vss]
""",
    intents=_intents,
)
def alike(p: AlikeParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    high = pdk.resistor_class("poly_high")
    mim = pdk.capacitor_class("mim")
    return {
        "M1": core.nmos_of(p.input),
        "M2": core.nmos_of(p.input),
        "M3": core.nmos(
            w=p.bias.w,
            l=p.bias.l,
            fingers=p.bias.fingers,
            multiplier=p.bias.multiplier * p.tail_ratio,
        ),
        "M4": core.nmos_of(p.switch),
        "MD": core.nmos_of(dummy_switch_size(p.switch, Fraction(1, 2))),
        "M6": core.nmos(w=p.diode_width, l=p.diode_length),
        "R1": high.resistor(l=p.load_length, w=p.load_width),
        "R2": high.resistor(l=p.load_length, w=p.load_width),
        "C1": mim.capacitor(w=p.capacitor_side, l=p.capacitor_side),
    }
