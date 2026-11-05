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

Where the parameters choose them (`dummy_switches`), dummy switches on the
opposite clock, MD3 and MD4 on fn and fp and MD11 on tail2, each with its
drain and source on its node and a fraction of its switch's size, take up
the channel charge that M3, M4 and M11 push into those nodes as they turn
off (ledare's DummySwitch; README.md, "Dummy switches").
"""

from __future__ import annotations

from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare import units
from ic.ledare.parameters_pb2 import MosfetSize
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import (
    Aggressor,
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


def _dummy_switches(p: DoubleTailParameters) -> list[Intent]:
    """The dummy switches that the parameters choose (`dummy_switches`):
    MD3 and MD4, mirror images, on fn and fp, and MD11 on tail2."""
    if not p.HasField("dummy_switches"):
        return []
    precharge = units.fraction(p.dummy_switches.precharge)
    tail2 = units.fraction(p.dummy_switches.tail2)
    return [
        DummySwitch("MD3", switch="M3", node="fn", ratio=precharge),
        DummySwitch("MD4", switch="M4", node="fp", ratio=precharge),
        DummySwitch("MD11", switch="M11", node="tail2", ratio=tail2),
        Symmetric(("MD3", "MD4")),
    ]


def _dummy_size(p: DoubleTailParameters, field: str) -> MosfetSize:
    """The size of the dummy switch of `field`, the precharge switches'
    or the latch's tail's, at its ratio in `dummy_switches`; a ValueError
    that names the parameters where `dummy_switch_size` refuses it, as a
    width whose fraction is no whole number of nanometres."""
    ratio = units.fraction(getattr(p.dummy_switches, field))
    try:
        return dummy_switch_size(getattr(p, field), ratio)
    except ValueError as error:
        raise ValueError(
            f"dummy_switches.{field}, {ratio} of {field}: {error}"
        ) from error


# The circuit, as drawn.
_DRAWING = """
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
"""

# The dummy switches (`dummy_switches`): MD3 and MD4 on fn and fp, gated by
# clkb, and MD11 on tail2, gated by clk, each with its drain and source on
# its node.
_DUMMY_SWITCHES = """
          [fn]                   [fp]                    [tail2]
            |                      |                        |
            s                      s                        s
   [clkb]--gMD3b--[vdd]   [clkb]--gMD4b--[vdd]      [clk]--gMD11b--[vdd]
            d                      d                        d
            |                      |                        |
          [fn]                   [fp]                    [tail2]
"""


@schematic(
    parameters=DoubleTailParameters,
    # The two sides of each stage are mirror images; the tails and the
    # clocks are on the axis.
    # The input pair precise, as a comparator's is; the switches and the
    # latch moderate, as their mismatch, divided by the input stage's gain,
    # is a fair part of the offset; the precharge switches, off while it
    # decides, minimal (see README.md, "Matching").
    intents=lambda p: [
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
        # The clocks, whose edges its use times: "inputs of +5 mV and -5 mV
        # are decided correctly, ... within 500 ps on sky130A and 1.5 ns on
        # gf180mcuD of the clock's rising edge", and "It needs two clock
        # phases, whose timing it depends on" (README.md, "Spec" and
        # "Compared with the StrongARM"). The sign-off checks hold the
        # devices that each drives to GF180MCU's 14.1.4.1 c.
        SpeedCritical("clk"),
        SpeedCritical("clkb"),
        *_dummy_switches(p),
    ],
    ports=[
        inp("inp"),
        inp("inn"),
        clock("clk", complement="clkb"),
        clock("clkb", complement="clk"),
        out("outp"),
        out("outn"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing=lambda p: (
        _DRAWING + (_DUMMY_SWITCHES if p.HasField("dummy_switches") else "")
    ),
)
def double_tail(p: DoubleTailParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    parts: dict[str, Part] = {}
    if p.HasField("dummy_switches"):
        dummy = core.pmos_of(_dummy_size(p, "precharge"))
        parts = {
            "MD3": dummy,
            "MD4": dummy,
            "MD11": core.pmos_of(_dummy_size(p, "tail2")),
        }
    return parts | {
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
