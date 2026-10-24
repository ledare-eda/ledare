"""Schematic generator for a double-tail latched comparator (Schinkel et al.,
ISSCC 2007).

Two stages, each with a tail of its own. While clk is low (reset), the
PMOS switches M3 and M4 precharge the input stage's outputs fn and fp to
the supply, which turns on the NMOS switches M5 and M6 and holds the
outputs at ground; the latch stage's tail M11 is off, as clkb is high.
When clk rises and clkb falls, the input stage's tail M0 turns on and the
input pair M1/M2 discharges fn and fp at rates set by the inputs, while
M11 feeds the cross-coupled latch M7 to M10. The switch whose gate falls
first lets its output rise, and the latch regenerates the difference to
full swing. outp ends high when inp is above inn.

The two stages share no transistors, so the input stage can run on a
small current, for a low offset and little kickback, and the latch on a
large one, for a fast decision, and neither stage stacks more than three
transistors between the supplies.

clkb is clk's complement, which the clock generator has to make: it may
fall at most half a clock edge (a hundredth of the clock period) after
clk rises, as the spec checks. Later, fn and fp can both be below the
switches' threshold before M11 turns on, and the latch then decides from
nearly equal outputs, slowly or wrongly (see README.md).
"""

from __future__ import annotations

from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import (
    Aggressor,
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
    parameters=DoubleTailParameters,
    # The two sides of each stage are mirror images; the tails and the
    # clocks are on the axis.
    # The input pair precise, as a comparator's is; the switches and the
    # latch moderate, as their mismatch, divided by the input stage's gain,
    # is a fair part of the offset; the precharge switches, off while it
    # decides, minimal (see README.md, "Matching").
    intents=[
        Symmetric(("M1", "M2")),
        Symmetric(("M3", "M4")),
        Symmetric(("M5", "M6")),
        Symmetric(("M7", "M8")),
        Symmetric(("M9", "M10")),
        ParasiticSymmetry(),
        *precise_match(("M1", "M2")),
        *moderate_match(("M5", "M6")),
        *moderate_match(("M7", "M8")),
        *moderate_match(("M9", "M10")),
        *minimal_match(("M3", "M4")),
        # Integrating nodes and outputs are victims before regeneration
        # and aggressors while swinging. Clock ports are aggressors by role.
        *(Sensitive(net) for net in ("inp", "inn", "fn", "fp", "outp", "outn")),
        *(Aggressor(net) for net in ("fn", "fp", "outp", "outn")),
    ],
    ports=[
        inp("inp"),
        inp("inn"),
        clock("clk"),
        clock("clkb"),
        out("outp"),
        out("outn"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing="""
         [vdd]                  [vdd]                      [vdd]
           |                      |                          |
           s                      s                          s
   [clk]--gM3b--[vdd]     [clk]--gM4b--[vdd]        [clkb]--gM11b--[vdd]
           d                      d                          d
           |                      |                          |
           *---[fn]               *---[fp]                [tail2]
           |                      |
           d                      d              [tail2]               [tail2]
   [inp]--gM1b--[vss]     [inn]--gM2b--[vss]        |                     |
           s                      s                 s                     s
           |                      |         [outn]-gM9b-[vdd]     [outp]-gM10b-[vdd]
           *-------[tail1]--------*                 d                     d
                      |                             |                     |
                      d                             *---[outp]            *---[outn]
               [clk]-gM0b-[vss]                     |                     |
                      s                             d                     d
                      |                     [outn]-gM7b-[vss]     [outp]-gM8b-[vss]
                    [vss]                           s                     s
                                                    |                     |
                                                  [vss]                 [vss]

                                                  [outp]                [outn]
                                                    |                     |
                                                    d                     d
                                             [fn]-gM5b-[vss]       [fp]-gM6b-[vss]
                                                    s                     s
                                                    |                     |
                                                  [vss]                 [vss]
""",
)
def double_tail(p: DoubleTailParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    return {
        "M0": core.nmos_of(p.tail1),
        "M1": core.nmos_of(p.input),
        "M2": core.nmos_of(p.input),
        "M3": core.pmos_of(p.precharge),
        "M4": core.pmos_of(p.precharge),
        "M5": core.nmos_of(p.switches),
        "M6": core.nmos_of(p.switches),
        "M7": core.nmos_of(p.latch_n),
        "M8": core.nmos_of(p.latch_n),
        "M9": core.pmos_of(p.latch_p),
        "M10": core.pmos_of(p.latch_p),
        "M11": core.pmos_of(p.tail2),
    }
