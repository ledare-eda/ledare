# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The dummy switches' schematic (dummy_switches.stk): `switch`, a switch
M1 from a to y, clocked by clk, and its dummy switch MD1 on y, half as
wide, gated by clkb, as a generator of the cases' parameters, which the
pictures' dummy_switch_cases.py drew too:

- the case `switch`: M1 of two fingers 1 um wide and MD1 of one, as wide
  as M1's, the row `MD1 M1` putting the dummy at the switch's left end,
  the two sharing the diffusion on y between them;
- `stepped` (`CaseParameters.stepped`): M1 of one finger 1 um wide and MD1
  of one 0.5 um wide, which the row `MD1 ~ M1` makes share M1's region on
  y, stepped between their widths.

The block is the tests' own, not a block's, as routing and its tests don't
depend on blocks."""

from __future__ import annotations

from fractions import Fraction

from ledare import parameters_pb2, units
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import DummySwitch
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    clock,
    ground,
    inout,
)

# The dummy switch's width, as a fraction of its switch's.
RATIO = Fraction(1, 2)


def switch(pdk: pdk_lib.Pdk, fingers: int = 2) -> Block:
    """M1, an NMOS of `fingers` fingers 1 um wide, of the least length,
    from a to y, gated by clk, and MD1, its dummy switch on y, RATIO as
    wide, gated by clkb, clk's complement: `fingers` / 2 fingers 1 um
    wide where `fingers` is even, else `fingers` fingers 0.5 um wide."""
    core = pdk.device_class("core")
    least = units.nm(core.min_length_nm)
    size = parameters_pb2.MosfetSize(
        w=units.nm(1000 * fingers), l=least, fingers=fingers
    )
    # The dummy's size, RATIO as wide as the switch, as a schematic's
    # `dummy_switch_size` gives it: half as many fingers, each as wide as
    # the switch's, where that is a whole number, so that the two share
    # their diffusion at one width; else as many, each half as wide.
    halved = fingers % 2 == 0
    dummy_size = parameters_pb2.MosfetSize(
        w=units.nm(500 * fingers),
        l=least,
        fingers=fingers // 2 if halved else fingers,
    )
    netlist = Netlist()
    netlist.add("M1", core.nmos_of(size), d="y", g="clk", s="a", b="vss")
    dummy = core.nmos_of(dummy_size)
    netlist.add("MD1", dummy, d="y", g="clkb", s="y", b="vss")
    netlist.add_intents(DummySwitch("MD1", switch="M1", node="y", ratio=RATIO))
    ports = [
        inout("a"),
        inout("y"),
        clock("clk", complement="clkb"),
        clock("clkb", complement="clk"),
        ground("vss"),
    ]
    return netlist.build("dummy_switch", ports)


def _switch(p: CaseParameters, pdk: Pdk) -> Block:
    """`switch` of one finger where `p` is stepped, else of two."""
    return switch(pdk, fingers=1 if p.stepped else 2)


# Named as `switch` names its block.
dummy_switch: Generator[CaseParameters] = Generator(
    "dummy_switch", CaseParameters, _switch, __name__
)
