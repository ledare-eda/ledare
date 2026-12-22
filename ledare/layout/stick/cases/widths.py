# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The widths' schematic and figures (widths_*.stk): wires of a stated
width, `min_width(...)`, on an NMOS switch of 32 fingers (but `square_small`'s,
of 6), its gate's via above it, its drains (out) on a track below it,
between the row and the rail of its taps (vss), whose sources strap down to
the rail, each net's pin a column to the top edge, as the pictures'
width_cases.py draws them, whose schematic and figures these are, moved:

- `arrays`: out's and vss's wires 2.4 um wide, and the rail as tall: the
  columns meet the track and the rail through arrays of cuts;
- `wide`: as `arrays`, the wires just wider than the PDK's wide metal on m2
  and m3 (`wide_metal`);
- `layers`: as `arrays`, the width on m3 alone;
- `stacked`: out's and vss's columns on m4, the width on m4 alone;
- `pads`: as `arrays`, the width on m2 and m3;
- `stacked_pads`: the columns on m4, out's width alone, on m2 and m3;
- `neighbours`: as `arrays`, the rail at its least and a second tap of vss
  below it, which vss's column lands on too;
- `square`: as `neighbours`, vss alone sized, as wide as holds 2 x 2 cuts
  of via2 at their space (`two_cuts`), and a second column of vss beside
  its first, both landing on both taps;
- `square_small`: `square` on a switch of 6 fingers.

Each diagram states its width, its layers and its nets, and the gap between
the row and the rail that holds the drains' track and the landings' pads, a
wide wire's spacing apart (`exact_gap(sw, taps, p().width + 1000)`); the
width is the case's parameter, as its picture's PDK's figures give it
(`Case.tuned`). The block is the tests' own, not a block's, as routing and
its tests don't depend on blocks."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from ledare.layout.devices import primitives
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script


@schematic_script(parameters=CaseParameters)
def width_switch(p: CaseParameters, pdk: Pdk) -> str:
    """An NMOS of `p.fingers` fingers, each 2 um wide, from out to vss,
    gated by g."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("out"), inout("g"), ground("vss")])
    nmos("M0", "core", d = net("out"), g = net("g"), s = net("vss"), b = net("vss"), w = 2000 * p().fingers, l = {least}, fingers = p().fingers)
    """


def two_cuts(tech: Tech) -> int:
    """As wide as a via2's pads hold 2 x 2 cuts at their space, on the
    grid."""
    cut = tech.cut("via2")
    inset = primitives.array_inset(tech, "via2", ("m2", "m3"))
    least = 2 * cut.size_nm + cut.space_nm + 2 * inset
    return -(-least // (2 * tech.grid)) * 2 * tech.grid


def wide_metal(tech: Tech) -> int:
    """A little wider than the PDK's wide metal on m2 and m3, on the grid."""
    least = max(tech.layer(layer).wide_width_nm for layer in ("m2", "m3"))
    return -(-(least + 100) // (2 * tech.grid)) * 2 * tech.grid


@dataclass(frozen=True)
class Case:
    """A case's width on a PDK and its switch's fingers."""

    wide: Callable[[Tech], int]
    fingers: int = 32

    def tuned(self, p: CaseParameters, tech: Tech) -> CaseParameters:
        """`p` with the width that the case's PDK's figures give it."""
        found = CaseParameters()
        found.CopyFrom(p)
        found.width = self.wide(tech)
        return found


def _fixed(tech: Tech) -> int:
    return 2400


CASES: dict[str, Case] = {
    "arrays": Case(_fixed),
    "wide": Case(wide_metal),
    "layers": Case(_fixed),
    "stacked": Case(_fixed),
    "pads": Case(_fixed),
    "stacked_pads": Case(_fixed),
    "neighbours": Case(_fixed),
    "square": Case(two_cuts),
    "square_small": Case(two_cuts, fingers=6),
}
