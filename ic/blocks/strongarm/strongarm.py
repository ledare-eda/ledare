"""Schematic generator for a StrongARM latch comparator.

While the clock is low, the PMOS switches M7 to M10 reset both outputs and the
internal nodes to the supply. When the clock rises, the tail M0 turns on and
the input pair M1/M2 discharges the internal nodes at rates set by the inputs;
the cross-coupled latch M3 to M6 then regenerates the difference to full
swing. outp ends high when inp is above inn.

clkb is clk's complement, which the clock generator makes; it may be late
by at most `clkb_delay_period_fraction` of a period at either edge, as the
spec checks. It gates the dummy switches MD7 to MD10, PMOS with their
drains and sources both on the nodes that M7 to M10 reset: as clk rises
and turns the switches off, each pushes its channel's charge into its node,
and clkb, falling, turns the dummies on, which take it back, so that the
node isn't kicked above the supply, past where its PMOS junctions are
forward-biased (README.md, "Dummy switches"). The internal nodes' dummies
are wider than their switches, as the input pair's channel, forming as the
tail falls, draws its electrons from those nodes too, which kicks them up.

The latch's cross-coupled gates are drawn with labels rather than crossing
wires.
"""

from __future__ import annotations

from fractions import Fraction

from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare import units
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import (
    DummySwitch,
    Intent,
    ParasiticSymmetry,
    Sensitive,
    SpeedCritical,
    Symmetric,
    dummy_switch_size,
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

# The two sides of the comparator are mirror images; the tail and the clock
# are on the axis. The input pair precise, as a comparator's is; the latch
# moderate, as its mismatch is a fair part of the offset at a high common
# mode; the reset switches, off while it decides, and their dummy switches,
# minimal (see README.md, "Matching").
_INTENTS = (
    Symmetric(("M1", "M2")),
    Symmetric(("M3", "M4")),
    Symmetric(("M5", "M6")),
    Symmetric(("M7", "M8")),
    Symmetric(("M9", "M10")),
    Symmetric(("MD7", "MD8")),
    Symmetric(("MD9", "MD10")),
    # Both crossing styles keep all other parasitic comparisons.
    # Output-to-supply capacitances may differ: the ordinary Spec bounds
    # their circuit effect (README.md, "Electrical contract and crossing
    # choice"). This contract is independent of the layout.
    ParasiticSymmetry(
        exclude_capacitances=(("outp", "vdd"), ("outp", "vss")),
    ),
    *precise_match(("M1", "M2")),
    *moderate_match(("M3", "M4")),
    *moderate_match(("M5", "M6")),
    *minimal_match(("M7", "M8")),
    *minimal_match(("M9", "M10")),
    *minimal_match(("MD7", "MD8")),
    *minimal_match(("MD9", "MD10")),
    # The outputs, which the clock, an aggressor as a clock port, swings the
    # supply against at each edge, in reset and as they regenerate
    # (README.md, "The clock and the outputs").
    Sensitive("outp"),
    Sensitive("outn"),
    # The clocks, whose edges its use times: "It decides, from the clock's
    # edge until its outputs are half the supply apart, ... within 500 ps
    # on sky130A and 1.5 ns on gf180mcuD", and "Its decisions stay right
    # with `clkb` as late as the requirements allow, half a hundredth of a
    # period" (README.md, "Spec"). The sign-off checks hold the devices
    # that each drives to GF180MCU's 14.1.4.1 c.
    SpeedCritical("clk"),
    SpeedCritical("clkb"),
)

# Each dummy switch, its switch and the node that both are on.
_DUMMY_SWITCHES = (
    ("MD7", "M7", "outn"),
    ("MD8", "M8", "outp"),
    ("MD9", "M9", "M1.d"),
    ("MD10", "M10", "M10.d"),
)


def _ratios(p: StrongArmParameters) -> dict[str, Fraction]:
    """Each dummy switch's ratio to its switch, as the parameters state."""
    output = units.fraction(p.output_dummy_switches)
    internal = units.fraction(p.internal_dummy_switches)
    return {"MD7": output, "MD8": output, "MD9": internal, "MD10": internal}


def _intents(p: StrongArmParameters) -> list[Intent]:
    ratios = _ratios(p)
    return [
        *_INTENTS,
        *(
            DummySwitch(dummy, switch=switch, node=node, ratio=ratios[dummy])
            for dummy, switch, node in _DUMMY_SWITCHES
        ),
    ]


@schematic(
    parameters=StrongArmParameters,
    intents=_intents,
    # In a SAR ADC, the capacitor DAC below the comparator joins its inputs
    # at its bottom edge, and the SAR logic above it its outputs and its
    # clock at its top; the supplies anywhere.
    ports=[
        inp("inp", edge="bottom"),
        inp("inn", edge="bottom"),
        clock("clk", edge="top", complement="clkb"),
        clock("clkb", edge="top", complement="clk"),
        out("outp", edge="top"),
        out("outn", edge="top"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing="""
        [vdd]             [vdd]                                           [vdd]             [vdd]
         |                 |                                               |                 |
         s                 s                                               s                 s
  [clk]-gM7b-[vdd] [outp]-gM5b-[vdd]                                [clk]-gM8b-[vdd] [outn]-gM6b-[vdd]
         d                 d                                               d                 d
         |                 |                                               |                 |
         *-----------------*---[outn]                                      *-----------------*---[outp]
         |                                                                 |
         d                                                                 d
 [outp]-gM3b-[vss]                                                 [outn]-gM4b-[vss]
         s                                                                 s
         |                                                                 |
         *-----------------*--------------------*------------*             *-----------------*--------------------*------------*
         |                 |                    |            |             |                 |                    |            |
         d                 d                    d            |             d                 d                    d            |
  [inp]-gM1b-[vss]  [clk]-gM9b-[vdd]    [clkb]-gMD9b-[vdd]   |      [inn]-gM2b-[vss]  [clk]-gM10b-[vdd]   [clkb]-gMD10b-[vdd]  |
         s                 s                    s            |             s                 s                    s            |
         |                 |                    |            |             |                 |                    |            |
        [tail]            [vdd]                 *------------*            [tail]            [vdd]                 *------------*

          [outn]                    [outp]
            |                         |
            d                         d
  [clkb]-gMD7b-[vdd]        [clkb]-gMD8b-[vdd]
            s                         s
            |                         |
          [outn]                    [outp]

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
    ratios = _ratios(p)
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
        "M9": core.pmos_of(p.internal_reset),
        "M10": core.pmos_of(p.internal_reset),
        "MD7": core.pmos_of(dummy_switch_size(p.reset, ratios["MD7"])),
        "MD8": core.pmos_of(dummy_switch_size(p.reset, ratios["MD8"])),
        "MD9": core.pmos_of(dummy_switch_size(p.internal_reset, ratios["MD9"])),
        "MD10": core.pmos_of(dummy_switch_size(p.internal_reset, ratios["MD10"])),
    }
