"""The rings' schematics: ledare/layout/ring_case.py's `nmos` and `pmos`, a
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

from ledare.layout.ring_case import nmos, pmos
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator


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
