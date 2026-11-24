"""The rings' schematics: `nmos` and `pmos`, which ledare/layout/ring_case.py
places too, a
transistor of two fingers in guard rings, its sources at the row's ends,
between the ring's two tap rows, as generators of the cases' parameters,
which the pictures' ring_cases.py drew too (rings_*.stk):

- `ring_nmos`, `ring_pmos`: the cases `nmos` and `pmos`, `*_butted`, the
  row's sources butted to taps (`CaseParameters.butted`), `*_side`, the
  drain routed out of the ring at its side, and `*_marked`, the drain
  stated forward-biased (`CaseParameters.marked`);
- with `CaseParameters.second_ring`, the cases `*_double`: the drain on
  the second ring's net, the other region's, which rings the first.

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks."""

from __future__ import annotations

from ledare import units
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import ForwardBiased
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    ground,
    inout,
    supply,
)


def nmos(pdk: pdk_lib.Pdk, stated: bool = False, double: bool = False) -> Block:
    """An NMOS of two fingers 1 um wide, from a to vss, gated by g; where
    `stated`, its drain stated forward-biased, as a pad's would be; where
    `double`, its drain on vdd, which its second ring is on, in place of a."""
    core = pdk.device_class("core")
    m1 = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M1", m1, d="vdd" if double else "a", g="g", s="vss", b="vss")
    if stated:
        netlist.add_intents(ForwardBiased("M1", "d", _WHY))
    name = "double_nmos" if double else "marked_nmos" if stated else "ringed_nmos"
    drain = supply("vdd") if double else inout("a")
    return netlist.build(name, [drain, inout("g"), ground("vss")])


def pmos(pdk: pdk_lib.Pdk, stated: bool = False, double: bool = False) -> Block:
    """A PMOS of two fingers 1 um wide, from a to vdd, gated by g; where
    `stated`, its drain stated forward-biased; where `double`, its drain
    on vss, which its second ring is on, in place of a."""
    core = pdk.device_class("core")
    m1 = core.pmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M1", m1, d="vss" if double else "a", g="g", s="vdd", b="vdd")
    if stated:
        netlist.add_intents(ForwardBiased("M1", "d", _WHY))
    name = "double_pmos" if double else "marked_pmos" if stated else "ringed_pmos"
    drain = ground("vss") if double else inout("a")
    return netlist.build(name, [drain, inout("g"), supply("vdd")])


# The fixtures' reason for their statements.
_WHY = "a test's: a pad drives a beyond the supplies"


def _nmos(p: CaseParameters, pdk: Pdk) -> Block:
    return nmos(pdk, stated=p.marked or p.second_ring, double=p.second_ring)


def _pmos(p: CaseParameters, pdk: Pdk) -> Block:
    return pmos(pdk, stated=p.marked or p.second_ring, double=p.second_ring)


# Named as `nmos` and `pmos` name their blocks unmarked.
ring_nmos: Generator[CaseParameters] = Generator(
    "ringed_nmos", CaseParameters, _nmos, __name__
)
ring_pmos: Generator[CaseParameters] = Generator(
    "ringed_pmos", CaseParameters, _pmos, __name__
)
