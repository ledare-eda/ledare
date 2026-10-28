"""Schematic generator for a StrongARM latch comparator.

While the clock is low, the PMOS switches M7 to M10 reset both outputs and the
internal nodes to the supply. When the clock rises, the tail M0 turns on and
the input pair M1/M2 discharges the internal nodes at rates set by the inputs;
the cross-coupled latch M3 to M6 then regenerates the difference to full
swing. outp ends high when inp is above inn.

The latch's cross-coupled gates are drawn with labels rather than crossing
wires.
"""

from __future__ import annotations

from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import (
    ParasiticSymmetry,
    Sensitive,
    Symmetric,
    minimal_match,
    moderate_match,
    precise_match,
)
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import (
    clock,
    ground,
    inp,
    out,
    schematic,
    supply,
)


@schematic(
    parameters=StrongArmParameters,
    # The two sides of the comparator are mirror images; the tail and the
    # clock are on the axis.
    # The input pair precise, as a comparator's is; the latch moderate, as
    # its mismatch is a fair part of the offset at a high common mode; the
    # reset switches, off while it decides, minimal (see README.md,
    # "Matching").
    intents=[
        Symmetric(("M1", "M2")),
        Symmetric(("M3", "M4")),
        Symmetric(("M5", "M6")),
        Symmetric(("M7", "M8")),
        Symmetric(("M9", "M10")),
        # Both crossing styles keep all other parasitic comparisons.
        # Output-to-supply capacitances may differ: the ordinary Spec
        # bounds their circuit effect (README.md, "Electrical contract
        # and crossing choice"). This contract is independent of the layout.
        ParasiticSymmetry(
            exclude_capacitances=(("outp", "vdd"), ("outp", "vss")),
        ),
        *precise_match(("M1", "M2")),
        *moderate_match(("M3", "M4")),
        *moderate_match(("M5", "M6")),
        *minimal_match(("M7", "M8")),
        *minimal_match(("M9", "M10")),
        # The outputs, which the clock, an aggressor as a clock port, swings
        # the supply against at each edge, in reset and as they regenerate:
        # the spec bounds the clock's coupling into each (strongarm_spec.py,
        # test_coupling).
        Sensitive("outp"),
        Sensitive("outn"),
    ],
    # In a SAR ADC, the capacitor DAC below the comparator joins its inputs
    # at its bottom edge, and the SAR logic above it its outputs and its
    # clock at its top; the supplies anywhere.
    ports=[
        inp("inp", edge="bottom"),
        inp("inn", edge="bottom"),
        clock("clk", edge="top"),
        out("outp", edge="top"),
        out("outn", edge="top"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing="""
        [vdd]             [vdd]                 [vdd]             [vdd]
         |                 |                     |                 |
         s                 s                     s                 s
  [clk]-gM7b-[vdd] [outp]-gM5b-[vdd]      [clk]-gM8b-[vdd] [outn]-gM6b-[vdd]
         d                 d                     d                 d
         |                 |                     |                 |
         *-----------------*---[outn]            *-----------------*---[outp]
         |                                       |
         d                                       d
 [outp]-gM3b-[vss]                       [outn]-gM4b-[vss]
         s                                       s
         |                                       |
         *-----------------*                     *-----------------*
         |                 |                     |                 |
         d                 d                     d                 d
  [inp]-gM1b-[vss]  [clk]-gM9b-[vdd]      [inn]-gM2b-[vss]  [clk]-gM10b-[vdd]
         s                 s                     s                 s
         |                 |                     |                 |
        [tail]            [vdd]                 [tail]            [vdd]

                                     [tail]
                                      |
                                      d
                               [clk]-gM0b-[vss]
                                      s
                                      |
                                     [vss]
""",
)
def strongarm(p: StrongArmParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    return {
        "M0": core.nmos_of(p.tail),
        "M1": core.nmos_of(p.input),
        "M2": core.nmos_of(p.input),
        "M3": core.nmos_of(p.latch_n),
        "M4": core.nmos_of(p.latch_n),
        "M5": core.pmos_of(p.latch_p),
        "M6": core.pmos_of(p.latch_p),
        "M7": core.pmos_of(p.reset),
        "M8": core.pmos_of(p.reset),
        "M9": core.pmos_of(p.reset),
        "M10": core.pmos_of(p.reset),
    }
