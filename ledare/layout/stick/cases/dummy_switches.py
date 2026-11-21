"""The dummy switches' schematic (dummy_switches.stk): ledare/layout/
switch_case.py's `switch`, a switch M1 from a to y, clocked by clk, and its
dummy switch MD1 on y, half as wide, gated by clkb, as a generator of the
cases' parameters, which the pictures' dummy_switch_cases.py drew too:

- the case `switch`: M1 of two fingers 1 um wide and MD1 of one, as wide
  as M1's, the row `MD1 M1` putting the dummy at the switch's left end,
  the two sharing the diffusion on y between them;
- `stepped` (`CaseParameters.stepped`): M1 of one finger 1 um wide and MD1
  of one 0.5 um wide, which the row `MD1 ~ M1` makes share M1's region on
  y, stepped between their widths.

The block is the tests' own, not a block's, as routing and its tests don't
depend on blocks."""

from __future__ import annotations

from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.switch_case import switch
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator


def _switch(p: CaseParameters, pdk: Pdk) -> Block:
    """`switch` of one finger where `p` is stepped, else of two."""
    return switch(pdk, fingers=1 if p.stepped else 2)


# Named as `switch` names its block.
dummy_switch: Generator[CaseParameters] = Generator(
    "dummy_switch", CaseParameters, _switch, __name__
)
