# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crossings' schematics (crossings_*.stk), blocks whose nets cross the
axis of their mirrored rows, moved from the pictures' crossing_cases.py by
the same names, so that the cells are named alike, as generators of the
cases' parameters:

- `latch`: a cross-coupled latch, q and qb crossing above the PMOS row's
  tap;
- `latch_below_resets`: the latch with its resets on top, the clock's
  track just below where q and qb cross;
- `quad`: a cross-coupled quad, its inputs and outputs crossing above the
  rows, each pair on four tracks;
- `two_quads`: two quads sharing their loads, three pairs crossing.

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks."""

from __future__ import annotations

from collections.abc import Callable, Mapping

from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk import pdk as pdk_lib
from ledare.schematic import parts
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    PortSpec,
    ground,
    inout,
    supply,
)


class _Kind:
    """Transistors of one polarity of the PDK's core class, of its least
    length."""

    def __init__(self, pdk: pdk_lib.Pdk, nmos: bool) -> None:
        self.core = pdk.device_class("core")
        self.nmos = nmos
        self.length = self.core.min_length_nm

    def __call__(
        self, width: int, fingers: int = 1, multiplier: int = 1
    ) -> parts.Mosfet:
        make = self.core.nmos if self.nmos else self.core.pmos
        return make(
            w=width * fingers, l=self.length, fingers=fingers, multiplier=multiplier
        )


_Device = tuple[parts.Mosfet, str, str, str, str]


def _block(
    name: str,
    devices: Mapping[str, _Device],
    internal: tuple[str, ...] = (),
    pairs: tuple[tuple[str, str], ...] = (),
) -> Block:
    """`devices`, whose nets are all ports but `internal`, with symmetric
    `pairs` whose parasitics must match."""
    netlist = Netlist()
    nets: set[str] = set()
    for device, (mosfet, d, g, s, b) in devices.items():
        netlist.add(device, mosfet, d=d, g=g, s=s, b=b)
        nets |= {d, g, s, b}
    for a, b in pairs:
        netlist.add_intents(Symmetric((a, b)), ParasiticSymmetry())
    ports: list[PortSpec] = []
    for net in sorted(nets - set(internal)):
        if net == "vdd":
            ports.append(supply(net))
        elif net == "vss":
            ports.append(ground(net))
        else:
            ports.append(inout(net))
    return netlist.build(name, ports)


def _latch_devices(pdk: pdk_lib.Pdk) -> dict[str, _Device]:
    n, p = _Kind(pdk, True), _Kind(pdk, False)
    return {
        "M1": (n(1000), "q", "qb", "vss", "vss"),
        "M2": (n(1000), "qb", "q", "vss", "vss"),
        "M3": (p(2000), "q", "qb", "vdd", "vdd"),
        "M4": (p(2000), "qb", "q", "vdd", "vdd"),
    }


def latch(pdk: pdk_lib.Pdk) -> Block:
    """A cross-coupled latch: gates on the other rows' drains."""
    pairs = (("M1", "M2"), ("M3", "M4"))
    return _block("latch", _latch_devices(pdk), pairs=pairs)


def latch_below_resets(pdk: pdk_lib.Pdk) -> Block:
    """The latch with its resets on top, whose clock's track crosses the
    axis just below where q and qb cross."""
    p = _Kind(pdk, False)
    devices = _latch_devices(pdk) | {
        "M7": (p(1000), "q", "clk", "vdd", "vdd"),
        "M8": (p(1000), "qb", "clk", "vdd", "vdd"),
    }
    pairs = (("M1", "M2"), ("M3", "M4"), ("M7", "M8"))
    return _block("latch_below_resets", devices, pairs=pairs)


def _quad_devices(pdk: pdk_lib.Pdk) -> dict[str, _Device]:
    n, p = _Kind(pdk, True), _Kind(pdk, False)
    pair = n(1000, fingers=2, multiplier=4)
    return {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "o1", "i1", "t", "vss"),
        "M2": (pair, "o2", "i2", "t", "vss"),
        "M3": (p(1000), "o1", "b", "vdd", "vdd"),
        "M4": (p(1000), "o2", "b", "vdd", "vdd"),
    }


def quad(pdk: pdk_lib.Pdk) -> Block:
    """A cross-coupled quad: a differential pair whose devices are each on
    both sides of the axis, with its loads."""
    pairs = (("M1", "M2"), ("M3", "M4"))
    return _block("quad", _quad_devices(pdk), internal=("t",), pairs=pairs)


def two_quads(pdk: pdk_lib.Pdk) -> Block:
    """Two quads sharing their loads, so that three pairs of nets cross."""
    n = _Kind(pdk, True)
    pair = n(1000, fingers=2, multiplier=4)
    devices = _quad_devices(pdk) | {
        "M5": (pair, "o1", "j1", "t", "vss"),
        "M6": (pair, "o2", "j2", "t", "vss"),
    }
    pairs = (("M1", "M2"), ("M3", "M4"), ("M5", "M6"))
    return _block("two_quads", devices, internal=("t",), pairs=pairs)


def _generator(
    name: str, build: Callable[[pdk_lib.Pdk], Block]
) -> Generator[CaseParameters]:
    """``build`` as a generator of the cases' parameters, which it reads
    none of, named as its block is."""

    def built(p: CaseParameters, pdk: pdk_lib.Pdk) -> Block:
        return build(pdk)

    return Generator(name, CaseParameters, built, __name__)


LATCH = _generator("latch", latch)
LATCH_BELOW_RESETS = _generator("latch_below_resets", latch_below_resets)
QUAD = _generator("quad", quad)
TWO_QUADS = _generator("two_quads", two_quads)
