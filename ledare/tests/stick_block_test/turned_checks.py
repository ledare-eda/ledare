"""A block drawn from its stick diagram, turned_checks.stk, that puts the
sign-off checks that read placed blocks' geometry under children turned a
quarter: `matched`, a matched pair, turned 90, its group's gates running
across in the parent, which the matching test reads where it stands; M5, a
transistor of its own whose source is on a net of its own, `n`, off its
body, between two turned children whose taps are its nearest, which the
source taps' check measures; `drawn_opened` turned 90 below it; and M6, a
transistor of its own in a guard ring right below that child, whose sides'
room the guard rings' check reads among the child's turned shapes. It
names its children's targets, so the build fills in their parameters from
those targets'. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.matched import matched
from ledare.tests.stick_block_test.turned_checks_pb2 import TurnedChecksParameters


@generator(
    parameters=TurnedChecksParameters,
    ports=[
        inout("d"),
        inout("d1"),
        inout("d2"),
        inout("n"),
        inp("g"),
        ground("s"),
    ],
)
def turned_checks(p: TurnedChecksParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("XM", matched(p.matched, pdk), d1="d1", d2="d2", g="g", s="s")
    netlist.add("XT", drawn(p.drawn, pdk), d="d", g="g", s="s")
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm)
    netlist.add("M5", nmos, d="d", g="g", s="n", b="s")
    netlist.add("M6", nmos, d="d", g="g", s="s", b="s")
